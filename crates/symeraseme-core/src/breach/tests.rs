use super::*;
use crate::identity::{SecretBackend, SecretBackendError, SecretResolver};
use serde_json::json;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const XPOSED_FOUND: &str = include_str!("fixtures/xposed_found.json");
const XPOSED_NOT_FOUND: &str = include_str!("fixtures/xposed_not_found.json");
const XPOSED_CHECK_EMAIL: &str = include_str!("fixtures/xposed_check_email.json");
const HIBP_FOUND: &str = include_str!("fixtures/hibp_found.json");

#[derive(Clone, Debug)]
struct RequestRecord {
    url: String,
    headers: Vec<(String, String)>,
}

struct FakeTransport {
    responses: Mutex<VecDeque<Result<HttpResponse, TransportError>>>,
    requests: Mutex<Vec<RequestRecord>>,
}

impl FakeTransport {
    fn new(responses: Vec<HttpResponse>) -> Arc<Self> {
        Self::from_results(responses.into_iter().map(Ok).collect())
    }

    fn from_results(results: Vec<Result<HttpResponse, TransportError>>) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(results.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn requests(&self) -> Vec<RequestRecord> {
        self.requests.lock().expect("requests lock").clone()
    }

    fn request_count(&self) -> usize {
        self.requests.lock().expect("requests lock").len()
    }
}

impl BreachTransport for FakeTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, TransportError> {
        self.requests
            .lock()
            .expect("requests lock")
            .push(RequestRecord {
                url: url.to_owned(),
                headers: headers
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                    .collect(),
            });
        self.responses
            .lock()
            .expect("responses lock")
            .pop_front()
            .unwrap_or(Err(TransportError))
    }
}

fn response(status: u16, headers: &[(&str, &str)], body: &str) -> HttpResponse {
    HttpResponse::new(status, headers, body)
}

fn recording_sleep() -> (SleepFn, Arc<Mutex<Vec<Duration>>>) {
    let delays = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&delays);
    let sleep: SleepFn = Arc::new(move |duration| {
        captured.lock().expect("sleep lock").push(duration);
    });
    (sleep, delays)
}

fn header<'a>(record: &'a RequestRecord, name: &str) -> Option<&'a str> {
    record
        .headers
        .iter()
        .find(|(header_name, _)| header_name.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn xposed_with(transport: &Arc<FakeTransport>) -> XposedOrNot {
    XposedOrNot::with_transport(Arc::clone(transport) as Arc<dyn BreachTransport>)
}

fn xposed_with_sleep(transport: &Arc<FakeTransport>, sleep: SleepFn) -> XposedOrNot {
    XposedOrNot::with_transport_and_sleep(Arc::clone(transport) as Arc<dyn BreachTransport>, sleep)
}

struct FakeBackend {
    secret: Option<String>,
}

impl SecretBackend for FakeBackend {
    fn resolve_keychain(
        &self,
        _service: &str,
        _account: &str,
    ) -> Result<String, SecretBackendError> {
        self.secret
            .clone()
            .ok_or(SecretBackendError::KeychainUnavailable)
    }

    fn resolve_symvault(&self, _path: &str) -> Result<String, SecretBackendError> {
        self.secret
            .clone()
            .ok_or(SecretBackendError::SymvaultUnavailable)
    }

    fn get_keyring(
        &self,
        _service: &str,
        _username: &str,
    ) -> Result<Option<String>, SecretBackendError> {
        Ok(None)
    }
}

fn hibp_with_secret(
    reference: &str,
    secret: &str,
    transport: &Arc<FakeTransport>,
    sleep: Option<SleepFn>,
) -> Result<Hibp, String> {
    let resolver = SecretResolver::new(FakeBackend {
        secret: Some(secret.to_owned()),
    });
    let hibp = Hibp::from_reference_with_resolver(reference, &resolver)?
        .with_transport(Arc::clone(transport) as Arc<dyn BreachTransport>);
    Ok(match sleep {
        Some(sleep) => hibp.with_sleep(sleep),
        None => hibp,
    })
}

#[test]
fn exposure_serializes_with_fixed_snake_case_fields() {
    let exposure = Exposure {
        breach: "Adobe".to_owned(),
        domain: "adobe.com".to_owned(),
        breach_date: "2013-10-04".to_owned(),
        classes: vec!["Email addresses".to_owned(), "Passwords".to_owned()],
        password_risk: "plaintext".to_owned(),
        records: 152_445_165,
        description: "Example".to_owned(),
    };
    let value = serde_json::to_value(&exposure).expect("serialize exposure");
    let mut keys: Vec<String> = value.as_object().expect("object").keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "breach",
            "breach_date",
            "classes",
            "description",
            "domain",
            "password_risk",
            "records"
        ]
    );
    let roundtrip: Exposure = serde_json::from_value(value).expect("deserialize exposure");
    assert_eq!(roundtrip, exposure);
}

