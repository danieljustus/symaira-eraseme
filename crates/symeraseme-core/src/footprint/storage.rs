//! Additive SQLite storage and projections for the footprint module.

use super::alerts::parse_alerts;
use super::model::{Activity, Location, PlanStep, Profile, location_from_columns, stable_id};
use super::platforms;
use crate::storage::Store;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS monitor_tasks (
    id TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    title TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_monitor_tasks_owner ON monitor_tasks(owner);

CREATE TABLE IF NOT EXISTS footprint_profiles (
    id TEXT PRIMARY KEY,
    platform TEXT NOT NULL,
    category TEXT NOT NULL,
    username TEXT NOT NULL DEFAULT '',
    url TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL,
    source TEXT NOT NULL,
    service_key TEXT NOT NULL DEFAULT '',
    public_name TEXT NOT NULL DEFAULT '',
    public_photo_url TEXT NOT NULL DEFAULT '',
    location_precision TEXT NOT NULL DEFAULT '',
    location_lat REAL,
    location_lon REAL,
    location_label TEXT NOT NULL DEFAULT '',
    display_name TEXT NOT NULL DEFAULT '',
    public_profile_url TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_footprint_profiles_service ON footprint_profiles(service_key);
CREATE INDEX IF NOT EXISTS idx_footprint_profiles_state ON footprint_profiles(state);

CREATE TABLE IF NOT EXISTS footprint_activity (
    id TEXT PRIMARY KEY,
    profile_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    location_precision TEXT NOT NULL DEFAULT '',
    location_lat REAL,
    location_lon REAL,
    location_label TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_footprint_activity_profile ON footprint_activity(profile_id);

CREATE TABLE IF NOT EXISTS footprint_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Ensures all additive tables exist. It never changes `user_version` and is
/// safe on encrypted and pre-existing stores.
pub fn ensure_schema(store: &Store) -> Result<(), String> {
    store
        .connection()
        .execute_batch(SCHEMA)
        .map_err(|error| format!("footprint schema initialization failed: {error}"))
}

const PROFILE_COLUMNS: &str = "id, platform, category, username, url, state, source, service_key,
    public_name, public_photo_url, location_precision, location_lat, location_lon,
    location_label, display_name, public_profile_url, created_at, updated_at";

fn scan_profile(row: &rusqlite::Row<'_>) -> rusqlite::Result<Profile> {
    let precision: Option<String> = row.get(10)?;
    let latitude: Option<f64> = row.get(11)?;
    let longitude: Option<f64> = row.get(12)?;
    let label: Option<String> = row.get(13)?;
    Ok(Profile {
        id: row.get(0)?,
        platform: row.get(1)?,
        category: row.get(2)?,
        username: row.get(3)?,
        url: row.get(4)?,
        state: row.get(5)?,
        source: row.get(6)?,
        service_key: row.get(7)?,
        public_name: row.get(8)?,
        public_photo_url: row.get(9)?,
        location: location_from_columns(precision, latitude, longitude, label),
        display_name: row.get(14)?,
        public_profile_url: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
    })
}

/// Seeds one unconfirmed profile per breached service from all alerts.
/// Dismissed and confirmed entries are never overwritten.
pub fn seed_from_alerts(store: &Store, alerts: &[Value], now: i64) -> Result<(), String> {
    let parsed = parse_alerts(alerts);
    if parsed.is_empty() {
        return Ok(());
    }
    let transaction = store
        .connection()
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    for alert in parsed {
        let service_key = alert.service_key();
        if service_key.is_empty() {
            continue;
        }
        let platform = platforms::match_service(&alert.breach, &alert.domain);
        let (platform_id, category, url) = match platform {
            Some(platform) => (
                platform.id.clone(),
                platform.category.clone(),
                if alert.domain.trim().is_empty() {
                    String::new()
                } else {
                    format!("https://{}/", normalize_domain(&alert.domain))
                },
            ),
            None => {
                let domain = normalize_domain(&alert.domain);
                let id = if domain.is_empty() {
                    alert.service_key()
                } else {
                    domain.clone()
                };
                let url = if domain.is_empty() {
                    String::new()
                } else {
                    format!("https://{domain}/")
                };
                (id, "other".to_owned(), url)
            }
        };
        let existing: Option<String> = transaction
            .query_row(
                "SELECT id FROM footprint_profiles
                 WHERE service_key = ? OR LOWER(platform) = LOWER(?)
                 LIMIT 1",
                params![service_key, platform_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if existing.is_some() {
            continue;
        }
        let id = stable_id("fpseed", &[&service_key]);
        transaction
            .execute(
                "INSERT INTO footprint_profiles
                 (id, platform, category, username, url, state, source, service_key,
                  public_name, public_photo_url, location_precision, location_lat,
                  location_lon, location_label, display_name, public_profile_url,
                  created_at, updated_at)
                 VALUES (?, ?, ?, '', ?, 'likely_account', 'breach_data', ?,
                         '', '', '', NULL, NULL, '', '', '', ?, ?)",
                params![id, platform_id, category, url, service_key, now, now],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

fn normalize_domain(value: &str) -> String {
    let value = value.trim().trim_end_matches('.').to_ascii_lowercase();
    value.strip_prefix("www.").unwrap_or(&value).to_owned()
}

/// Lists profiles deterministically. Dismissed entries are hidden unless asked
/// for explicitly.
pub fn list_profiles(
    store: &Store,
    include_dismissed: bool,
    state_filter: Option<&str>,
) -> Result<Vec<Profile>, String> {
    let mut query = format!("SELECT {PROFILE_COLUMNS} FROM footprint_profiles");
    let mut clauses = Vec::new();
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(state) = state_filter {
        if !super::model::PROFILE_STATES.contains(&state) {
            return Err(format!(
                "profile state must be one of: {}",
                super::model::PROFILE_STATES.join(", ")
            ));
        }
        clauses.push("state = ?".to_owned());
        args.push(Box::new(state.to_owned()));
    } else if !include_dismissed {
        clauses.push("state != 'dismissed'".to_owned());
    }
    if !clauses.is_empty() {
        query.push_str(" WHERE ");
        query.push_str(&clauses.join(" AND "));
    }
    query.push_str(" ORDER BY platform ASC, username ASC, id ASC");
    let connection = store.connection();
    let mut statement = connection
        .prepare(&query)
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(
            rusqlite::params_from_iter(args.iter().map(|value| value.as_ref())),
            scan_profile,
        )
        .map_err(|error| error.to_string())?;
    let mut profiles = Vec::new();
    for row in rows {
        profiles.push(row.map_err(|error| error.to_string())?);
    }
    Ok(profiles)
}

pub fn get_profile(store: &Store, id: &str) -> Result<Option<Profile>, String> {
    let query = format!("SELECT {PROFILE_COLUMNS} FROM footprint_profiles WHERE id = ?");
    store
        .connection()
        .query_row(&query, params![id], scan_profile)
        .optional()
        .map_err(|error| error.to_string())
}

/// Inserts a profile and its initial activities in one transaction.
pub fn insert_profile(
    store: &Store,
    profile: &Profile,
    activities: &[Activity],
) -> Result<(), String> {
    let transaction = store
        .connection()
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let location = profile.location.clone();
    transaction
        .execute(
            "INSERT INTO footprint_profiles
             (id, platform, category, username, url, state, source, service_key,
              public_name, public_photo_url, location_precision, location_lat,
              location_lon, location_label, display_name, public_profile_url,
              created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                profile.id,
                profile.platform,
                profile.category,
                profile.username,
                profile.url,
                profile.state,
                profile.source,
                profile.service_key,
                profile.public_name,
                profile.public_photo_url,
                location
                    .as_ref()
                    .map(|value| value.precision.as_str())
                    .unwrap_or(""),
                location.as_ref().map(|value| value.latitude),
                location.as_ref().map(|value| value.longitude),
                location
                    .as_ref()
                    .map(|value| value.label.as_str())
                    .unwrap_or(""),
                profile.display_name,
                profile.public_profile_url,
                profile.created_at,
                profile.updated_at,
            ],
        )
        .map_err(|error| error.to_string())?;
    for activity in activities {
        insert_activity_tx(&transaction, activity)?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

pub(super) fn insert_activity_tx(
    transaction: &rusqlite::Transaction<'_>,
    activity: &Activity,
) -> Result<(), String> {
    let location = activity.location.clone();
    transaction
        .execute(
            "INSERT INTO footprint_activity
             (id, profile_id, kind, title, timestamp, detail,
              location_precision, location_lat, location_lon, location_label)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                activity.id,
                activity.profile_id,
                activity.kind,
                activity.title,
                activity.timestamp,
                activity.detail,
                location
                    .as_ref()
                    .map(|value| value.precision.as_str())
                    .unwrap_or(""),
                location.as_ref().map(|value| value.latitude),
                location.as_ref().map(|value| value.longitude),
                location
                    .as_ref()
                    .map(|value| value.label.as_str())
                    .unwrap_or(""),
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Changes a profile's confirmation state. Returns `None` if the id is unknown.
pub fn update_profile_state(
    store: &Store,
    id: &str,
    state: &str,
    now: i64,
) -> Result<Option<Profile>, String> {
    if !super::model::PROFILE_STATES.contains(&state) {
        return Err(format!("unknown profile state {state:?}"));
    }
    let changed = store
        .connection()
        .execute(
            "UPDATE footprint_profiles SET state = ?, updated_at = ? WHERE id = ?",
            params![state, now, id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Ok(None);
    }
    get_profile(store, id)
}

fn scan_activity(row: &rusqlite::Row<'_>) -> rusqlite::Result<Activity> {
    let precision: Option<String> = row.get(6)?;
    let latitude: Option<f64> = row.get(7)?;
    let longitude: Option<f64> = row.get(8)?;
    let label: Option<String> = row.get(9)?;
    Ok(Activity {
        id: row.get(0)?,
        profile_id: row.get(1)?,
        kind: row.get(2)?,
        title: row.get(3)?,
        timestamp: row.get(4)?,
        detail: row.get(5)?,
        location: location_from_columns(precision, latitude, longitude, label),
    })
}

/// Lists dated activity for active (non-dismissed) profiles, newest first.
pub fn list_activities(store: &Store) -> Result<Vec<Activity>, String> {
    let query = "SELECT a.id, a.profile_id, a.kind, a.title, a.timestamp, a.detail,
                a.location_precision, a.location_lat, a.location_lon, a.location_label
         FROM footprint_activity a
         JOIN footprint_profiles p ON p.id = a.profile_id
         WHERE p.state != 'dismissed'
         ORDER BY a.timestamp DESC, a.id ASC";
    let connection = store.connection();
    let mut statement = connection
        .prepare(query)
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], scan_activity)
        .map_err(|error| error.to_string())?;
    let mut activities = Vec::new();
    for row in rows {
        activities.push(row.map_err(|error| error.to_string())?);
    }
    Ok(activities)
}

/// Collects unique locations from active profiles and their location activity.
pub fn list_locations(profiles: &[Profile], activities: &[Activity]) -> Vec<Location> {
    let mut seen = BTreeSet::new();
    let mut locations = Vec::new();
    let mut push = |location: &Location| {
        let key = format!(
            "{:.6}:{:.6}:{}:{}",
            location.latitude, location.longitude, location.precision, location.label
        );
        if seen.insert(key) {
            locations.push(location.clone());
        }
    };
    for profile in profiles {
        if let Some(location) = &profile.location {
            push(location);
        }
    }
    for activity in activities {
        if let Some(location) = &activity.location {
            push(location);
        }
    }
    locations.sort_by(|left, right| {
        left.label
            .cmp(&right.label)
            .then_with(|| left.latitude.total_cmp(&right.latitude))
            .then_with(|| left.longitude.total_cmp(&right.longitude))
            .then_with(|| left.precision.cmp(&right.precision))
    });
    locations
}

pub fn get_state(store: &Store, key: &str) -> Result<Option<String>, String> {
    store
        .connection()
        .query_row(
            "SELECT value FROM footprint_state WHERE key = ?",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())
}

pub fn set_state(store: &Store, key: &str, value: &str) -> Result<(), String> {
    store
        .connection()
        .execute(
            "INSERT INTO footprint_state (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    pub score: i64,
    pub profile_ids: Vec<String>,
    pub at: i64,
}

pub fn load_snapshot(store: &Store, key: &str) -> Result<Option<Snapshot>, String> {
    let Some(raw) = get_state(store, key)? else {
        return Ok(None);
    };
    let snapshot = serde_json::from_str::<Snapshot>(&raw)
        .map_err(|error| format!("stored footprint snapshot is malformed: {error}"))?;
    Ok(Some(snapshot))
}

pub fn save_snapshot(store: &Store, key: &str, snapshot: &Snapshot) -> Result<(), String> {
    let raw = serde_json::to_string(snapshot).map_err(|error| error.to_string())?;
    set_state(store, key, &raw)
}

/// Reads completion state of shared monitor tasks keyed by owner.
pub fn task_done_map(store: &Store) -> Result<HashMap<String, i64>, String> {
    let connection = store.connection();
    let mut statement = connection
        .prepare("SELECT owner, MAX(done) FROM monitor_tasks GROUP BY owner")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut map = HashMap::new();
    for row in rows {
        let (owner, done) = row.map_err(|error| error.to_string())?;
        map.insert(owner, done);
    }
    Ok(map)
}

/// Creates missing shared manual tasks for the active plan steps.
pub fn create_plan_tasks(store: &Store, steps: &[PlanStep], now: i64) -> Result<usize, String> {
    let transaction = store
        .connection()
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut created = 0usize;
    for step in steps {
        let owner = format!("footprint:{}", step.id);
        let existing: Option<i64> = transaction
            .query_row(
                "SELECT 1 FROM monitor_tasks WHERE owner = ? LIMIT 1",
                params![owner],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if existing.is_some() {
            continue;
        }
        transaction
            .execute(
                "INSERT INTO monitor_tasks (id, owner, title, done, created_at)
                 VALUES (?, ?, ?, 0, ?)",
                params![owner, owner, step.text, now],
            )
            .map_err(|error| error.to_string())?;
        created += 1;
    }
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(created)
}
