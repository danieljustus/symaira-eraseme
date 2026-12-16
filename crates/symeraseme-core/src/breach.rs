//! Consent-only defensive breach notice provider adapters.
//!
//! This module is deliberately a pair of narrow, replaceable provider
//! adapters behind [`BreachSource`]. It never discovers accounts, never checks
//! credentials or passwords, and never performs a lookup on its own: the
//! caller must have obtained explicit consent for the exact address and must
//! enforce enabled assets, quotas and persistence before calling [`BreachSource::lookup`].
//!
//! Only public breach metadata is returned ([`Exposure`]). Provider failures
//! are reduced to fixed, provider-prefixed categories; raw provider errors,
//! response bodies, request URLs (which contain the address) and API keys are
//! never included. See `docs/breach-sources.md` for endpoints, fixture
//! provenance, quota assumptions and the merge rule.

mod hibp;
mod http;
mod merge;
mod xposedornot;

#[cfg(test)]
mod tests;

pub use hibp::{HIBP_SOURCE, Hibp};
pub use http::{BreachTransport, HttpResponse, SleepFn, TransportError};
pub use merge::{MergedExposure, merge_exposures};
pub use xposedornot::{XPOSEDORNOT_SOURCE, XposedOrNot};

use serde::{Deserialize, Serialize};

/// Public breach metadata for one address and one breach.
///
/// `password_risk` is the provider's classification when one exists; HIBP
/// does not report one, so its adapter uses `"unknown"` and consumers inspect
/// `classes` for password exposure. Missing service domains, dates and
/// password risks are normalized to `"unknown"`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Exposure {
    pub breach: String,
    pub domain: String,
    pub breach_date: String,
    pub classes: Vec<String>,
    pub password_risk: String,
    pub records: u64,
    pub description: String,
}

/// Replaceable breach source seam.
///
/// Implementations must be pure lookups: no consent checks, quota accounting
/// or persistence belong here, and failures must not echo raw provider
/// responses, request URLs or secrets.
pub trait BreachSource {
    fn name(&self) -> &'static str;
    fn lookup(&self, email: &str) -> Result<Vec<Exposure>, String>;
}

pub(crate) fn provider_error(provider: &str, detail: &str) -> String {
    format!("breach: {provider}: {detail}")
}

pub(crate) fn normalize_domain(domain: &str) -> String {
    let normalized = domain.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        "unknown".to_owned()
    } else {
        normalized
    }
}

pub(crate) fn dedup_classes<I>(classes: I) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut seen: Vec<String> = Vec::new();
    let mut result: Vec<String> = Vec::new();
    for class in classes {
        let trimmed = class.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.iter().any(|existing| existing == &key) {
            continue;
        }
        seen.push(key);
        result.push(trimmed.to_owned());
    }
    result
}

pub(crate) fn exposure_key(exposure: &Exposure) -> (String, String) {
    (
        exposure.breach.trim().to_ascii_lowercase(),
        normalize_domain(&exposure.domain),
    )
}

pub(crate) fn dedup_exposures(exposures: Vec<Exposure>) -> Vec<Exposure> {
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut result: Vec<Exposure> = Vec::new();
    for exposure in exposures {
        let key = exposure_key(&exposure);
        if seen.iter().any(|existing| existing == &key) {
            continue;
        }
        seen.push(key);
        result.push(exposure);
    }
    result
}