#[test]
fn xposed_parses_recorded_fixture_into_all_exposure_fields() {
    let transport = FakeTransport::new(vec![response(200, &[], XPOSED_FOUND)]);
    let source = xposed_with(&transport);
    let exposures = source
        .lookup("user+tag@example.com")
        .expect("fixture parses");

    assert_eq!(source.name(), XPOSEDORNOT_SOURCE);
    assert_eq!(source.name(), "xposedornot");
    assert_eq!(exposures.len(), 3);

    let adobe = &exposures[0];
    assert_eq!(adobe.breach, "Adobe");
    assert_eq!(adobe.domain, "adobe.com");
    assert_eq!(adobe.breach_date, "2013-10-04");
    assert_eq!(adobe.classes, ["Email addresses", "Passwords"]);
    assert_eq!(adobe.password_risk, "plaintext");
    assert_eq!(adobe.records, 152_445_165);
    assert!(adobe.description.starts_with("In October 2013"));

    let linkedin = &exposures[1];
    assert_eq!(linkedin.breach, "LinkedIn");
    assert_eq!(linkedin.breach_date, "2012-06-05");
    assert_eq!(
        linkedin.classes,
        ["Email addresses", "Passwords", "Job titles"]
    );
    assert_eq!(linkedin.password_risk, "easy-to-crack");
    assert_eq!(linkedin.records, 164_611_595);

    let unknown_domain = &exposures[2];
    assert_eq!(unknown_domain.breach, "No Domain Example");
    assert_eq!(unknown_domain.domain, "unknown");
    assert_eq!(unknown_domain.password_risk, "unknown");
    assert_eq!(unknown_domain.records, 42);
    assert_eq!(unknown_domain.classes, ["Email addresses"]);

    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://api.xposedornot.com/v1/breach-analytics?email=user%2Btag%40example.com"
    );
    assert!(header(&requests[0], "user-agent").is_some());
    assert_eq!(header(&requests[0], "accept"), Some("application/json"));
}

#[test]
fn xposed_not_found_shapes_yield_zero_exposures() {
    let transport = FakeTransport::new(vec![
        response(200, &[], XPOSED_NOT_FOUND),
        response(404, &[], "provider-body-marker-404"),
        response(200, &[], r#"{"ExposedBreaches":{"breaches_details":[]}}"#),
        response(200, &[], r#"{"status":"success","breaks":[]}"#),
    ]);
    let source = xposed_with(&transport);
    for _ in 0..4 {
        assert_eq!(source.lookup("user@example.com"), Ok(Vec::new()));
    }
    assert_eq!(transport.request_count(), 4);
}

#[test]
fn xposed_check_email_shape_parses_names_with_unknown_metadata() {
    let transport = FakeTransport::new(vec![response(200, &[], XPOSED_CHECK_EMAIL)]);
    let source = xposed_with(&transport);
    let exposures = source.lookup("user@example.com").expect("names parse");
    assert_eq!(exposures.len(), 2);
    assert_eq!(
        exposures[0],
        Exposure {
            breach: "Adobe".to_owned(),
            domain: "unknown".to_owned(),
            breach_date: "unknown".to_owned(),
            classes: Vec::new(),
            password_risk: "unknown".to_owned(),
            records: 0,
            description: String::new(),
        }
    );
    assert_eq!(exposures[1].breach, "LinkedIn");
    assert_eq!(exposures[1].domain, "unknown");
}

#[test]
fn xposed_duplicate_breaches_in_one_response_are_collapsed() {
    let body = r#"{"ExposedBreaches":{"breaches_details":[
        {"breach":"Adobe","domain":"adobe.com","xposed_data":"Passwords","xposed_records":1},
        {"breach":" adobe ","domain":"ADOBE.COM","xposed_data":"Email addresses","xposed_records":2}
    ]}}"#;
    let transport = FakeTransport::new(vec![response(200, &[], body)]);
    let exposures = xposed_with(&transport)
        .lookup("user@example.com")
        .expect("duplicates parse");
    assert_eq!(exposures.len(), 1);
    assert_eq!(exposures[0].breach, "Adobe");
    assert_eq!(exposures[0].domain, "adobe.com");
}

