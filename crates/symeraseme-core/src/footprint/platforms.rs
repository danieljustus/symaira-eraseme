//! Curated platform registry, embedded and strictly validated.
//!
//! The registry follows the broker registry's validation style: closed
//! categories, unique lowercase ids, HTTPS privacy-settings links, known
//! domains only and no unknown YAML fields. It ships inside the crate so
//! callers never need network access or another Symaira tool.

use super::model::valid_category;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

const PLATFORMS_YAML: &str = include_str!("platforms.yaml");
const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// One validated platform definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub domains: Vec<String>,
    pub privacy_settings_url: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryDocument {
    schema_version: u32,
    platforms: Vec<Platform>,
}

/// Parses and strictly validates a platform registry document.
pub fn parse_and_validate(source: &str) -> Result<Vec<Platform>, String> {
    let document: RegistryDocument = serde_yaml::from_str(source)
        .map_err(|error| format!("platform registry is malformed: {error}"))?;
    if document.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "unsupported platform registry schema_version {}",
            document.schema_version
        ));
    }
    if document.platforms.is_empty() {
        return Err("platform registry contains no platforms".to_owned());
    }
    let mut ids = HashSet::new();
    let mut domains = HashSet::new();
    for platform in &document.platforms {
        validate_platform(platform)?;
        if !ids.insert(platform.id.clone()) {
            return Err(format!("duplicate platform id {:?}", platform.id));
        }
        for domain in &platform.domains {
            if !domains.insert(domain.clone()) {
                return Err(format!("duplicate platform domain {:?}", domain));
            }
        }
    }
    Ok(document.platforms)
}

fn validate_platform(platform: &Platform) -> Result<(), String> {
    if platform.id.is_empty()
        || platform.id.len() > 64
        || platform.id.starts_with('-')
        || platform.id.ends_with('-')
        || !platform
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(format!(
            "platform id {:?} must match ^[a-z0-9-]+$",
            platform.id
        ));
    }
    if platform.display_name.trim().is_empty() || platform.display_name.len() > 120 {
        return Err(format!(
            "platform {:?} has an empty or overlong display_name",
            platform.id
        ));
    }
    if !valid_category(&platform.category) {
        return Err(format!(
            "platform {:?} has unknown category {:?}",
            platform.id, platform.category
        ));
    }
    if !platform.privacy_settings_url.starts_with("https://")
        || platform.privacy_settings_url.len() < "https://".len() + 1
        || platform
            .privacy_settings_url
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return Err(format!(
            "platform {:?} privacy_settings_url must be an https URL",
            platform.id
        ));
    }
    if platform.domains.is_empty() {
        return Err(format!(
            "platform {:?} must list at least one domain",
            platform.id
        ));
    }
    for domain in &platform.domains {
        if domain.is_empty()
            || domain.len() > 253
            || !domain.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-'
            })
            || !domain.contains('.')
            || domain.starts_with('.')
            || domain.ends_with('.')
        {
            return Err(format!(
                "platform {:?} has invalid domain {:?}",
                platform.id, domain
            ));
        }
    }
    Ok(())
}

static REGISTRY: OnceLock<Result<Vec<Platform>, String>> = OnceLock::new();

/// Loads and caches the validated embedded registry.
pub fn load() -> Result<&'static [Platform], String> {
    match REGISTRY.get_or_init(|| parse_and_validate(PLATFORMS_YAML)) {
        Ok(platforms) => Ok(platforms.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

/// Looks up a platform by its id.
pub fn find(id: &str) -> Option<&'static Platform> {
    let normalized = id.trim().to_ascii_lowercase();
    load()
        .ok()?
        .iter()
        .find(|platform| platform.id == normalized)
}

/// Resolves an alert's breach name or domain to a curated platform.
pub fn match_service(breach: &str, domain: &str) -> Option<&'static Platform> {
    let platforms = load().ok()?;
    let normalized_domain = normalize_domain(domain);
    if !normalized_domain.is_empty()
        && let Some(platform) = platforms.iter().find(|platform| {
            platform
                .domains
                .iter()
                .any(|candidate| candidate == &normalized_domain)
        })
    {
        return Some(platform);
    }
    let breach_key = normalize_key(breach);
    if breach_key.is_empty() {
        return None;
    }
    platforms.iter().find(|platform| {
        platform.id == breach_key
            || normalize_key(&platform.display_name) == breach_key
            || platform
                .domains
                .iter()
                .any(|candidate| normalize_key(candidate) == breach_key)
    })
}

fn normalize_domain(value: &str) -> String {
    let value = value.trim().trim_end_matches('.').to_ascii_lowercase();
    value.strip_prefix("www.").unwrap_or(&value).to_owned()
}

fn normalize_key(value: &str) -> String {
    let mut key = String::new();
    for character in value.trim().chars() {
        if character.is_ascii_alphanumeric() {
            key.push(character.to_ascii_lowercase());
        } else if (character.is_ascii_whitespace() || character == '_' || character == '-')
            && !key.ends_with('-')
            && !key.is_empty()
        {
            key.push('-');
        }
    }
    while key.ends_with('-') {
        key.pop();
    }
    key
}

#[cfg(test)]
mod tests {
    use super::{load, match_service, parse_and_validate};

    #[test]
    fn embedded_registry_is_valid_and_unique() {
        let platforms = load().expect("embedded platform registry validates");
        assert!(platforms.len() >= 30);
        let ids = platforms
            .iter()
            .map(|item| item.id.as_str())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(ids.len(), platforms.len());
        for platform in platforms {
            assert!(platform.privacy_settings_url.starts_with("https://"));
            assert!(!platform.display_name.is_empty());
        }
    }

    #[test]
    fn invalid_platform_documents_are_rejected() {
        for source in [
            "schema_version: 2\nplatforms: []\n",
            "schema_version: 1\nunknown: true\nplatforms: []\n",
            "schema_version: 1\nplatforms:\n  - id: Bad_ID\n    display_name: Bad\n    category: social_media\n    domains: [bad.com]\n    privacy_settings_url: https://bad.example/privacy\n",
            "schema_version: 1\nplatforms:\n  - id: dup\n    display_name: One\n    category: other\n    domains: [same.com]\n    privacy_settings_url: https://one.example/privacy\n  - id: dup\n    display_name: Two\n    category: other\n    domains: [other.com]\n    privacy_settings_url: https://two.example/privacy\n",
            "schema_version: 1\nplatforms:\n  - id: nope\n    display_name: Nope\n    category: unknown\n    domains: [nope.example]\n    privacy_settings_url: https://nope.example/privacy\n",
            "schema_version: 1\nplatforms:\n  - id: nope\n    display_name: Nope\n    category: other\n    domains: [nope.example]\n    privacy_settings_url: http://nope.example/privacy\n",
            "schema_version: 1\nplatforms:\n  - id: nope\n    display_name: Nope\n    category: other\n    domains: [nope.example]\n    privacy_settings_url: https://nope.example/privacy\n    extra: rejected\n",
        ] {
            assert!(
                parse_and_validate(source).is_err(),
                "accepted invalid: {source}"
            );
        }
    }

    #[test]
    fn alert_services_match_domains_and_breach_names() {
        assert_eq!(
            match_service("LinkedIn", "").map(|p| p.id.as_str()),
            Some("linkedin")
        );
        assert_eq!(
            match_service("", "www.instagram.com").map(|p| p.id.as_str()),
            Some("instagram")
        );
        assert_eq!(
            match_service("X", "twitter.com").map(|p| p.id.as_str()),
            Some("x")
        );
        assert!(match_service("unknown-service", "unknown.example").is_none());
    }
}
