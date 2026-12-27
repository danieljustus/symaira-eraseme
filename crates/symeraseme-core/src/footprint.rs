//! Local digital footprint inventory, scoring, action plan and monthly
//! re-scan diff. These actions perform no external discovery or model call;
//! the separate, explicit opt-in lookups live in [`sites`] (usernames) and
//! [`registrations`] (own email addresses).
//!
//! The parent integrates this module through [`execute`]. Every response is a
//! JSON object; all timestamps are Unix seconds (`i64`) and all keys are
//! snake_case.

mod alerts;
mod model;
mod plan;
mod platforms;
pub mod registrations;
mod report;
mod score;
pub mod sites;
mod storage;
mod takeout;

pub use model::{Activity, CATEGORIES, Location, PlanStep, Profile, TIMELINE_TYPES, TimelineEvent};
pub use platforms::Platform;
pub use registrations::{
    LiveRegistrationTransport, RegistrationResult, RegistrationTransport, record_registrations,
};
pub use score::{FactorCounts, FactorScore, ScoreOutput, SummaryGenerator};
pub use sites::{
    LiveScanTransport, ScanHit, ScanOutcome, ScanResult, ScanTransport, record_hits,
    scan_with_transport, site_names, validate_username,
};
pub use storage::Snapshot;

use crate::storage::Store;
use alerts::{AlertView, parse_alerts};
use model::{
    stable_id, valid_activity_type, valid_category, valid_location_precision, valid_source,
    valid_timeline_type,
};
use report::ReportData;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// One month between automatic footprint re-scans.
pub const MONTHLY_INTERVAL_SECONDS: i64 = 30 * 24 * 60 * 60;

/// Footprint worker entry point.
///
/// `alerts` are the parent's alert objects in all states. `now` is Unix
/// seconds. Actions: `overview`, `list`, `add`, `confirm`, `dismiss`,
/// `timeline`, `score`, `plan`, `report`, `monthly`.
pub fn execute(
    store: &Store,
    action: &str,
    args: &Value,
    alerts: &[Value],
    now: i64,
) -> Result<Value, String> {
    if !args.is_null() && !args.is_object() {
        return Err("footprint arguments must be a JSON object".to_owned());
    }
    storage::ensure_schema(store)?;
    if action == "import_google_takeout" {
        return takeout::import(store, &required_str(args, "path")?, now);
    }
    if action == "monthly" {
        return monthly(store, args, alerts, now);
    }
    storage::seed_from_alerts(store, alerts, now)?;
    match action {
        "overview" => overview(store, args, alerts, now),
        "list" => list(store, args, alerts),
        "add" => add(store, args, now),
        "confirm" => change_state(store, args, "confirmed", now),
        "dismiss" => change_state(store, args, "dismissed", now),
        "timeline" => timeline(store, args, alerts),
        "score" => score_action(store, args, alerts),
        "plan" => plan_action(store, args, alerts, now),
        "report" => report_action(store, args, alerts, now),
        other => Err(format!("unknown footprint action {other:?}")),
    }
}

fn active_profiles(store: &Store) -> Result<Vec<Profile>, String> {
    storage::list_profiles(store, false, None)
}

fn overview(store: &Store, args: &Value, alerts: &[Value], now: i64) -> Result<Value, String> {
    let report_data = build_report_data(store, args, alerts, now)?;
    let ReportData {
        score: score_output,
        profiles,
        activities,
        timeline: timeline_events,
        locations,
        plan: plan_steps,
        ..
    } = &report_data;
    let report_html = report::render_report(&report_data, true);
    Ok(json!({
        "score": score_output.score,
        "level": score_output.level,
        "summary": score_output.summary,
        "top_risks": score_output.top_risks,
        "profiles": profiles.iter().map(Profile::summary_value).collect::<Vec<_>>(),
        "activity": activities.iter().map(Activity::event_value).collect::<Vec<_>>(),
        "timeline": timeline_events.iter().map(TimelineEvent::to_value).collect::<Vec<_>>(),
        "locations": locations.iter().map(Location::to_value).collect::<Vec<_>>(),
        "plan": plan_steps.iter().map(PlanStep::to_value).collect::<Vec<_>>(),
        "report_html": report_html,
    }))
}

fn list(store: &Store, args: &Value, _alerts: &[Value]) -> Result<Value, String> {
    let state = arg_str(args, "state")?.filter(|value| !value.is_empty());
    let include_dismissed = arg_bool(args, "include_dismissed")?.unwrap_or(false);
    let detail = arg_bool(args, "detail")?.unwrap_or(false);
    let profiles = storage::list_profiles(store, include_dismissed, state)?;
    let values = if detail {
        profiles
            .iter()
            .map(Profile::detail_value)
            .collect::<Vec<_>>()
    } else {
        profiles
            .iter()
            .map(Profile::summary_value)
            .collect::<Vec<_>>()
    };
    Ok(json!({ "profiles": values }))
}

/// Reads an optional address that the report and the app turn into a link.
fn arg_web_url(args: &Value, key: &str) -> Result<String, String> {
    let value = arg_str(args, key)?.unwrap_or("").trim();
    if !value.is_empty() && !model::is_web_url(value) {
        return Err(format!("{key} must start with https:// or http://"));
    }
    Ok(value.to_owned())
}