#[test]
fn xposed_invalid_or_provider_error_responses_are_opaque() {
    let marker = "RAW-PROVIDER-BODY-MARKER-8c1f";
    let body = format!(r#"{{"status":"error","message":"{marker}"}}"#);
    let transport = FakeTransport::new(vec![
        response(200, &[], &format!("not-json-{marker}")),
        response(200, &[], &body),
        response(500, &[], marker),
    ]);
    let source = xposed_with(&transport);

    let invalid = source
        .lookup("user@example.com")
        .expect_err("invalid JSON fails");
    assert_eq!(invalid, "breach: xposedornot: invalid response");
    assert!(!invalid.contains(marker));

    let provider_error = source
        .lookup("user@example.com")
        .expect_err("provider error fails");
    assert_eq!(provider_error, "breach: xposedornot: provider error");
    assert!(!provider_error.contains(marker));

    let status_error = source
        .lookup("user@example.com")
        .expect_err("HTTP 500 fails");
    assert_eq!(
        status_error,
        "breach: xposedornot: unexpected HTTP status 500"
    );
    assert!(!status_error.contains(marker));
    assert!(!status_error.contains("user@example.com"));
}

#[test]
fn xposed_429_honours_retry_after_and_retries_once() {
    let transport = FakeTransport::new(vec![
        response(429, &[("Retry-After", "3")], "rate-limit-body-marker"),
        response(200, &[], XPOSED_FOUND),
    ]);
    let (sleep, delays) = recording_sleep();
    let source = xposed_with_sleep(&transport, sleep);
    let exposures = source.lookup("user@example.com").expect("retry succeeds");
    assert_eq!(exposures.len(), 3);
    assert_eq!(transport.request_count(), 2);
    assert_eq!(
        *delays.lock().expect("delays lock"),
        vec![Duration::from_secs(3)]
    );
}

#[test]
fn xposed_429_without_retry_after_uses_provider_default_backoff() {
    let transport = FakeTransport::new(vec![
        response(429, &[], "rate-limit-body-marker"),
        response(200, &[], XPOSED_FOUND),
    ]);
    let (sleep, delays) = recording_sleep();
    let source = xposed_with_sleep(&transport, sleep);
    source.lookup("user@example.com").expect("retry succeeds");
    assert_eq!(
        *delays.lock().expect("delays lock"),
        vec![Duration::from_secs(2)]
    );
}

#[test]
fn xposed_persistent_429_is_a_per_lookup_error_and_does_not_poison_later_lookup() {
    let transport = FakeTransport::new(vec![
        response(429, &[], "first-429-body-marker"),
        response(429, &[], "second-429-body-marker"),
        response(200, &[], XPOSED_FOUND),
    ]);
    let (sleep, delays) = recording_sleep();
    let source = xposed_with_sleep(&transport, sleep);

    let error = source
        .lookup("first@example.com")
        .expect_err("persistent 429 fails");
    assert_eq!(error, "breach: xposedornot: rate limited");
    assert!(!error.contains("body-marker"));
    assert_eq!(transport.request_count(), 2);
    assert_eq!(
        *delays.lock().expect("delays lock"),
        vec![Duration::from_secs(2)]
    );

    let exposures = source
        .lookup("second@example.com")
        .expect("later lookup still works");
    assert_eq!(exposures.len(), 3);
    assert_eq!(transport.request_count(), 3);
}

#[test]
fn xposed_retry_after_above_cap_fails_without_sleeping_or_retrying() {
    let transport = FakeTransport::new(vec![
        response(429, &[("Retry-After", "3600")], "body-marker"),
        response(200, &[], XPOSED_FOUND),
    ]);
    let (sleep, delays) = recording_sleep();
    let source = xposed_with_sleep(&transport, sleep);
    let error = source
        .lookup("user@example.com")
        .expect_err("huge retry-after fails fast");
    assert_eq!(error, "breach: xposedornot: rate limited");
    assert_eq!(transport.request_count(), 1);
    assert!(delays.lock().expect("delays lock").is_empty());
}

#[test]
fn xposed_redirect_status_is_rejected_without_retry() {
    let transport = FakeTransport::new(vec![response(
        302,
        &[("Location", "https://example.invalid/elsewhere")],
        "redirect-body-marker",
    )]);
    let source = xposed_with(&transport);
    let error = source
        .lookup("user@example.com")
        .expect_err("redirect must not be followed");
    assert_eq!(error, "breach: xposedornot: unexpected HTTP status 302");
    assert_eq!(transport.request_count(), 1);
}

#[test]
fn xposed_rejects_invalid_email_without_any_request() {
    let transport = FakeTransport::new(vec![]);
    let source = xposed_with(&transport);
    for email in [
        "",
        "no-at-sign",
        "user name@example.com",
        "user\n@example.com",
    ] {
        let error = source.lookup(email).expect_err("invalid address fails");
        assert_eq!(error, "breach: xposedornot: invalid email address");
    }
    assert_eq!(transport.request_count(), 0);
}

#[test]
fn constructing_sources_makes_no_request() {
    let xposed_transport = FakeTransport::new(vec![]);
    let _xposed = xposed_with(&xposed_transport);
    assert_eq!(xposed_transport.request_count(), 0);

    let hibp_transport = FakeTransport::new(vec![]);
    let _hibp = hibp_with_secret(
        "symvault://breach/hibp",
        "hibp-secret-marker-9f3a",
        &hibp_transport,
        None,
    )
    .expect("client constructs");
    assert_eq!(hibp_transport.request_count(), 0);
}

#[test]
fn hibp_requires_explicit_secret_reference_and_optional_absent_stays_disabled() {
    let marker = "literal-hibp-key-marker-77c2";
    let error = Hibp::from_reference(marker).expect_err("literal key is rejected");
    assert_eq!(
        error,
        "breach: hibp: api key must be an explicit secret reference"
    );
    assert!(!error.contains(marker));

    assert!(
        Hibp::from_optional_reference(None)
            .expect("none is disabled")
            .is_none()
    );
    assert!(
        Hibp::from_optional_reference(Some("   "))
            .expect("blank is disabled")
            .is_none()
    );
    let literal = Hibp::from_optional_reference(Some(marker)).expect_err("literal rejected");
    assert!(!literal.contains(marker));

    let resolver = SecretResolver::new(FakeBackend { secret: None });
    let unresolved = Hibp::from_reference_with_resolver("env://HIBP_API_KEY", &resolver)
        .expect_err("unset env fails closed");
    assert_eq!(
        unresolved,
        "breach: hibp: api key reference could not be resolved"
    );
    let unresolved_vault = Hibp::from_reference_with_resolver("symvault://breach/hibp", &resolver)
        .expect_err("unavailable vault fails closed");
    assert_eq!(
        unresolved_vault,
        "breach: hibp: api key reference could not be resolved"
    );
}

#[test]
fn hibp_resolves_key_and_sends_required_headers() {
    let marker = "hibp-secret-marker-9f3a";
    let transport = FakeTransport::new(vec![response(200, &[], HIBP_FOUND)]);
    let hibp =
        hibp_with_secret("symvault://breach/hibp", marker, &transport, None).expect("key resolves");
    let exposures = hibp.lookup("user+tag@example.com").expect("fixture parses");

    assert_eq!(hibp.name(), HIBP_SOURCE);
    assert_eq!(hibp.name(), "hibp");
    assert_eq!(exposures.len(), 3);

    let adobe = &exposures[0];
    assert_eq!(adobe.breach, "Adobe");
    assert_eq!(adobe.domain, "adobe.com");
    assert_eq!(adobe.breach_date, "2013-10-04");
    assert_eq!(adobe.classes, ["Email addresses", "Passwords", "Usernames"]);
    assert_eq!(adobe.password_risk, "unknown");
    assert_eq!(adobe.records, 152_445_165);
    assert_eq!(
        adobe.description,
        "In October 2013, Adobe & partners suffered a data breach."
    );

    let dropbox = &exposures[1];
    assert_eq!(dropbox.breach, "Dropbox");
    assert_eq!(dropbox.domain, "dropbox.com");
    assert_eq!(dropbox.records, 68_648_009);
    assert_eq!(
        dropbox.description,
        "In mid-2012, Dropbox suffered a breach exposing credentials."
    );

    let fallback = &exposures[2];
    assert_eq!(fallback.breach, "Service Without Name Field");
    assert_eq!(fallback.domain, "unknown");
    assert_eq!(fallback.breach_date, "unknown");
    assert!(fallback.classes.is_empty());
    assert_eq!(fallback.records, 5);

    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://haveibeenpwned.com/api/v3/breachedaccount/user%2Btag%40example.com?truncateResponse=false"
    );
    assert_eq!(header(&requests[0], "hibp-api-key"), Some(marker));
    assert_eq!(header(&requests[0], "accept"), Some("application/json"));
    assert!(
        header(&requests[0], "user-agent")
            .is_some_and(|value| value.starts_with("symaira-eraseme/"))
    );
    assert!(!requests[0].url.contains(marker));
}

