//! Curated public-username site definitions and a bounded, opt-in scan.
//!
//! The embedded definitions are a reduced, categorised subset adapted from
//! the MIT-licensed Sherlock data. Attribution and the original licence text
//! live in `SHERLOCK-LICENSE.txt` and `docs/footprint.md`. The core scanner
//! never requests anything by itself: callers inject a transport, and the CLI
//! supplies the live transport only after explicit confirmation.

use super::model::valid_category;
use crate::breach::{HttpResponse, TransportError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const SITES_YAML: &str = include_str!("sites.yaml");
const SUPPORTED_SCHEMA_VERSION: u32 = 1;
/// At most four site probes run at the same time per scan.
pub const MAX_CONCURRENCY: usize = 4;
const MAX_BODY_BYTES: usize = 2 << 20;

/// Attribution of the imported site data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteAttribution {
    pub project: String,
    pub url: String,
    pub commit: String,
    pub license: String,
    pub license_file: String,
    pub note: String,
}

/// One curated public-profile site definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteDefinition {
    pub id: String,
    pub platform: String,
    pub category: String,
    pub profile_url: String,
    pub check_url: String,
    pub statuses: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_marker: Option<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SitesDocument {
    schema_version: u32,
    attribution: SiteAttribution,
    sites: Vec<SiteDefinition>,
}

impl SiteDefinition {
    /// Whether a recorded probe response counts as a public-profile hit.
    pub fn is_hit(&self, response: &HttpResponse) -> bool {
        self.statuses.contains(&response.status)
            && self
                .missing_marker
                .as_deref()
                .is_none_or(|marker| !response.body.contains(marker))
    }

    /// What a probe answer says about the account. Only "not found" or the
    /// site's own marker mean that it does not exist; a redirect, a block or a
    /// server error says nothing.
    pub fn verdict(&self, response: &HttpResponse) -> &'static str {
        let marker = self.missing_marker.as_deref();
        if matches!(response.status, 404 | 410)
            || marker.is_some_and(|marker| response.body.contains(marker))
        {
            "miss"
        } else if self.is_hit(response) {
            "hit"
        } else {
            "unknown"
        }
    }

    fn profile_url(&self, username: &str) -> String {
        self.profile_url.replace("{username}", username)
    }

    fn check_url(&self, username: &str) -> String {
        self.check_url.replace("{username}", username)
    }
}

/// Parses and strictly validates the embedded site definition document.
pub fn parse_and_validate(source: &str) -> Result<(SiteAttribution, Vec<SiteDefinition>), String> {
    let document: SitesDocument = serde_yaml::from_str(source)
        .map_err(|error| format!("site definitions are malformed: {error}"))?;
    if document.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "unsupported site definitions schema_version {}",
            document.schema_version
        ));
    }
    validate_attribution(&document.attribution)?;
    if document.sites.is_empty() {
        return Err("site definitions contain no sites".to_owned());
    }
    let mut ids = HashSet::new();
    let mut platforms = HashSet::new();
    for site in &document.sites {
        validate_site(site)?;
        if !ids.insert(site.id.clone()) {
            return Err(format!("duplicate site id {:?}", site.id));
        }
        if !platforms.insert(site.platform.clone()) {
            return Err(format!("duplicate site platform {:?}", site.platform));
        }
    }
    Ok((document.attribution, document.sites))
}

fn validate_attribution(attribution: &SiteAttribution) -> Result<(), String> {
    if attribution.project.trim().is_empty()
        || attribution.url.trim().is_empty()
        || attribution.commit.trim().is_empty()
        || attribution.license != "MIT"
        || attribution.license_file.trim().is_empty()
        || attribution.note.trim().is_empty()
    {
        return Err("site definitions carry incomplete attribution".to_owned());
    }
    if !attribution.url.starts_with("https://") {
        return Err("site attribution URL must be https".to_owned());
    }
    Ok(())
}