fn add(store: &Store, args: &Value, now: i64) -> Result<Value, String> {
    let raw_platform = required_str(args, "platform")?;
    let platform = match platforms::find(&raw_platform) {
        Some(platform) => platform.id.clone(),
        None => raw_platform.trim().to_ascii_lowercase(),
    };
    if platform.is_empty() {
        return Err("platform must not be empty".to_owned());
    }
    let known = platforms::find(&platform);
    let category = match arg_str(args, "category")?.filter(|value| !value.is_empty()) {
        Some(value) => value.to_owned(),
        None => known
            .map(|platform| platform.category.clone())
            .unwrap_or_else(|| "other".to_owned()),
    };
    if !valid_category(&category) {
        return Err(format!(
            "category must be one of: {}",
            CATEGORIES.join(", ")
        ));
    }
    let username = arg_str(args, "username")?.unwrap_or("").trim().to_owned();
    let url = arg_web_url(args, "url")?;
    let source = arg_str(args, "source")?.unwrap_or("user").to_owned();
    if !valid_source(&source) {
        return Err(format!(
            "source must be one of: {}",
            model::PROFILE_SOURCES.join(", ")
        ));
    }
    let state = arg_str(args, "state")?
        .unwrap_or("likely_account")
        .to_owned();
    if !model::PROFILE_STATES.contains(&state.as_str()) {
        return Err(format!(
            "state must be one of: {}",
            model::PROFILE_STATES.join(", ")
        ));
    }
    let id = match arg_str(args, "id")?.filter(|value| !value.trim().is_empty()) {
        Some(value) => value.trim().to_owned(),
        None => stable_id("fp", &[&platform, &username, &source]),
    };
    if storage::get_profile(store, &id)?.is_some() {
        return Err(format!("profile already exists: {id}"));
    }
    let location = parse_location(args)?;
    let profile = Profile {
        id: id.clone(),
        platform,
        category,
        username,
        url,
        state,
        source,
        service_key: String::new(),
        public_name: arg_str(args, "public_name")?
            .unwrap_or("")
            .trim()
            .to_owned(),
        public_photo_url: arg_web_url(args, "public_photo_url")?,
        location,
        display_name: arg_str(args, "display_name")?
            .unwrap_or("")
            .trim()
            .to_owned(),
        public_profile_url: arg_web_url(args, "public_profile_url")?,
        created_at: now,
        updated_at: now,
    };
    let activities = parse_activities(args, &id)?;
    storage::insert_profile(store, &profile, &activities)?;
    let profiles = active_profiles(store)?;
    Ok(json!({
        "profile": profile.detail_value(),
        "profiles": profiles.iter().map(Profile::summary_value).collect::<Vec<_>>(),
    }))
}

fn change_state(store: &Store, args: &Value, state: &str, now: i64) -> Result<Value, String> {
    let id = required_str(args, "id")?;
    let Some(profile) = storage::update_profile_state(store, &id, state, now)? else {
        return Err(format!("profile not found: {id}"));
    };
    let profiles = active_profiles(store)?;
    Ok(json!({
        "profile": profile.summary_value(),
        "profiles": profiles.iter().map(Profile::summary_value).collect::<Vec<_>>(),
    }))
}

fn timeline(store: &Store, args: &Value, alerts: &[Value]) -> Result<Value, String> {
    let filter = arg_str(args, "type")?.filter(|value| !value.is_empty());
    if let Some(kind) = filter
        && !valid_timeline_type(kind)
    {
        return Err(format!(
            "timeline type must be one of: {}",
            TIMELINE_TYPES.join(", ")
        ));
    }
    let activities = storage::list_activities(store)?;
    let events = build_timeline(alerts, &activities, filter)?;
    Ok(json!({
        "timeline": events.iter().map(TimelineEvent::to_value).collect::<Vec<_>>(),
    }))
}

fn score_action(store: &Store, args: &Value, alerts: &[Value]) -> Result<Value, String> {
    let profiles = active_profiles(store)?;
    let enabled = summary_enabled(args)?;
    let output = score::score_output_enabled(&profiles, alerts, enabled);
    Ok(output.to_value())
}

fn plan_action(store: &Store, args: &Value, alerts: &[Value], now: i64) -> Result<Value, String> {
    let profiles = active_profiles(store)?;
    let done_map = storage::task_done_map(store)?;
    let steps = plan::generate_plan(&profiles, alerts, &done_map)?;
    let create_tasks = arg_bool(args, "create_tasks")?.unwrap_or(false);
    let created = if create_tasks {
        storage::create_plan_tasks(store, &steps, now)?
    } else {
        0
    };
    Ok(json!({
        "plan": steps.iter().map(PlanStep::to_value).collect::<Vec<_>>(),
        "created_tasks": created,
    }))
}

fn report_action(store: &Store, args: &Value, alerts: &[Value], now: i64) -> Result<Value, String> {
    let redact = arg_bool(args, "redact")?.unwrap_or(false);
    let data = build_report_data(store, args, alerts, now)?;
    let score_output = &data.score;
    let report_html = report::render_report(&data, redact);
    save_current_snapshot(store, &data.profiles, score_output.score, now)?;
    Ok(json!({
        "report_html": report_html,
        "redacted": redact,
        "score": score_output.score,
        "level": score_output.level,
        "summary": score_output.summary,
        "top_risks": score_output.top_risks,
    }))
}