#[test]
fn hibp_key_from_environment_reference_works_and_missing_env_makes_no_request() {
    let marker = "env-secret-marker-2b7d";
    let resolver = SecretResolver::with_environment(
        FakeBackend { secret: None },
        BTreeMap::from([("HIBP_API_KEY".to_owned(), marker.to_owned())]),
    );
    let hibp = Hibp::from_reference_with_resolver("env://HIBP_API_KEY", &resolver)
        .expect("env reference resolves");
    let transport = FakeTransport::new(vec![response(200, &[], HIBP_FOUND)]);
    let hibp = hibp.with_transport(Arc::clone(&transport) as Arc<dyn BreachTransport>);
    hibp.lookup("user@example.com").expect("lookup succeeds");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(header(&requests[0], "hibp-api-key"), Some(marker));

    let missing_transport = FakeTransport::new(vec![]);
    let missing = Hibp::from_reference_with_resolver("env://MISSING_HIBP_KEY", &resolver)
        .expect_err("missing env fails closed");
    assert!(!missing.contains(marker));
    let _ = missing_transport;
}

#[test]
fn hibp_key_never_appears_in_debug_errors_or_results() {
    let marker = "hibp-secret-marker-9f3a";
    let transport = FakeTransport::new(vec![
        response(401, &[], &format!("provider echoed {marker}")),
        response(200, &[], &format!("not-json-{marker}")),
        response(200, &[], HIBP_FOUND),
    ]);
    let hibp =
        hibp_with_secret("symvault://breach/hibp", marker, &transport, None).expect("key resolves");

    let debug = format!("{hibp:?}");
    assert!(!debug.contains(marker));
    assert!(debug.contains("redacted"));

    let rejected = hibp.lookup("user@example.com").expect_err("401 rejected");
    assert_eq!(rejected, "breach: hibp: request rejected");
    assert!(!rejected.contains(marker));

    let invalid = hibp
        .lookup("user@example.com")
        .expect_err("invalid JSON fails");
    assert_eq!(invalid, "breach: hibp: invalid response");
    assert!(!invalid.contains(marker));

    let exposures = hibp.lookup("user@example.com").expect("fixture parses");
    let serialized = serde_json::to_string(&exposures).expect("serialize exposures");
    assert!(!serialized.contains(marker));
    assert!(
        !transport
            .requests()
            .iter()
            .any(|record| record.url.contains(marker))
    );
}

