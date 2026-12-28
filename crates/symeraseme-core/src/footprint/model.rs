//! Data model for the offline digital footprint inventory.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Closed set of profile confirmation states.
pub const PROFILE_STATES: [&str; 3] = ["likely_account", "confirmed", "dismissed"];

/// Closed set of profile sources, including explicit local imports.
pub const PROFILE_SOURCES: [&str; 5] = [
    "breach_data",
    "public_check",
    "registration_check",
    "import",
    "user",
];

/// Closed set of platform categories.
pub const CATEGORIES: [&str; 6] = [
    "social_media",
    "gaming",
    "productivity",
    "technology",
    "education",
    "other",
];

/// Closed set of timeline event types.
pub const TIMELINE_TYPES: [&str; 5] = [
    "data_leak",
    "account_activity",
    "profile_update",
    "location_activity",
    "other",
];

/// Closed set of activity event types stored per profile.
pub const ACTIVITY_TYPES: [&str; 4] = [
    "account_activity",
    "profile_update",
    "location_activity",
    "other",
];

/// Closed set of location precisions.
pub const LOCATION_PRECISIONS: [&str; 2] = ["city", "exact"];

/// A stored location with its precision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub precision: String,
    pub label: String,
}

impl Location {
    /// Validates the coordinate range and precision vocabulary.
    pub fn validate(&self) -> Result<(), String> {
        if !self.latitude.is_finite() || !(-90.0..=90.0).contains(&self.latitude) {
            return Err("latitude must be a finite number between -90 and 90".to_owned());
        }
        if !self.longitude.is_finite() || !(-180.0..=180.0).contains(&self.longitude) {
            return Err("longitude must be a finite number between -180 and 180".to_owned());
        }
        if !LOCATION_PRECISIONS.contains(&self.precision.as_str()) {
            return Err(format!(
                "location precision must be one of: {}",
                LOCATION_PRECISIONS.join(", ")
            ));
        }
        Ok(())
    }

    pub fn to_value(&self) -> Value {
        json!({
            "latitude": self.latitude,
            "longitude": self.longitude,
            "precision": self.precision,
            "label": self.label,
        })
    }
}

/// A profile in the user's footprint inventory and its exposure attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub platform: String,
    pub category: String,
    pub username: String,
    pub url: String,
    pub state: String,
    pub source: String,
    pub service_key: String,
    pub public_name: String,
    pub public_photo_url: String,
    pub location: Option<Location>,
    pub display_name: String,
    pub public_profile_url: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Profile {
    /// The compact MCP/overview profile shape fixed by the parent contract.
    pub fn summary_value(&self) -> Value {
        json!({
            "id": self.id,
            "platform": self.platform,
            "category": self.category,
            "username": self.username,
            "url": self.url,
            "state": self.state,
        })
    }

    /// Detailed shape returned only when the caller asks for `detail: true`.
    pub fn detail_value(&self) -> Value {
        json!({
            "id": self.id,
            "platform": self.platform,
            "category": self.category,
            "username": self.username,
            "url": self.url,
            "state": self.state,
            "source": self.source,
            "public_name": self.public_name,
            "public_photo_url": self.public_photo_url,
            "location": self.location.as_ref().map(Location::to_value),
            "display_name": self.display_name,
            "public_profile_url": self.public_profile_url,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
    }
}

/// A dated activity entry attached to a profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: String,
    pub profile_id: String,
    pub kind: String,
    pub title: String,
    pub timestamp: i64,
    pub detail: String,
    pub location: Option<Location>,
}

impl Activity {
    /// Timeline/overview event shape.
    pub fn event_value(&self) -> Value {
        json!({
            "id": self.id,
            "type": self.kind,
            "title": self.title,
            "timestamp": self.timestamp,
        })
    }
}

/// A merged timeline event from alerts or profile activity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineEvent {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub timestamp: i64,
}

impl TimelineEvent {
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "type": self.kind,
            "title": self.title,
            "timestamp": self.timestamp,
        })
    }
}

/// An ordered action-plan step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub text: String,
    pub links: Vec<String>,
    pub done: bool,
}

impl PlanStep {
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "text": self.text,
            "links": self.links,
            "done": self.done,
        })
    }
}

pub fn valid_location_precision(value: &str) -> bool {
    LOCATION_PRECISIONS.contains(&value)
}

pub fn valid_category(value: &str) -> bool {
    CATEGORIES.contains(&value)
}

/// Whether a stored address may become a clickable link. Anything else, such
/// as `javascript:` or `file:`, stays plain text.
pub fn is_web_url(value: &str) -> bool {
    let value = value.trim_start().to_ascii_lowercase();
    value.starts_with("https://") || value.starts_with("http://")
}

pub fn valid_source(value: &str) -> bool {
    PROFILE_SOURCES.contains(&value)
}

pub fn valid_activity_type(value: &str) -> bool {
    ACTIVITY_TYPES.contains(&value)
}

pub fn valid_timeline_type(value: &str) -> bool {
    TIMELINE_TYPES.contains(&value)
}

/// Deterministic FNV-1a based id for offline entries.
pub fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{prefix}_{hash:016x}")
}

/// Small builder used by storage rows.
pub fn location_from_columns(
    precision: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    label: Option<String>,
) -> Option<Location> {
    let precision = precision.unwrap_or_default();
    if precision.trim().is_empty() {
        return None;
    }
    let latitude = latitude?;
    let longitude = longitude?;
    Some(Location {
        latitude,
        longitude,
        precision,
        label: label.unwrap_or_default(),
    })
}