fn monthly(store: &Store, args: &Value, alerts: &[Value], now: i64) -> Result<Value, String> {
    if let Some(raw) = storage::get_state(store, "last_monthly_at")? {
        let last = raw
            .parse::<i64>()
            .map_err(|_| "stored last_monthly_at is malformed".to_owned())?;
        let elapsed = now.saturating_sub(last);
        if elapsed < MONTHLY_INTERVAL_SECONDS {
            return Ok(json!({
                "changed": false,
                "skipped": true,
                "reason": "interval_not_elapsed",
                "last_run": last,
                "next_run": last.saturating_add(MONTHLY_INTERVAL_SECONDS),
            }));
        }
    }
    storage::seed_from_alerts(store, alerts, now)?;
    let profiles = active_profiles(store)?;
    let enabled = summary_enabled(args)?;
    let score_output = score::score_output_enabled(&profiles, alerts, enabled);
    let previous = match storage::load_snapshot(store, "last_report")? {
        Some(snapshot) => Some(snapshot),
        None => storage::load_snapshot(store, "last_monthly")?,
    };
    let current = Snapshot {
        score: score_output.score,
        profile_ids: profiles.iter().map(|profile| profile.id.clone()).collect(),
        at: now,
    };
    let baseline = previous.is_none();
    let new_profiles = match &previous {
        Some(previous) => {
            let known: BTreeSet<&str> = previous.profile_ids.iter().map(String::as_str).collect();
            profiles
                .iter()
                .filter(|profile| !known.contains(profile.id.as_str()))
                .collect::<Vec<_>>()
        }
        None => Vec::new(),
    };
    let previous_score = previous.as_ref().map(|snapshot| snapshot.score);
    let score_change = previous_score
        .map(|score| score_output.score.saturating_sub(score))
        .unwrap_or(0);
    let changed = !baseline && (!new_profiles.is_empty() || score_change != 0);
    storage::save_snapshot(store, "last_monthly", &current)?;
    storage::save_snapshot(store, "last_report", &current)?;
    storage::set_state(store, "last_monthly_at", &now.to_string())?;
    Ok(json!({
        "changed": changed,
        "skipped": false,
        "baseline": baseline,
        "new_profiles": new_profiles.iter().map(|profile| profile.summary_value()).collect::<Vec<_>>(),
        "removed_profile_ids": match &previous {
            Some(previous) => {
                let current_ids: BTreeSet<&str> = current.profile_ids.iter().map(String::as_str).collect();
                previous.profile_ids.iter().filter(|id| !current_ids.contains(id.as_str())).cloned().collect::<Vec<_>>()
            }
            None => Vec::new(),
        },
        "score_change": score_change,
        "previous_score": previous_score,
        "score": score_output.score,
        "level": score_output.level,
        "summary": score_output.summary,
        "top_risks": score_output.top_risks,
        "last_run": now,
        "next_run": now.saturating_add(MONTHLY_INTERVAL_SECONDS),
    }))
}

fn build_timeline(
    alerts: &[Value],
    activities: &[Activity],
    filter: Option<&str>,
) -> Result<Vec<TimelineEvent>, String> {
    let mut events = Vec::new();
    let mut seen = BTreeSet::new();
    for alert in parse_alerts(alerts) {
        let id = format!("alert:{}", alert.id);
        if !seen.insert(id.clone()) {
            continue;
        }
        events.push(TimelineEvent {
            id,
            kind: "data_leak".to_owned(),
            title: alert_timeline_title(&alert),
            timestamp: alert.discovered_at,
        });
    }
    for activity in activities {
        if !seen.insert(activity.id.clone()) {
            continue;
        }
        events.push(TimelineEvent {
            id: activity.id.clone(),
            kind: activity.kind.clone(),
            title: activity.title.clone(),
            timestamp: activity.timestamp,
        });
    }
    if let Some(filter) = filter {
        events.retain(|event| event.kind == filter);
    }
    events.sort_by(|left, right| {
        right
            .timestamp
            .cmp(&left.timestamp)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(events)
}

fn alert_timeline_title(alert: &AlertView) -> String {
    let mut title = format!("Data leak: {}", alert.service_label());
    if !alert.domain.trim().is_empty() {
        title.push_str(&format!(" ({})", alert.domain.trim()));
    }
    if !alert.address.trim().is_empty() {
        title.push_str(&format!(" for {}", alert.address.trim()));
    }
    title
}

fn build_report_data(
    store: &Store,
    args: &Value,
    alerts: &[Value],
    now: i64,
) -> Result<ReportData, String> {
    let profiles = active_profiles(store)?;
    let activities = storage::list_activities(store)?;
    let timeline_events = build_timeline(alerts, &activities, None)?;
    let locations = storage::list_locations(&profiles, &activities);
    let score = score::score_output_enabled(&profiles, alerts, summary_enabled(args)?);
    let plan_steps = plan::generate_plan(&profiles, alerts, &storage::task_done_map(store)?)?;
    let alert_addresses = parse_alerts(alerts)
        .into_iter()
        .map(|alert| alert.address)
        .filter(|address| !address.trim().is_empty())
        .collect::<Vec<_>>();
    Ok(ReportData {
        score,
        profiles,
        activities,
        timeline: timeline_events,
        locations,
        plan: plan_steps,
        alert_addresses,
        now,
    })
}

fn save_current_snapshot(
    store: &Store,
    profiles: &[Profile],
    score: i64,
    now: i64,
) -> Result<(), String> {
    let snapshot = Snapshot {
        score,
        profile_ids: profiles.iter().map(|profile| profile.id.clone()).collect(),
        at: now,
    };
    storage::save_snapshot(store, "last_report", &snapshot)
}

fn summary_enabled(args: &Value) -> Result<bool, String> {
    if let Some(value) = arg_bool(args, "summary")? {
        return Ok(value);
    }
    Ok(match std::env::var("SYMERASEME_FOOTPRINT_SUMMARY") {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "local" | "yes"
        ),
        Err(_) => false,
    })
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.as_str())),
        Some(_) => Err(format!("argument {key:?} must be a string")),
    }
}

fn required_str(args: &Value, key: &str) -> Result<String, String> {
    let value = arg_str(args, key)?
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    if value.is_empty() {
        return Err(format!("argument {key:?} is required"));
    }
    Ok(value)
}

fn arg_bool(args: &Value, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!("argument {key:?} must be a boolean")),
    }
}

fn parse_location(args: &Value) -> Result<Option<Location>, String> {
    let source = match args.get("location") {
        Some(Value::Object(object)) => Value::Object(object.clone()),
        Some(Value::Null) | None => args.clone(),
        Some(_) => return Err("argument \"location\" must be an object".to_owned()),
    };
    let latitude = match source.get("latitude") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_f64()
                .ok_or_else(|| "latitude must be a number".to_owned())?,
        ),
    };
    let longitude = match source.get("longitude") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_f64()
                .ok_or_else(|| "longitude must be a number".to_owned())?,
        ),
    };
    let precision = source
        .get("precision")
        .and_then(Value::as_str)
        .unwrap_or("city")
        .to_owned();
    let label = source
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let has_location_fields = latitude.is_some()
        || longitude.is_some()
        || source.get("precision").is_some()
        || source.get("label").is_some();
    if !has_location_fields {
        return Ok(None);
    }
    let (latitude, longitude) = match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => (latitude, longitude),
        _ => return Err("location requires both latitude and longitude".to_owned()),
    };
    if !valid_location_precision(&precision) {
        return Err(format!(
            "location precision must be one of: {}",
            model::LOCATION_PRECISIONS.join(", ")
        ));
    }
    let location = Location {
        latitude,
        longitude,
        precision,
        label,
    };
    location.validate()?;
    Ok(Some(location))
}