#[test]
fn hibp_404_and_empty_array_yield_zero_exposures() {
    let transport = FakeTransport::new(vec![
        response(404, &[], "provider-body-marker-404"),
        response(200, &[], "[]"),
    ]);
    let hibp = hibp_with_secret(
        "symvault://breach/hibp",
        "hibp-secret-marker-9f3a",
        &transport,
        None,
    )
    .expect("key resolves");
    assert_eq!(hibp.lookup("user@example.com"), Ok(Vec::new()));
    assert_eq!(hibp.lookup("user@example.com"), Ok(Vec::new()));
    assert_eq!(transport.request_count(), 2);
}

#[test]
fn hibp_429_honours_retry_after_and_retries_once() {
    let transport = FakeTransport::new(vec![
        response(429, &[("retry-after", "4")], "rate-limit-body-marker"),
        response(200, &[], HIBP_FOUND),
    ]);
    let (sleep, delays) = recording_sleep();
    let hibp = hibp_with_secret(
        "symvault://breach/hibp",
        "hibp-secret-marker-9f3a",
        &transport,
        Some(sleep),
    )
    .expect("key resolves");
    let exposures = hibp.lookup("user@example.com").expect("retry succeeds");
    assert_eq!(exposures.len(), 3);
    assert_eq!(transport.request_count(), 2);
    assert_eq!(
        *delays.lock().expect("delays lock"),
        vec![Duration::from_secs(4)]
    );
}

