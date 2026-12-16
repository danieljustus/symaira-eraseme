//! Bounded, no-redirect HTTP transport seam for breach providers.

use super::provider_error;
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BODY_BYTES: usize = 2 << 20;
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

/// Opaque transport failure. It intentionally carries no provider error text,
/// URL or address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransportError;

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("breach transport failed")
    }
}

impl std::error::Error for TransportError {}

/// A transport response reduced to status, headers and a bounded UTF-8 body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    headers: BTreeMap<String, String>,
    pub body: String,
}

impl HttpResponse {
    pub fn new(status: u16, headers: &[(&str, &str)], body: &str) -> Self {
        let headers = headers
            .iter()
            .map(|(name, value)| (name.to_ascii_lowercase(), (*value).to_owned()))
            .collect();
        Self {
            status,
            headers,
            body: body.to_owned(),
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// Minimal HTTP GET seam. Tests inject recorded fixtures; production uses
/// [`UreqTransport`]. Implementations must not log headers or URLs.
pub trait BreachTransport: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, TransportError>;
}

pub type SleepFn = Arc<dyn Fn(Duration) + Send + Sync>;

pub(crate) fn default_sleep() -> SleepFn {
    Arc::new(std::thread::sleep)
}

/// Production transport: HTTPS only, no redirects, bounded time and body.
#[derive(Debug)]
pub(crate) struct UreqTransport {
    agent: ureq::Agent,
}

impl Default for UreqTransport {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .https_only(true)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .timeout_connect(Some(REQUEST_TIMEOUT))
            .timeout_recv_response(Some(REQUEST_TIMEOUT))
            .timeout_recv_body(Some(REQUEST_TIMEOUT))
            .max_redirects(0)
            .max_redirects_will_error(true)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl BreachTransport for UreqTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, TransportError> {
        let mut request = self.agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request.call().map_err(|_| TransportError)?;
        let status = response.status().as_u16();
        let mut response_headers: Vec<(String, String)> = Vec::new();
        for name in response.headers().keys() {
            if let Some(value) = response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
            {
                response_headers.push((name.as_str().to_owned(), value.to_owned()));
            }
        }
        let mut reader = response.body_mut().as_reader();
        let body = read_bounded(&mut reader)?;
        Ok(HttpResponse::new(
            status,
            &response_headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect::<Vec<_>>(),
            &body,
        ))
    }
}

fn read_bounded(reader: &mut dyn Read) -> Result<String, TransportError> {
    let mut bytes = Vec::with_capacity(64 << 10);
    let mut buffer = [0_u8; 32 << 10];
    loop {
        let count = reader.read(&mut buffer).map_err(|_| TransportError)?;
        if count == 0 {
            break;
        }
        if bytes.len() + count > MAX_BODY_BYTES {
            return Err(TransportError);
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    String::from_utf8(bytes).map_err(|_| TransportError)
}

pub(crate) fn user_agent() -> String {
    format!("symaira-eraseme/{}", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn valid_email(email: &str) -> bool {
    !email.is_empty()
        && email.len() <= 254
        && email.contains('@')
        && !email
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

pub(crate) fn encode_component(value: &str) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// One lookup makes at most two requests total (initial plus one retry).
/// A persistent 429 becomes a per-lookup error; other statuses are returned
/// to the provider adapter for mapping.
pub(crate) fn get_with_retry(
    transport: &dyn BreachTransport,
    url: &str,
    headers: &[(&str, &str)],
    provider: &str,
    default_backoff: Duration,
    sleep: &SleepFn,
) -> Result<HttpResponse, String> {
    let first = transport
        .get(url, headers)
        .map_err(|_| provider_error(provider, "transport failed"))?;
    if first.status != 429 {
        return Ok(first);
    }

    let Some(delay) = retry_delay(&first, default_backoff) else {
        return Err(provider_error(provider, "rate limited"));
    };
    sleep.as_ref()(delay);

    let second = transport
        .get(url, headers)
        .map_err(|_| provider_error(provider, "transport failed"))?;
    if second.status == 429 {
        return Err(provider_error(provider, "rate limited"));
    }
    Ok(second)
}

fn retry_delay(response: &HttpResponse, default_backoff: Duration) -> Option<Duration> {
    let Some(raw) = response.header("retry-after") else {
        return Some(default_backoff);
    };
    let Ok(seconds) = raw.trim().parse::<u64>() else {
        return Some(default_backoff);
    };
    let delay = Duration::from_secs(seconds);
    if delay > MAX_RETRY_AFTER {
        None
    } else {
        Some(delay)
    }
}