fn validate_site(site: &SiteDefinition) -> Result<(), String> {
    if site.id.is_empty()
        || site.id.len() > 64
        || !site
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(format!("site id {:?} must match ^[a-z0-9-]+$", site.id));
    }
    if site.platform.is_empty() || site.platform.len() > 64 {
        return Err(format!("site {:?} has an invalid platform", site.id));
    }
    if !valid_category(&site.category) {
        return Err(format!(
            "site {:?} has unknown category {:?}",
            site.id, site.category
        ));
    }
    validate_template(site, "profile_url", &site.profile_url)?;
    validate_template(site, "check_url", &site.check_url)?;
    if site.statuses.is_empty()
        || site
            .statuses
            .iter()
            .any(|status| !(100..=599).contains(status))
    {
        return Err(format!(
            "site {:?} statuses must contain HTTP status codes",
            site.id
        ));
    }
    if let Some(marker) = &site.missing_marker
        && (marker.is_empty() || marker.len() > 256)
    {
        return Err(format!(
            "site {:?} missing_marker must be 1 to 256 bytes",
            site.id
        ));
    }
    if site.timeout_ms == 0 || site.timeout_ms > 30_000 {
        return Err(format!(
            "site {:?} timeout_ms must be between 1 and 30000",
            site.id
        ));
    }
    Ok(())
}

fn validate_template(site: &SiteDefinition, field: &str, template: &str) -> Result<(), String> {
    if !template.starts_with("https://")
        || template.len() > 512
        || !template.contains("{username}")
        || template
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return Err(format!(
            "site {:?} {field} must be an https template containing {{username}}",
            site.id
        ));
    }
    Ok(())
}

static DEFINITIONS: OnceLock<Result<(SiteAttribution, Vec<SiteDefinition>), String>> =
    OnceLock::new();

/// Loads and caches the validated embedded site definitions.
pub fn load() -> Result<(SiteAttribution, Vec<SiteDefinition>), String> {
    match DEFINITIONS.get_or_init(|| parse_and_validate(SITES_YAML)) {
        Ok((attribution, sites)) => Ok((attribution.clone(), sites.clone())),
        Err(error) => Err(error.clone()),
    }
}

/// Transport seam for the explicit live scan. Tests pass a recorded-response
/// fake; the CLI passes [`LiveScanTransport`].
pub trait ScanTransport: Send + Sync {
    fn get(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout_ms: u64,
    ) -> Result<HttpResponse, TransportError>;
}

/// Production HTTPS-only transport with per-site timeout and bounded body.
#[derive(Debug, Default)]
pub struct LiveScanTransport;

impl ScanTransport for LiveScanTransport {
    fn get(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout_ms: u64,
    ) -> Result<HttpResponse, TransportError> {
        let mut request = live_agent(timeout_ms).get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        bounded_response(request.call().map_err(|_| TransportError)?)
    }
}

/// HTTPS-only agent without redirects; one timeout covers every phase.
pub(super) fn live_agent(timeout_ms: u64) -> ureq::Agent {
    let timeout = Duration::from_millis(timeout_ms);
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .https_only(true)
            .timeout_global(Some(timeout))
            .timeout_connect(Some(timeout))
            .timeout_recv_response(Some(timeout))
            .timeout_recv_body(Some(timeout))
            .max_redirects(0)
            .max_redirects_will_error(true)
            .build(),
    )
}

/// Reduces a live response to its status and a bounded body.
pub(super) fn bounded_response(
    mut response: ureq::http::Response<ureq::Body>,
) -> Result<HttpResponse, TransportError> {
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| TransportError)?;
    Ok(HttpResponse::new(
        status,
        &[],
        &String::from_utf8_lossy(&bytes),
    ))
}

/// One hit found by an explicit scan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScanHit {
    pub site: String,
    pub platform: String,
    pub category: String,
    pub username: String,
    pub url: String,
}

/// One site/username probe result, including misses and unknown failures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScanResult {
    pub site: String,
    pub platform: String,
    pub category: String,
    pub username: String,
    pub url: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

/// Result of scanning the given usernames against every curated site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScanOutcome {
    pub usernames: Vec<String>,
    pub results: Vec<ScanResult>,
    pub hits: Vec<ScanHit>,
}

/// Validates a public username before it is embedded into any URL.
pub fn validate_username(raw: &str) -> Result<String, String> {
    let username = raw.trim();
    if username.is_empty()
        || username.len() > 64
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(
            "username must be 1 to 64 characters of letters, digits, '.', '_' or '-'".into(),
        );
    }
    Ok(username.to_owned())
}