#[test]
fn hibp_persistent_429_is_reported_without_raw_body_or_key() {
    let marker = "hibp-secret-marker-9f3a";
    let transport = FakeTransport::new(vec![
        response(429, &[("Retry-After", "1")], &format!("body {marker}")),
        response(429, &[("Retry-After", "1")], &format!("body {marker}")),
    ]);
    let (sleep, delays) = recording_sleep();
    let hibp = hibp_with_secret("symvault://breach/hibp", marker, &transport, Some(sleep))
        .expect("key resolves");
    let error = hibp
        .lookup("user@example.com")
        .expect_err("persistent 429 fails");
    assert_eq!(error, "breach: hibp: rate limited");
    assert!(!error.contains(marker));
    assert_eq!(transport.request_count(), 2);
    assert_eq!(
        *delays.lock().expect("delays lock"),
        vec![Duration::from_secs(1)]
    );
}

#[test]
fn hibp_rejects_invalid_key_formats_without_echoing_the_secret() {
    for secret in ["   ", "abc\nInjected: yes", "abc def"] {
        let resolver = SecretResolver::new(FakeBackend {
            secret: Some(secret.to_owned()),
        });
        let error = Hibp::from_reference_with_resolver("symvault://breach/hibp", &resolver)
            .expect_err("invalid key fails");
        assert!(!error.contains("abc"));
        assert!(!error.contains("Injected"));
        assert!(error.starts_with("breach: hibp: "));
    }
}

#[test]
fn hibp_rejects_invalid_email_without_any_request() {
    let transport = FakeTransport::new(vec![]);
    let hibp = hibp_with_secret(
        "symvault://breach/hibp",
        "hibp-secret-marker-9f3a",
        &transport,
        None,
    )
    .expect("key resolves");
    let error = hibp.lookup("").expect_err("invalid address fails");
    assert_eq!(error, "breach: hibp: invalid email address");
    assert_eq!(transport.request_count(), 0);
}

