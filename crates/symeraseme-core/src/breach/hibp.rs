//! Optional Have I Been Pwned API v3 `breachedaccount` source.
//!
//! The client exists only after an explicit secret reference has been
//! resolved to a non-empty user-supplied API key. The key is kept in
//! `Zeroizing<String>`, is redacted in `Debug`, is sent only in the
//! `hibp-api-key` header, and is never included in errors or results.

use super::http::{self, BreachTransport, SleepFn};
use super::{
    BreachSource, Exposure, dedup_classes, dedup_exposures, normalize_domain, provider_error,
};
use crate::identity::{
    ENV_PREFIX, KEYCHAIN_PREFIX, SYMVAULT_PREFIX, SecretBackend, SecretResolver, VAULT_PREFIX,
};
use serde::Deserialize;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

pub const HIBP_SOURCE: &str = "hibp";
const ENDPOINT: &str = "https://haveibeenpwned.com/api/v3/breachedaccount/";
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(1);
const MAX_KEY_BYTES: usize = 4096;

/// Have I Been Pwned client with a user-supplied API key.
pub struct Hibp {
    api_key: Zeroizing<String>,
    transport: Arc<dyn BreachTransport>,
    sleep: SleepFn,
}

impl fmt::Debug for Hibp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Hibp")
            .field("api_key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl Hibp {
    /// Resolve an explicit secret reference from the current process
    /// environment/backend. Literal values are rejected.
    pub fn from_reference(reference: &str) -> Result<Self, String> {
        let resolver = SecretResolver::from_process();
        Self::from_reference_with_resolver(reference, &resolver)
    }

    /// Hermetic variant using an injected resolver/backend.
    pub fn from_reference_with_resolver<B: SecretBackend>(
        reference: &str,
        resolver: &SecretResolver<B>,
    ) -> Result<Self, String> {
        let reference = reference.trim();
        if !is_explicit_reference(reference) {
            return Err(provider_error(
                HIBP_SOURCE,
                "api key must be an explicit secret reference",
            ));
        }
        if reference.chars().any(char::is_control) {
            return Err(provider_error(
                HIBP_SOURCE,
                "api key reference has an invalid format",
            ));
        }
        let secret =
            Zeroizing::new(resolver.resolve(reference).map_err(|_| {
                provider_error(HIBP_SOURCE, "api key reference could not be resolved")
            })?);
        let key = validate_key(&secret)?;
        Ok(Self {
            api_key: Zeroizing::new(key),
            transport: Arc::new(http::UreqTransport::default()),
            sleep: http::default_sleep(),
        })
    }

    /// `None` or a blank reference leaves HIBP disabled without creating a
    /// client or making a request.
    pub fn from_optional_reference(reference: Option<&str>) -> Result<Option<Self>, String> {
        match reference.map(str::trim) {
            None | Some("") => Ok(None),
            Some(reference) => Self::from_reference(reference).map(Some),
        }
    }

    pub fn with_transport(mut self, transport: Arc<dyn BreachTransport>) -> Self {
        self.transport = transport;
        self
    }

    pub fn with_sleep(mut self, sleep: SleepFn) -> Self {
        self.sleep = sleep;
        self
    }

    fn request_url(email: &str) -> String {
        format!(
            "{ENDPOINT}{}?truncateResponse=false",
            http::encode_component(email)
        )
    }
}

fn is_explicit_reference(reference: &str) -> bool {
    !reference.is_empty()
        && [SYMVAULT_PREFIX, VAULT_PREFIX, ENV_PREFIX, KEYCHAIN_PREFIX]
            .iter()
            .any(|prefix| reference.starts_with(prefix))
}

fn validate_key(secret: &str) -> Result<String, String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Err(provider_error(
            HIBP_SOURCE,
            "api key reference resolved to an empty secret",
        ));
    }
    if trimmed.len() > MAX_KEY_BYTES
        || trimmed
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(provider_error(HIBP_SOURCE, "api key has an invalid format"));
    }
    Ok(trimmed.to_owned())
}

impl BreachSource for Hibp {
    fn name(&self) -> &'static str {
        HIBP_SOURCE
    }

    fn lookup(&self, email: &str) -> Result<Vec<Exposure>, String> {
        if !http::valid_email(email) {
            return Err(provider_error(HIBP_SOURCE, "invalid email address"));
        }
        let url = Self::request_url(email);
        let user_agent = http::user_agent();
        let headers = [
            ("Accept", "application/json"),
            ("User-Agent", user_agent.as_str()),
            ("hibp-api-key", self.api_key.as_str()),
        ];
        let response = http::get_with_retry(
            self.transport.as_ref(),
            &url,
            &headers,
            HIBP_SOURCE,
            DEFAULT_RETRY_AFTER,
            &self.sleep,
        )?;
        match response.status {
            200 => {
                parse_breaches(&response.body).map_err(|detail| provider_error(HIBP_SOURCE, detail))
            }
            404 => Ok(Vec::new()),
            401 | 403 => Err(provider_error(HIBP_SOURCE, "request rejected")),
            status => Err(provider_error(
                HIBP_SOURCE,
                &format!("unexpected HTTP status {status}"),
            )),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct HibpBreach {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    domain: Option<String>,
    #[serde(default)]
    breach_date: Option<String>,
    #[serde(default)]
    pwn_count: Option<u64>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    data_classes: Option<Vec<String>>,
}

fn parse_breaches(body: &str) -> Result<Vec<Exposure>, &'static str> {
    let breaches: Vec<HibpBreach> = serde_json::from_str(body).map_err(|_| "invalid response")?;
    let exposures = breaches
        .iter()
        .map(exposure_from_breach)
        .collect::<Vec<_>>();
    Ok(dedup_exposures(exposures))
}

fn exposure_from_breach(breach: &HibpBreach) -> Exposure {
    let name = clean_text(breach.name.as_deref())
        .or_else(|| clean_text(breach.title.as_deref()))
        .unwrap_or_else(|| "unknown".to_owned());
    let domain = normalize_domain(breach.domain.as_deref().unwrap_or(""));
    let breach_date =
        clean_text(breach.breach_date.as_deref()).unwrap_or_else(|| "unknown".to_owned());
    let classes = dedup_classes(
        breach
            .data_classes
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .cloned(),
    );
    let description = html_to_text(breach.description.as_deref().unwrap_or(""));

    Exposure {
        breach: name,
        domain,
        breach_date,
        classes,
        // HIBP reports exposed data classes, not a password-risk class.
        password_risk: "unknown".to_owned(),
        records: breach.pwn_count.unwrap_or(0),
        description,
    }
}

fn clean_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn html_to_text(input: &str) -> String {
    let mut stripped = String::with_capacity(input.len());
    let mut in_tag = false;
    for character in input.chars() {
        match character {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                stripped.push(' ');
            }
            _ if !in_tag => stripped.push(character),
            _ => {}
        }
    }
    let decoded = stripped
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}
