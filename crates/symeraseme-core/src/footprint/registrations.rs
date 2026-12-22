//! Opt-in check whether the user's own addresses are registered at a few
//! curated services.
//!
//! Like the username scan, this module requests nothing by itself: callers
//! inject a transport, and the CLI supplies the live one only after explicit
//! confirmation and only for enabled monitored addresses. An answer that is
//! not a reviewed one (captcha, block, changed format) is `unknown`, never a
//! guess.

use super::model::{Profile, stable_id, valid_category};
use super::{sites, storage};
use crate::breach::{HttpResponse, TransportError, valid_email};
use crate::storage::Store;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

const REGISTRATIONS_YAML: &str = include_str!("registrations.yaml");
const SUPPORTED_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
}

/// One reviewed answer: an HTTP status plus exact values for every listed JSON
/// pointer. A missing or different value never matches.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    status: u16,
    fields: BTreeMap<String, Value>,
}

impl Rule {
    fn matches(&self, status: u16, body: &Value) -> bool {
        self.status == status
            && self
                .fields
                .iter()
                .all(|(pointer, expected)| body.pointer(pointer) == Some(expected))
    }
}

/// One curated service definition.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegistrationService {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub category: String,
    pub account_url: String,
    pub method: Method,
    /// GET templates contain `{email}`; POST sends `{"email": ...}` as JSON.
    pub check_url: String,
    registered: Vec<Rule>,
    not_registered: Vec<Rule>,
    pub timeout_ms: u64,
    pub min_interval_ms: u64,
    /// Must be `none`: the endpoint contacts nobody and changes nothing.
    pub side_effects: String,
    pub reviewed: String,
    pub review_note: String,
}

impl RegistrationService {
    fn classify(&self, response: &HttpResponse) -> &'static str {
        let Ok(body) = serde_json::from_str::<Value>(&response.body) else {
            return "unknown";
        };
        let any = |rules: &[Rule]| {
            rules
                .iter()
                .any(|rule| rule.matches(response.status, &body))
        };
        match (any(&self.registered), any(&self.not_registered)) {
            (true, false) => "registered",
            (false, true) => "not_registered",
            _ => "unknown",
        }
    }

    fn request(&self, address: &str) -> RegistrationRequest {
        RegistrationRequest {
            method: self.method,
            url: self.check_url.replace("{email}", &percent_encode(address)),
            body: (self.method == Method::Post).then(|| json!({"email": address}).to_string()),
            timeout_ms: self.timeout_ms,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistrationDocument {
    schema_version: u32,
    services: Vec<RegistrationService>,
}

/// Parses and strictly validates a registration definition document.
pub fn parse_and_validate(source: &str) -> Result<Vec<RegistrationService>, String> {
    let document: RegistrationDocument = serde_yaml::from_str(source)
        .map_err(|error| format!("registration definitions are malformed: {error}"))?;
    if document.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "unsupported registration definitions schema_version {}",
            document.schema_version
        ));
    }
    if document.services.is_empty() {
        return Err("registration definitions contain no services".to_owned());
    }
    let mut ids = HashSet::new();
    let mut platforms = HashSet::new();
    for service in &document.services {
        validate_service(service)
            .map_err(|reason| format!("registration service {:?} {reason}", service.id))?;
        if !ids.insert(&service.id) || !platforms.insert(&service.platform) {
            return Err(format!("duplicate registration service {:?}", service.id));
        }
    }
    Ok(document.services)
}

fn validate_service(service: &RegistrationService) -> Result<(), &'static str> {
    let slug = |value: &str| {
        !value.is_empty()
            && value.len() <= 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    let https = |url: &str| {
        url.starts_with("https://")
            && url.len() <= 512
            && !url
                .bytes()
                .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    };
    if !slug(&service.id) || !slug(&service.platform) || service.name.trim().is_empty() {
        return Err("has an invalid id, platform or name");
    }
    if !valid_category(&service.category) {
        return Err("has an unknown category");
    }
    if !https(&service.account_url) || !https(&service.check_url) {
        return Err("must use https URLs");
    }
    if service.check_url.contains("{email}") != (service.method == Method::Get) {
        return Err("must carry {email} in a GET URL and nowhere else");
    }
    let rules = || service.registered.iter().chain(&service.not_registered);
    if service.registered.is_empty()
        || service.not_registered.is_empty()
        || rules().any(|rule| {
            !(100..=599).contains(&rule.status)
                || rule.fields.is_empty()
                || rule
                    .fields
                    .iter()
                    .any(|(pointer, expected)| !pointer.starts_with('/') || expected.is_null())
        })
    {
        return Err("needs exact registered and not_registered answers");
    }
    if !(1..=30_000).contains(&service.timeout_ms)
        || !(500..=60_000).contains(&service.min_interval_ms)
    {
        return Err("has an invalid timeout or request interval");
    }
    if service.side_effects != "none"
        || service.reviewed.len() != 10
        || service.review_note.trim().is_empty()
    {
        return Err("needs a side-effect review with result none");
    }
    Ok(())
}

/// The validated embedded definitions.
pub fn services() -> Result<&'static [RegistrationService], String> {
    static DEFINITIONS: OnceLock<Result<Vec<RegistrationService>, String>> = OnceLock::new();
    DEFINITIONS
        .get_or_init(|| parse_and_validate(REGISTRATIONS_YAML))
        .as_deref()
        .map_err(Clone::clone)
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len() + 8);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// One prepared lookup. It contains the address and must not be logged.
pub struct RegistrationRequest {
    pub method: Method,
    pub url: String,
    pub body: Option<String>,
    pub timeout_ms: u64,
}