#[test]
fn merge_produces_one_entry_per_breach_and_domain_with_both_sources() {
    let xposed_transport = FakeTransport::new(vec![response(200, &[], XPOSED_FOUND)]);
    let xposed = xposed_with(&xposed_transport)
        .lookup("user@example.com")
        .expect("xposed fixture parses");
    let hibp_transport = FakeTransport::new(vec![response(200, &[], HIBP_FOUND)]);
    let hibp_client = hibp_with_secret(
        "symvault://breach/hibp",
        "hibp-secret-marker-9f3a",
        &hibp_transport,
        None,
    )
    .expect("key resolves");
    let hibp = hibp_client
        .lookup("user@example.com")
        .expect("hibp fixture parses");

    let merged = merge_exposures(&[("xposedornot", xposed), ("hibp", hibp)]);
    assert_eq!(merged.len(), 5);

    let adobe = merged
        .iter()
        .find(|entry| entry.exposure.breach == "Adobe")
        .expect("Adobe merged");
    assert_eq!(adobe.sources, ["xposedornot", "hibp"]);
    assert_eq!(adobe.exposure.domain, "adobe.com");
    assert_eq!(adobe.exposure.breach_date, "2013-10-04");
    assert_eq!(
        adobe.exposure.classes,
        ["Email addresses", "Passwords", "Usernames"]
    );
    assert_eq!(adobe.exposure.password_risk, "plaintext");
    assert_eq!(adobe.exposure.records, 152_445_165);
    assert_eq!(
        adobe.exposure.description,
        "In October 2013, Adobe suffered a data breach affecting customer accounts."
    );

    let adobe_json = serde_json::to_value(adobe).expect("serialize merged");
    assert_eq!(adobe_json["sources"], json!(["xposedornot", "hibp"]));
    assert_eq!(adobe_json["breach"], json!("Adobe"));
    assert!(adobe_json.get("exposure").is_none());

    let dropbox = merged
        .iter()
        .find(|entry| entry.exposure.breach == "Dropbox")
        .expect("Dropbox present");
    assert_eq!(dropbox.sources, ["hibp"]);

    let linkedin = merged
        .iter()
        .find(|entry| entry.exposure.breach == "LinkedIn")
        .expect("LinkedIn present");
    assert_eq!(linkedin.sources, ["xposedornot"]);
}

#[test]
fn merge_uses_name_and_domain_key_and_enriches_missing_metadata() {
    let base = |breach: &str, domain: &str| Exposure {
        breach: breach.to_owned(),
        domain: domain.to_owned(),
        breach_date: "unknown".to_owned(),
        classes: Vec::new(),
        password_risk: "unknown".to_owned(),
        records: 0,
        description: String::new(),
    };
    let first = base(" Example ", "Example.COM");
    let duplicate = Exposure {
        breach: "example".to_owned(),
        domain: "example.com".to_owned(),
        breach_date: "2020-01-02".to_owned(),
        classes: vec!["Email addresses".to_owned(), "Passwords".to_owned()],
        password_risk: "hashed".to_owned(),
        records: 99,
        description: "Filled in by the second provider.".to_owned(),
    };
    let same_name_other_domain = base("Example", "other.example.com");
    let unknown_domain = base("Unknown Domain", "");

    let merged = merge_exposures(&[
        ("xposedornot", vec![first]),
        ("xposedornot", vec![duplicate.clone()]),
        (
            "hibp",
            vec![duplicate, same_name_other_domain, unknown_domain],
        ),
    ]);

    assert_eq!(merged.len(), 3);
    let enriched = merged
        .iter()
        .find(|entry| entry.exposure.domain == "example.com")
        .expect("merged entry");
    assert_eq!(enriched.sources, ["xposedornot", "hibp"]);
    assert_eq!(enriched.exposure.breach, "Example");
    assert_eq!(enriched.exposure.breach_date, "2020-01-02");
    assert_eq!(enriched.exposure.classes, ["Email addresses", "Passwords"]);
    assert_eq!(enriched.exposure.password_risk, "hashed");
    assert_eq!(enriched.exposure.records, 99);
    assert_eq!(
        enriched.exposure.description,
        "Filled in by the second provider."
    );

    let other = merged
        .iter()
        .find(|entry| entry.exposure.domain == "other.example.com")
        .expect("different domain stays separate");
    assert_eq!(other.exposure.breach, "Example");

    let unknown = merged
        .iter()
        .find(|entry| entry.exposure.breach == "Unknown Domain")
        .expect("unknown domain normalized");
    assert_eq!(unknown.exposure.domain, "unknown");
}