fn parse_location_value(value: &Value) -> Result<Option<Location>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let object = value
        .as_object()
        .ok_or_else(|| "activity location must be an object".to_owned())?;
    let wrapped = Value::Object({
        let mut map = Map::new();
        map.insert("location".to_owned(), Value::Object(object.clone()));
        map
    });
    parse_location(&wrapped)
}

fn parse_activities(args: &Value, profile_id: &str) -> Result<Vec<Activity>, String> {
    let Some(raw) = args.get("activity") else {
        return Ok(Vec::new());
    };
    if raw.is_null() {
        return Ok(Vec::new());
    }
    let array = raw
        .as_array()
        .ok_or_else(|| "argument \"activity\" must be an array".to_owned())?;
    let mut activities = Vec::with_capacity(array.len());
    for (index, item) in array.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("activity[{index}] must be an object"))?;
        let kind = object
            .get("type")
            .or_else(|| object.get("kind"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("activity[{index}].type is required"))?
            .to_owned();
        if !valid_activity_type(&kind) {
            return Err(format!(
                "activity[{index}].type must be one of: {}",
                model::ACTIVITY_TYPES.join(", ")
            ));
        }
        let title = object
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("activity[{index}].title is required"))?
            .to_owned();
        let timestamp = object
            .get("timestamp")
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("activity[{index}].timestamp must be an integer"))?;
        let detail = object
            .get("detail")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let location = match object.get("location") {
            Some(value) => parse_location_value(value)?,
            None => None,
        };
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                stable_id("act", &[profile_id, &kind, &title, &timestamp.to_string()])
            });
        activities.push(Activity {
            id,
            profile_id: profile_id.to_owned(),
            kind,
            title,
            timestamp,
            detail,
            location,
        });
    }
    Ok(activities)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{SCHEMA_VERSION, Store};
    use serde_json::json;

    fn open_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = Store::open(dir.path().join("test.db")).expect("open store");
        (dir, store)
    }

    fn alert(
        id: &str,
        breach: &str,
        domain: &str,
        state: &str,
        password_risk: &str,
        address: &str,
        discovered_at: i64,
    ) -> Value {
        json!({
            "id": id,
            "asset_id": "asset_1",
            "address": address,
            "breach": breach,
            "domain": domain,
            "breach_date": "2024-01-01",
            "classes": ["Email addresses"],
            "password_risk": password_risk,
            "records": 100,
            "description": "documented fixture",
            "sources": ["xposedornot"],
            "risk": "high",
            "state": state,
            "discovered_at": discovered_at,
            "steps": [],
            "ready_to_resolve": false
        })
    }

    fn add_profile(store: &Store, args: Value, now: i64) -> String {
        let result = execute(store, "add", &args, &[], now).expect("add profile");
        result["profile"]["id"]
            .as_str()
            .expect("profile id")
            .to_owned()
    }

    fn summary_ids(profiles: &Value) -> Vec<String> {
        profiles["profiles"]
            .as_array()
            .expect("profiles array")
            .iter()
            .map(|profile| profile["id"].as_str().expect("id").to_owned())
            .collect()
    }

    #[test]
    fn schema_is_additive_and_upgrade_preserves_existing_rows() {
        let (_dir, store) = open_store();
        assert_eq!(store.user_version().expect("version"), SCHEMA_VERSION);
        store
            .connection()
            .execute(
                "INSERT INTO manual_tasks (broker_id, broker_name, form_url) VALUES ('x', 'X', 'https://x.example')",
                [],
            )
            .expect("insert existing task");
        let first = execute(&store, "list", &json!({}), &[], 100).expect("list");
        assert_eq!(first["profiles"].as_array().expect("array").len(), 0);
        assert_eq!(store.user_version().expect("version"), SCHEMA_VERSION);
        let manual_tasks: i64 = store
            .connection()
            .query_row("SELECT COUNT(*) FROM manual_tasks", [], |row| row.get(0))
            .expect("count manual tasks");
        assert_eq!(manual_tasks, 1);
        for table in [
            "monitor_tasks",
            "footprint_profiles",
            "footprint_activity",
            "footprint_state",
        ] {
            let count: i64 = store
                .connection()
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
                    rusqlite::params![table],
                    |row| row.get(0),
                )
                .expect("table lookup");
            assert_eq!(count, 1, "missing table {table}");
        }
        // Repeated initialization is idempotent and keeps user_version at 2.
        execute(&store, "list", &json!({}), &[], 101).expect("second list");
        assert_eq!(store.user_version().expect("version"), SCHEMA_VERSION);
    }

    #[test]
    fn breached_services_seed_once_and_dismissal_is_sticky() {
        let (_dir, store) = open_store();
        let alerts = vec![
            alert(
                "a1",
                "LinkedIn",
                "linkedin.com",
                "unresolved",
                "PlainText",
                "alice@example.com",
                300,
            ),
            alert(
                "a2",
                "LinkedIn",
                "www.linkedin.com",
                "resolved",
                "None",
                "alice@example.com",
                100,
            ),
            alert(
                "a3",
                "OtherService",
                "other.example",
                "resolved",
                "None",
                "alice@example.com",
                200,
            ),
        ];
        let first = execute(&store, "overview", &json!({}), &alerts, 1_000).expect("overview");
        let profiles = first["profiles"].as_array().expect("profiles");
        assert_eq!(profiles.len(), 2);
        assert!(
            profiles
                .iter()
                .all(|profile| profile["state"] == "likely_account")
        );
        let linkedin = profiles
            .iter()
            .find(|profile| profile["platform"] == "linkedin")
            .expect("linkedin profile");
        let linkedin_id = linkedin["id"].as_str().expect("id").to_owned();
        let other_id = profiles
            .iter()
            .find(|profile| profile["platform"] == "other.example")
            .expect("other profile")["id"]
            .as_str()
            .expect("id")
            .to_owned();

        // Re-scanning with the same alerts creates no duplicate.
        let second = execute(&store, "overview", &json!({}), &alerts, 1_100).expect("overview");
        assert_eq!(second["profiles"].as_array().expect("profiles").len(), 2);

        let detailed = execute(&store, "list", &json!({ "detail": true }), &alerts, 1_200)
            .expect("list detail");
        let linkedin_detail = detailed["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .find(|profile| profile["id"] == linkedin_id)
            .expect("linkedin detail");
        assert_eq!(linkedin_detail["source"], "breach_data");

        let dismissed = execute(
            &store,
            "dismiss",
            &json!({ "id": linkedin_id }),
            &alerts,
            1_300,
        )
        .expect("dismiss");
        assert_eq!(dismissed["profile"]["state"], "dismissed");

        // Same alert never suggests the dismissed entry again.
        let after = execute(&store, "overview", &json!({}), &alerts, 1_400).expect("overview");
        let ids: Vec<String> = after["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .map(|profile| profile["id"].as_str().expect("id").to_owned())
            .collect();
        assert_eq!(ids, vec![other_id.clone()]);
        let dismissed_list = execute(
            &store,
            "list",
            &json!({ "state": "dismissed" }),
            &alerts,
            1_500,
        )
        .expect("dismissed list");
        assert_eq!(summary_ids(&dismissed_list), vec![linkedin_id]);
    }

    #[test]
    fn confirmed_entries_keep_attributes_across_rescans() {
        let (_dir, store) = open_store();
        let id = add_profile(
            &store,
            json!({
                "platform": "instagram",
                "username": "alice_ig",
                "url": "https://instagram.com/alice_ig",
                "public_name": "Alice Example",
                "public_photo_url": "https://example.com/alice.jpg",
                "display_name": "Alice Example",
                "public_profile_url": "https://instagram.com/alice_ig",
                "location": {
                    "latitude": 52.52,
                    "longitude": 13.405,
                    "precision": "city",
                    "label": "Berlin"
                },
                "activity": [
                    {
                        "type": "account_activity",
                        "title": "Last seen",
                        "timestamp": 500
                    }
                ]
            }),
            1_000,
        );
        let confirmed = execute(
            &store,
            "confirm",
            &json!({ "id": id }),
            &[alert(
                "a1",
                "Instagram",
                "instagram.com",
                "unresolved",
                "None",
                "alice@example.com",
                100,
            )],
            1_100,
        )
        .expect("confirm");
        assert_eq!(confirmed["profile"]["state"], "confirmed");

        let alerts = vec![alert(
            "a2",
            "Instagram",
            "instagram.com",
            "resolved",
            "None",
            "alice@example.com",
            200,
        )];
        for tick in [1_200, 1_300] {
            execute(&store, "overview", &json!({}), &alerts, tick).expect("overview");
        }
        let detail = execute(
            &store,
            "list",
            &json!({ "detail": true, "state": "confirmed" }),
            &alerts,
            1_400,
        )
        .expect("list detail");
        let profiles = detail["profiles"].as_array().expect("profiles");
        assert_eq!(
            profiles.len(),
            1,
            "seed must not duplicate confirmed platform"
        );
        let profile = &profiles[0];
        assert_eq!(profile["id"], id);
        assert_eq!(profile["public_name"], "Alice Example");
        assert_eq!(profile["public_photo_url"], "https://example.com/alice.jpg");
        assert_eq!(profile["display_name"], "Alice Example");
        assert_eq!(
            profile["public_profile_url"],
            "https://instagram.com/alice_ig"
        );
        assert_eq!(profile["location"]["label"], "Berlin");
        assert_eq!(profile["location"]["precision"], "city");
    }

    #[test]
    fn profile_counts_by_category_and_timeline_filters() {
        let (_dir, store) = open_store();
        add_profile(
            &store,
            json!({
                "platform": "instagram",
                "category": "social_media",
                "username": "a_alice",
                "activity": [
                    { "type": "account_activity", "title": "Login", "timestamp": 300 },
                    { "type": "profile_update", "title": "Photo update", "timestamp": 200 },
                    { "type": "location_activity", "title": "Checked in", "timestamp": 400,
                      "location": { "latitude": 48.1, "longitude": 11.5, "precision": "city", "label": "Munich" } }
                ]
            }),
            1_000,
        );
        add_profile(
            &store,
            json!({ "platform": "x", "category": "social_media", "username": "a_x" }),
            1_001,
        );
        add_profile(
            &store,
            json!({ "platform": "steam", "category": "gaming", "username": "a_steam" }),
            1_002,
        );
        add_profile(
            &store,
            json!({ "platform": "custom", "category": "other", "username": "a_other" }),
            1_003,
        );
        let listed = execute(&store, "list", &json!({}), &[], 2_000).expect("list");
        let mut counts = std::collections::BTreeMap::new();
        for profile in listed["profiles"].as_array().expect("profiles") {
            *counts
                .entry(profile["category"].as_str().expect("category").to_owned())
                .or_insert(0) += 1;
        }
        assert_eq!(counts.get("social_media"), Some(&2));
        assert_eq!(counts.get("gaming"), Some(&1));
        assert_eq!(counts.get("other"), Some(&1));

        let alerts = vec![alert(
            "a1",
            "LinkedIn",
            "linkedin.com",
            "unresolved",
            "PlainText",
            "a@example.com",
            350,
        )];
        let all = execute(&store, "timeline", &json!({}), &alerts, 3_000).expect("timeline");
        let timestamps: Vec<i64> = all["timeline"]
            .as_array()
            .expect("timeline")
            .iter()
            .map(|event| event["timestamp"].as_i64().expect("timestamp"))
            .collect();
        assert_eq!(timestamps, vec![400, 350, 300, 200]);
        let types: Vec<&str> = all["timeline"]
            .as_array()
            .expect("timeline")
            .iter()
            .map(|event| event["type"].as_str().expect("type"))
            .collect();
        assert_eq!(
            types,
            vec![
                "location_activity",
                "data_leak",
                "account_activity",
                "profile_update"
            ]
        );
        let leaks = execute(
            &store,
            "timeline",
            &json!({ "type": "data_leak" }),
            &alerts,
            3_000,
        )
        .expect("filtered timeline");
        assert_eq!(leaks["timeline"].as_array().expect("timeline").len(), 1);
        assert_eq!(leaks["timeline"][0]["type"], "data_leak");
        let updates = execute(
            &store,
            "timeline",
            &json!({ "type": "profile_update" }),
            &alerts,
            3_000,
        )
        .expect("filtered timeline");
        assert_eq!(updates["timeline"].as_array().expect("timeline").len(), 1);
        assert!(
            execute(
                &store,
                "timeline",
                &json!({ "type": "unknown" }),
                &alerts,
                3_000
            )
            .is_err()
        );

        let overview = execute(&store, "overview", &json!({}), &alerts, 3_000).expect("overview");
        let activity_timestamps: Vec<i64> = overview["activity"]
            .as_array()
            .expect("activity")
            .iter()
            .map(|event| event["timestamp"].as_i64().expect("timestamp"))
            .collect();
        assert_eq!(activity_timestamps, vec![400, 300, 200]);
        assert_eq!(
            overview["locations"].as_array().expect("locations").len(),
            1
        );
        assert_eq!(overview["locations"][0]["label"], "Munich");
    }

    #[test]
    fn score_action_is_deterministic_and_breakdown_is_visible() {
        let (_dir, store) = open_store();
        add_profile(
            &store,
            json!({
                "platform": "instagram",
                "username": "score_user",
                "public_name": "Score User",
                "public_photo_url": "https://example.com/photo.jpg",
                "display_name": "Score User",
                "public_profile_url": "https://instagram.com/score_user",
                "location": { "latitude": 1.0, "longitude": 2.0, "precision": "exact", "label": "Home" }
            }),
            1_000,
        );
        add_profile(
            &store,
            json!({
                "platform": "x",
                "username": "score_user_x",
                "display_name": "Score User"
            }),
            1_001,
        );
        let alerts = vec![alert(
            "a1",
            "LinkedIn",
            "linkedin.com",
            "unresolved",
            "EasyToCrack",
            "score@example.com",
            100,
        )];
        let first = execute(&store, "score", &json!({}), &alerts, 2_000).expect("score");
        let second = execute(&store, "score", &json!({}), &alerts, 2_000).expect("score");
        assert_eq!(first, second);
        let factors = first["factors"].as_array().expect("factors");
        assert_eq!(factors.len(), 7);
        let password_factor = factors
            .iter()
            .find(|factor| factor["id"] == "unresolved_password_alerts")
            .expect("password factor");
        assert_eq!(password_factor["points"], 25);
        assert!(first["score"].as_i64().expect("score") >= 25);
        assert!(first["level"].is_string());
        assert!(!first["top_risks"].as_array().expect("risks").is_empty());
        // Default is deterministic template summary; summary switch is off.
        assert_eq!(first["summary_source"], "template");
    }

    #[test]
    fn hibp_password_class_drives_score_factor_and_credential_plan_step() {
        let (_dir, store) = open_store();
        let alerts = vec![json!({
            "id": "hibp-password",
            "asset_id": "asset_1",
            "address": "alice@example.com",
            "breach": "Adobe",
            "domain": "adobe.com",
            "breach_date": "2013-10-04",
            "classes": ["Email addresses", "Passwords"],
            "password_risk": "unknown",
            "records": 152,
            "description": "HIBP fixture",
            "sources": ["hibp"],
            "risk": "high",
            "state": "unresolved",
            "discovered_at": 100,
            "steps": [],
            "ready_to_resolve": false
        })];
        let score = execute(&store, "score", &json!({}), &alerts, 2_000).expect("score");
        let password_factor = score["factors"]
            .as_array()
            .expect("factors")
            .iter()
            .find(|factor| factor["id"] == "unresolved_password_alerts")
            .expect("password factor");
        assert_eq!(password_factor["count"], 1);
        assert_eq!(password_factor["points"], 25);
        assert!(
            !score["top_risks"].as_array().expect("risks").is_empty(),
            "HIBP password leaks must appear in top risks"
        );

        let plan = execute(&store, "plan", &json!({}), &alerts, 2_000).expect("plan");
        let credential_step = plan["plan"]
            .as_array()
            .expect("plan")
            .iter()
            .find(|step| step["id"] == "respond_exposed_credentials")
            .expect("credential remediation step");
        assert!(
            credential_step["text"]
                .as_str()
                .expect("text")
                .contains("Adobe"),
            "the step names the affected service: {credential_step}"
        );
    }

    #[test]
    fn plan_maps_factors_uses_registry_links_and_keeps_completed_tasks() {
        let (_dir, store) = open_store();
        let instagram = add_profile(
            &store,
            json!({
                "platform": "instagram",
                "username": "plan_user",
                "public_name": "Plan User",
                "public_photo_url": "https://example.com/plan.jpg",
                "display_name": "Shared Name",
                "public_profile_url": "https://instagram.com/plan_user",
                "location": { "latitude": 50.0, "longitude": 8.0, "precision": "exact", "label": "Home" }
            }),
            1_000,
        );
        add_profile(
            &store,
            json!({
                "platform": "x",
                "username": "plan_user_x",
                "display_name": "Shared Name"
            }),
            1_001,
        );
        let alerts = vec![alert(
            "a1",
            "LinkedIn",
            "linkedin.com",
            "unresolved",
            "PlainText",
            "plan@example.com",
            100,
        )];
        let generated = execute(
            &store,
            "plan",
            &json!({ "create_tasks": true }),
            &alerts,
            2_000,
        )
        .expect("plan");
        let steps = generated["plan"].as_array().expect("plan");
        let ids: Vec<&str> = steps
            .iter()
            .map(|step| step["id"].as_str().expect("step id"))
            .collect();
        for factor in score::FACTOR_DEFS {
            let mapped = plan::steps_for_factor(factor.id);
            assert!(!mapped.is_empty(), "factor {} mapping", factor.id);
            assert!(
                mapped.iter().any(|id| ids.contains(id)),
                "factor {} step missing from generated plan",
                factor.id
            );
        }
        for required in [
            "hygiene_macos_ios_app_permissions",
            "hygiene_browser_tracker_protection",
            "hygiene_cookie_cleanup",
        ] {
            assert!(ids.contains(&required));
        }
        let location_step = steps
            .iter()
            .find(|step| step["id"] == "restrict_location_sharing")
            .expect("location step");
        let links = location_step["links"].as_array().expect("links");
        assert!(
            links
                .iter()
                .any(|link| link == "https://www.instagram.com/accounts/privacy_and_security/")
        );
        assert_eq!(
            generated["created_tasks"].as_u64(),
            Some(steps.len() as u64)
        );
        let task_rows: i64 = store
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM monitor_tasks WHERE owner LIKE 'footprint:%'",
                [],
                |row| row.get(0),
            )
            .expect("task count");
        assert_eq!(task_rows, steps.len() as i64);

        store
            .connection()
            .execute(
                "UPDATE monitor_tasks SET done = 1 WHERE owner = 'footprint:restrict_location_sharing'",
                [],
            )
            .expect("complete task");
        let before_fix = execute(&store, "plan", &json!({}), &alerts, 2_100).expect("plan");
        let done_step = before_fix["plan"]
            .as_array()
            .expect("plan")
            .iter()
            .find(|step| step["id"] == "restrict_location_sharing")
            .expect("step present");
        assert_eq!(done_step["done"], true);

        // Dismiss the only profile with an exact location; the finding is fixed
        // and the step disappears, while the completed shared task remains.
        execute(
            &store,
            "dismiss",
            &json!({ "id": instagram }),
            &alerts,
            2_200,
        )
        .expect("dismiss");
        let after_fix = execute(
            &store,
            "plan",
            &json!({ "create_tasks": true }),
            &alerts,
            2_300,
        )
        .expect("plan after fix");
        assert!(
            !after_fix["plan"]
                .as_array()
                .expect("plan")
                .iter()
                .any(|step| step["id"] == "restrict_location_sharing")
        );
        let done_still: i64 = store
            .connection()
            .query_row(
                "SELECT done FROM monitor_tasks WHERE owner = 'footprint:restrict_location_sharing'",
                [],
                |row| row.get(0),
            )
            .expect("completed task remains");
        assert_eq!(done_still, 1);
        assert_eq!(after_fix["created_tasks"].as_u64(), Some(0));
    }

    #[test]
    fn only_web_addresses_are_accepted_and_linked() {
        let (_dir, store) = open_store();
        // A row an earlier release stored unchecked stays readable as text.
        let profile = json!({
            "platform": "github",
            "username": "alice",
            "url": "https://github.com/alice"
        });
        add_profile(&store, profile, 1_000);
        store
            .connection()
            .execute(
                "UPDATE footprint_profiles SET url = 'javascript:alert(1)'",
                [],
            )
            .unwrap();
        let report = execute(&store, "report", &json!({}), &[], 2_000).expect("report");
        let html = report["report_html"].as_str().expect("html");
        assert!(html.contains("javascript:alert(1)"));
        assert!(!html.contains("href=\"javascript:"));

        for key in ["url", "public_photo_url", "public_profile_url"] {
            for address in [
                "javascript:alert(1)",
                "file:///etc/passwd",
                "github.com/alice",
            ] {
                let mut args = json!({ "platform": "github", "username": "bob" });
                args[key] = json!(address);
                let error = execute(&store, "add", &args, &[], 1_000).expect_err(address);
                assert!(error.contains("https://"), "{error}");
            }
        }
    }

    #[test]
    fn report_contains_all_sections_and_redacts_addresses_and_usernames() {
        let (_dir, store) = open_store();
        add_profile(
            &store,
            json!({
                "platform": "instagram",
                "username": "alice_secret_name",
                "url": "https://instagram.com/alice_secret_name",
                "public_name": "Alice Example",
                "public_photo_url": "https://example.com/photo.jpg",
                "display_name": "alice_secret_name",
                "public_profile_url": "https://instagram.com/alice_secret_name",
                "location": { "latitude": 52.5, "longitude": 13.4, "precision": "city", "label": "Berlin" },
                "activity": [
                    {
                        "type": "account_activity",
                        "title": "Review by alice_secret_name <script>alert(1)</script>",
                        "timestamp": 400
                    }
                ]
            }),
            1_000,
        );
        let alerts = vec![alert(
            "a1",
            "LinkedIn",
            "linkedin.com",
            "unresolved",
            "PlainText",
            "alice@example.com",
            300,
        )];
        let plain = execute(&store, "report", &json!({}), &alerts, 2_000).expect("report");
        let plain_html = plain["report_html"].as_str().expect("html");
        for section in [
            "Risk score",
            "Top risks",
            "Profiles by category",
            "Active footprint",
            "Timeline",
            "Locations",
            "Action plan",
        ] {
            assert!(plain_html.contains(section), "missing section {section}");
        }
        assert!(plain_html.contains("alice_secret_name"));
        assert!(plain_html.contains("alice@example.com"));
        assert!(plain_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!plain_html.contains("<script>alert(1)</script>"));
        assert!(!plain_html.to_lowercase().contains("bearer "));
        assert!(!plain_html.to_lowercase().contains("api_key"));

        let redacted = execute(&store, "report", &json!({ "redact": true }), &alerts, 2_000)
            .expect("redacted report");
        let redacted_html = redacted["report_html"].as_str().expect("html");
        assert!(redacted_html.contains("[REDACTED-EMAIL]"));
        assert!(redacted_html.contains("[REDACTED-USERNAME]"));
        assert!(!redacted_html.contains("alice@example.com"));
        assert!(!redacted_html.contains("alice_secret_name"));
        for section in [
            "Risk score",
            "Top risks",
            "Profiles by category",
            "Active footprint",
            "Timeline",
            "Locations",
            "Action plan",
        ] {
            assert!(redacted_html.contains(section), "missing section {section}");
        }

        let overview = execute(&store, "overview", &json!({}), &alerts, 2_000).expect("overview");
        let overview_html = overview["report_html"].as_str().expect("html");
        assert!(overview_html.contains("[REDACTED-EMAIL]"));
        assert!(overview_html.contains("[REDACTED-USERNAME]"));
        assert!(!overview_html.contains("alice@example.com"));
        assert!(!overview_html.contains("alice_secret_name"));
    }

    #[test]
    fn redaction_masks_usernames_bounded_by_punctuation_and_unicode() {
        let (_dir, store) = open_store();
        let usernames = ["-alice", "@bob", "carol-", "müller"];
        for (platform, username) in ["github", "reddit", "mastodon", "x"]
            .into_iter()
            .zip(usernames)
        {
            add_profile(
                &store,
                json!({
                    "platform": platform,
                    "username": username,
                    "url": format!("https://example.com/{username}")
                }),
                1_000,
            );
        }
        let report = execute(&store, "report", &json!({ "redact": true }), &[], 2_000)
            .expect("redacted report");
        let html = report["report_html"].as_str().expect("html");
        assert!(html.contains("[REDACTED-USERNAME]"));
        for username in usernames {
            assert!(
                !html.contains(username),
                "redacted report exposed username {username}"
            );
        }
    }

    #[test]
    fn monthly_rescan_is_rate_limited_and_reports_new_profiles_and_score_change() {
        let (_dir, store) = open_store();
        let t0 = 1_000_000;
        add_profile(
            &store,
            json!({ "platform": "github", "username": "monthly_a" }),
            t0,
        );
        let baseline_report = execute(&store, "report", &json!({}), &[], t0).expect("report");
        let baseline_score = baseline_report["score"].as_i64().expect("score");

        let added_id = add_profile(
            &store,
            json!({
                "platform": "instagram",
                "username": "monthly_b",
                "location": { "latitude": 52.5, "longitude": 13.4, "precision": "exact", "label": "Home" }
            }),
            t0 + 5,
        );
        let monthly = execute(&store, "monthly", &json!({}), &[], t0 + 10).expect("monthly");
        assert_eq!(monthly["changed"], true);
        assert_eq!(monthly["skipped"], false);
        assert_eq!(monthly["baseline"], false);
        let new_profiles = monthly["new_profiles"].as_array().expect("new profiles");
        assert_eq!(new_profiles.len(), 1);
        assert_eq!(new_profiles[0]["id"], added_id);
        let second_score = monthly["score"].as_i64().expect("score");
        assert_eq!(monthly["previous_score"], baseline_score);
        assert_eq!(
            monthly["score_change"].as_i64(),
            Some(second_score - baseline_score)
        );
        assert_ne!(second_score, baseline_score);

        // Within one interval another call is skipped without touching state.
        let skipped =
            execute(&store, "monthly", &json!({}), &[], t0 + 11).expect("monthly skipped");
        assert_eq!(skipped["changed"], false);
        assert_eq!(skipped["skipped"], true);
        assert_eq!(skipped["reason"], "interval_not_elapsed");
        let stored_last = storage::get_state(&store, "last_monthly_at")
            .expect("state")
            .expect("last monthly");
        assert_eq!(stored_last, (t0 + 10).to_string());

        let third_id = add_profile(
            &store,
            json!({ "platform": "steam", "username": "monthly_c" }),
            t0 + 20,
        );
        let third = execute(
            &store,
            "monthly",
            &json!({}),
            &[],
            t0 + 10 + MONTHLY_INTERVAL_SECONDS,
        )
        .expect("monthly after interval");
        assert_eq!(third["changed"], true);
        let new_profiles = third["new_profiles"].as_array().expect("new profiles");
        assert_eq!(new_profiles.len(), 1);
        assert_eq!(new_profiles[0]["id"], third_id);
        assert_eq!(third["previous_score"], second_score);
        assert_eq!(
            third["score_change"].as_i64(),
            Some(third["score"].as_i64().expect("score") - second_score)
        );
    }

    #[test]
    fn add_validation_and_error_paths_fail_closed() {
        let (_dir, store) = open_store();
        assert!(execute(&store, "unknown", &json!({}), &[], 1).is_err());
        assert!(execute(&store, "add", &json!({}), &[], 1).is_err());
        assert!(
            execute(
                &store,
                "add",
                &json!({ "platform": "x", "category": "bogus" }),
                &[],
                1
            )
            .is_err()
        );
        assert!(
            execute(
                &store,
                "add",
                &json!({ "platform": "x", "latitude": 1.0 }),
                &[],
                1
            )
            .is_err()
        );
        assert!(
            execute(
                &store,
                "add",
                &json!({ "platform": "x", "latitude": 91.0, "longitude": 0.0 }),
                &[],
                1
            )
            .is_err()
        );
        assert!(execute(&store, "confirm", &json!({ "id": "missing" }), &[], 1).is_err());
        assert!(execute(&store, "dismiss", &json!({ "id": "missing" }), &[], 1).is_err());
        assert!(execute(&store, "list", &json!({ "state": "bogus" }), &[], 1).is_err());
        assert!(execute(&store, "score", &json!("not-an-object"), &[], 1).is_err());
        assert!(execute(&store, "list", &json!({ "detail": "yes" }), &[], 1).is_err());
    }
}