/// Transport seam. Tests replay recorded answers; the CLI passes
/// [`LiveRegistrationTransport`].
pub trait RegistrationTransport: Send + Sync {
    fn send(&self, request: &RegistrationRequest) -> Result<HttpResponse, TransportError>;

    /// Waits between two requests to the same service.
    fn pause(&self, interval: Duration) {
        std::thread::sleep(interval);
    }
}

/// Production HTTPS-only transport without redirects, cookies or retries.
#[derive(Debug, Default)]
pub struct LiveRegistrationTransport;

impl RegistrationTransport for LiveRegistrationTransport {
    fn send(&self, request: &RegistrationRequest) -> Result<HttpResponse, TransportError> {
        let agent = sites::live_agent(request.timeout_ms);
        let user_agent = crate::breach::user_agent();
        let response = match &request.body {
            None => agent
                .get(&request.url)
                .header("user-agent", &user_agent)
                .header("accept-language", "en-US,en;q=0.9")
                .call(),
            Some(body) => agent
                .post(&request.url)
                .header("user-agent", &user_agent)
                .header("content-type", "application/json")
                .send(body.as_str()),
        };
        sites::bounded_response(response.map_err(|_| TransportError)?)
    }
}

/// Answer of one service for one address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegistrationResult {
    pub service: String,
    pub name: String,
    pub platform: String,
    pub category: String,
    pub address: String,
    /// `registered`, `not_registered` or `unknown`.
    pub status: String,
    pub account_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

/// Checks each address at every curated service. Services run in parallel;
/// requests to one service stay sequential with its minimum interval, and a
/// service that answers 429 is not asked again in this run.
pub fn check_with_transport(
    addresses: &[String],
    transport: &dyn RegistrationTransport,
) -> Result<Vec<RegistrationResult>, String> {
    let mut clean: Vec<String> = Vec::new();
    for address in addresses.iter().map(|address| address.trim()) {
        if !valid_email(address) {
            return Err("registration checks need valid email addresses".to_owned());
        }
        if !clean
            .iter()
            .any(|known| known.eq_ignore_ascii_case(address))
        {
            clean.push(address.to_owned());
        }
    }
    if clean.is_empty() {
        return Err("at least one enabled email address is required".to_owned());
    }
    let services = services()?;
    let clean = &clean;
    let mut results = Vec::with_capacity(services.len() * clean.len());
    // ponytail: one thread per service; the curated list stays small. Cap the
    // concurrency like `sites` if it ever grows beyond a handful.
    std::thread::scope(|scope| {
        let handles: Vec<_> = services
            .iter()
            .map(|service| scope.spawn(move || check_service(service, clean, transport)))
            .collect();
        for handle in handles {
            results.extend(handle.join().expect("registration check thread"));
        }
    });
    Ok(results)
}

fn check_service(
    service: &RegistrationService,
    addresses: &[String],
    transport: &dyn RegistrationTransport,
) -> Vec<RegistrationResult> {
    let mut limited = false;
    addresses
        .iter()
        .enumerate()
        .map(|(index, address)| {
            let response = if limited {
                None
            } else {
                if index > 0 {
                    transport.pause(Duration::from_millis(service.min_interval_ms));
                }
                transport.send(&service.request(address)).ok()
            };
            limited |= response
                .as_ref()
                .is_some_and(|response| response.status == 429);
            RegistrationResult {
                service: service.id.clone(),
                name: service.name.clone(),
                platform: service.platform.clone(),
                category: service.category.clone(),
                address: address.clone(),
                status: response
                    .as_ref()
                    .map_or("unknown", |response| service.classify(response))
                    .to_owned(),
                account_url: service.account_url.clone(),
                http_status: response.map(|response| response.status),
            }
        })
        .collect()
}

/// Records registered accounts as unconfirmed (`likely_account`) profiles.
/// A profile of the same platform without a username (seeded from a breach) or
/// with the same address already covers the account, dismissed ones included.
pub fn record_registrations(
    store: &Store,
    results: &[RegistrationResult],
    now: i64,
) -> Result<Vec<Profile>, String> {
    storage::ensure_schema(store)?;
    let mut recorded = Vec::new();
    for result in results
        .iter()
        .filter(|result| result.status == "registered")
    {
        let covered: bool = store
            .connection()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM footprint_profiles
                 WHERE LOWER(platform) = LOWER(?1)
                   AND (TRIM(username) = '' OR LOWER(TRIM(username)) = LOWER(?2)))",
                params![result.platform, result.address],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if covered {
            continue;
        }
        let profile = Profile {
            id: stable_id(
                "fp",
                &[
                    &result.platform,
                    &result.address.to_lowercase(),
                    "registration_check",
                ],
            ),
            platform: result.platform.clone(),
            category: result.category.clone(),
            username: result.address.clone(),
            url: result.account_url.clone(),
            state: "likely_account".to_owned(),
            source: "registration_check".to_owned(),
            service_key: result.service.clone(),
            public_name: String::new(),
            public_photo_url: String::new(),
            location: None,
            display_name: String::new(),
            public_profile_url: String::new(),
            created_at: now,
            updated_at: now,
        };
        storage::insert_profile(store, &profile, &[])?;
        recorded.push(profile);
    }
    Ok(recorded)
}