/// Runs an explicit, bounded-concurrency scan. No request is sent unless the
/// caller invokes this function with a real transport.
pub fn scan_with_transport(
    usernames: &[String],
    transport: &dyn ScanTransport,
) -> Result<ScanOutcome, String> {
    let (_, sites) = load()?;
    let mut clean = Vec::new();
    for raw in usernames {
        let username = validate_username(raw)?;
        if !clean.contains(&username) {
            clean.push(username);
        }
    }
    if clean.is_empty() {
        return Err("at least one username is required".to_owned());
    }
    let tasks: Vec<(usize, usize)> = clean
        .iter()
        .enumerate()
        .flat_map(|(user_index, _)| {
            (0..sites.len()).map(move |site_index| (user_index, site_index))
        })
        .collect();
    let next = AtomicUsize::new(0);
    let collected = Mutex::new(Vec::with_capacity(tasks.len()));
    let workers = MAX_CONCURRENCY.min(tasks.len());
    let headers = [("accept-language", "en-US,en;q=0.9")];
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let next = &next;
            let collected = &collected;
            let tasks = &tasks;
            let clean = &clean;
            let sites = &sites;
            let headers = &headers;
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(user_index, site_index)) = tasks.get(index) else {
                        return;
                    };
                    let username = &clean[user_index];
                    let site = &sites[site_index];
                    let response =
                        transport.get(&site.check_url(username), headers, site.timeout_ms);
                    let result = match response {
                        Ok(response) => ScanResult {
                            site: site.id.clone(),
                            platform: site.platform.clone(),
                            category: site.category.clone(),
                            username: username.clone(),
                            url: site.profile_url(username),
                            status: site.verdict(&response).to_owned(),
                            http_status: Some(response.status),
                        },
                        Err(_) => ScanResult {
                            site: site.id.clone(),
                            platform: site.platform.clone(),
                            category: site.category.clone(),
                            username: username.clone(),
                            url: site.profile_url(username),
                            status: "unknown".to_owned(),
                            http_status: None,
                        },
                    };
                    collected.lock().expect("scan results lock").push(result);
                }
            });
        }
    });
    let mut results = collected.into_inner().expect("scan results lock");
    results.sort_by(|left, right| {
        left.username
            .cmp(&right.username)
            .then_with(|| left.site.cmp(&right.site))
    });
    let hits = results
        .iter()
        .filter(|result| result.status == "hit")
        .map(|result| ScanHit {
            site: result.site.clone(),
            platform: result.platform.clone(),
            category: result.category.clone(),
            username: result.username.clone(),
            url: result.url.clone(),
        })
        .collect();
    Ok(ScanOutcome {
        usernames: clean,
        results,
        hits,
    })
}

/// Names of the curated sites for dry-run output and diagnostics.
pub fn site_names() -> Result<Vec<String>, String> {
    let (_, sites) = load()?;
    Ok(sites.into_iter().map(|site| site.id).collect())
}

/// Records scan hits as unconfirmed (`likely_account`) profiles with source
/// `public_check`. Unknown or previously existing profiles are left alone.
pub fn record_hits(
    store: &crate::storage::Store,
    hits: &[ScanHit],
    now: i64,
) -> Result<Vec<crate::footprint::Profile>, String> {
    super::storage::ensure_schema(store)?;
    let mut recorded = Vec::new();
    let mut seen = BTreeSet::new();
    for hit in hits {
        let key = format!("{}\0{}", hit.platform, hit.username);
        if !seen.insert(key) {
            continue;
        }
        let id = super::model::stable_id("fp", &[&hit.platform, &hit.username, "public_check"]);
        if super::storage::get_profile(store, &id)?.is_some() {
            continue;
        }
        let profile = crate::footprint::Profile {
            id,
            platform: hit.platform.clone(),
            category: hit.category.clone(),
            username: hit.username.clone(),
            url: hit.url.clone(),
            state: "likely_account".to_owned(),
            source: "public_check".to_owned(),
            service_key: hit.site.clone(),
            public_name: String::new(),
            public_photo_url: String::new(),
            location: None,
            display_name: String::new(),
            public_profile_url: hit.url.clone(),
            created_at: now,
            updated_at: now,
        };
        super::storage::insert_profile(store, &profile, &[])?;
        recorded.push(profile);
    }
    Ok(recorded)
}
