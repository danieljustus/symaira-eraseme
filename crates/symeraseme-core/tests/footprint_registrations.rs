use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use symeraseme_core::breach::{HttpResponse, TransportError};
use symeraseme_core::footprint::registrations::{
    Method, RegistrationRequest, check_with_transport, parse_and_validate, services,
};
use symeraseme_core::footprint::{
    self, RegistrationResult, RegistrationTransport, record_registrations,
};
use symeraseme_core::storage::Store;

const DEFINITIONS: &str = include_str!("../src/footprint/registrations.yaml");
const RECORDED: &str = include_str!("fixtures/footprint/registration-responses.json");
const REGISTERED: &str = "test@example.com";

fn recorded() -> Value {
    serde_json::from_str(RECORDED).expect("recorded JSON")
}

/// Answers every request with one fixed response and logs requests and pauses.
struct Fixed {
    response: Result<HttpResponse, TransportError>,
    requests: Mutex<Vec<(Method, String, Option<String>)>>,
    pauses: Mutex<Vec<Duration>>,
}

impl Fixed {
    fn new(response: Result<HttpResponse, TransportError>) -> Self {
        Self {
            response,
            requests: Mutex::default(),
            pauses: Mutex::default(),
        }
    }
}

impl RegistrationTransport for Fixed {
    fn send(&self, request: &RegistrationRequest) -> Result<HttpResponse, TransportError> {
        self.requests.lock().unwrap().push((
            request.method,
            request.url.clone(),
            request.body.clone(),
        ));
        self.response.clone()
    }

    fn pause(&self, interval: Duration) {
        self.pauses.lock().unwrap().push(interval);
    }
}

fn check(addresses: &[&str], transport: &dyn RegistrationTransport) -> Vec<RegistrationResult> {
    let addresses: Vec<String> = addresses.iter().map(ToString::to_string).collect();
    check_with_transport(&addresses, transport).unwrap()
}

#[test]
fn recorded_answers_classify_every_curated_service() {
    let document = recorded();
    let recorded: BTreeMap<&str, &Vec<Value>> = document["services"]
        .as_array()
        .unwrap()
        .iter()
        .map(|service| {
            (
                service["service"].as_str().unwrap(),
                service["requests"].as_array().unwrap(),
            )
        })
        .collect();
    let services = services().unwrap();
    assert_eq!(recorded.len(), services.len());
    for service in services {
        assert_eq!(service.side_effects, "none");
        let mut cases = Vec::new();
        for request in recorded[service.id.as_str()] {
            let status = u16::try_from(request["status"].as_u64().unwrap()).unwrap();
            let transport = Fixed::new(Ok(HttpResponse::new(
                status,
                &[],
                request["body"].as_str().unwrap(),
            )));
            let results = check(&[REGISTERED], &transport);
            let result = results
                .iter()
                .find(|result| result.service == service.id)
                .unwrap();
            let expected = request["case"].as_str().unwrap();
            assert_eq!(result.status, expected, "{} HTTP {status}", service.id);
            assert_eq!(result.http_status, Some(status));
            cases.push(expected);
        }
        assert!(
            cases.contains(&"registered") && cases.contains(&"not_registered"),
            "{} needs both recorded answers",
            service.id
        );
    }
}

#[test]
fn unexpected_answers_degrade_to_unknown() {
    let mut responses = vec![
        Err(TransportError),
        Ok(HttpResponse::new(503, &[], r#"{"exists":true}"#)),
    ];
    for body in [
        "<html>captcha</html>",
        "{}",
        r#"{"exists":"true"}"#,
        // Contradictory or incomplete answers of X.
        r#"{"valid":true,"taken":true}"#,
        r#"{"valid":true,"taken":null}"#,
        r#"{"valid":true}"#,
        r#"{"taken":true}"#,
    ] {
        responses.push(Ok(HttpResponse::new(200, &[], body)));
    }
    for response in responses {
        let results = check(&[REGISTERED], &Fixed::new(response.clone()));
        assert_eq!(results.len(), services().unwrap().len());
        for result in results {
            assert_eq!(result.status, "unknown", "{} {response:?}", result.service);
        }
    }
}

#[test]
fn requests_encode_the_address_and_respect_the_service_interval() {
    let transport = Fixed::new(Ok(HttpResponse::new(200, &[], "{}")));
    let results = check(
        &[
            "a+b'c@example.com",
            "A+B'C@example.com",
            "second@example.com",
        ],
        &transport,
    );
    let count = services().unwrap().len();
    assert_eq!(results.len(), 2 * count, "duplicate addresses collapse");
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 2 * count);
    for (method, url, body) in requests.iter() {
        assert!(url.starts_with("https://"));
        match method {
            Method::Get => {
                assert!(body.is_none());
                assert!(!url.contains('@') && !url.contains('+') && !url.contains('\''));
            }
            Method::Post => assert!(body.as_deref().unwrap().contains("@example.com")),
        }
    }
    let pauses = transport.pauses.lock().unwrap();
    assert_eq!(pauses.len(), count, "one pause per service, none up front");
    assert!(pauses.iter().all(|pause| *pause >= Duration::from_secs(1)));
}

#[test]
fn a_rate_limited_service_is_not_asked_again() {
    let transport = Fixed::new(Ok(HttpResponse::new(429, &[], "{}")));
    let results = check(&["one@example.com", "two@example.com"], &transport);
    assert!(results.iter().all(|result| result.status == "unknown"));
    assert_eq!(
        transport.requests.lock().unwrap().len(),
        services().unwrap().len()
    );
}

#[test]
fn invalid_addresses_send_nothing() {
    let transport = Fixed::new(Err(TransportError));
    for addresses in [vec![], vec!["notanemail".to_owned()]] {
        assert!(check_with_transport(&addresses, &transport).is_err());
    }
    assert!(transport.requests.lock().unwrap().is_empty());
}

#[test]
fn definitions_without_a_clean_side_effect_review_are_rejected() {
    assert!(parse_and_validate(DEFINITIONS).is_ok());
    for (from, to) in [
        ("side_effects: none", "side_effects: sends_email"),
        ("reviewed: \"2026-12-22\"", "reviewed: \"\""),
        ("min_interval_ms: 1000", "min_interval_ms: 0"),
        ("timeout_ms: 8000", "timeout_ms: 0"),
        ("category: technology", "category: unknown"),
        ("id: wordpress", "id: mozilla"),
        ("https://api.accounts", "http://api.accounts"),
        ("method: POST", "method: GET"),
        ("{/exists: true}", "{exists: true}"),
        ("{/exists: true}", "{}"),
        ("{/exists: true}", "{/exists: null}"),
        ("schema_version: 1", "schema_version: 2"),
    ] {
        assert!(DEFINITIONS.contains(from), "{from}");
        let changed = DEFINITIONS.replacen(from, to, 1);
        assert!(parse_and_validate(&changed).is_err(), "{to}");
    }
}

#[test]
fn registered_accounts_are_recorded_once_as_unconfirmed() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("db")).unwrap();
    let transport = Fixed::new(Ok(HttpResponse::new(
        200,
        &[],
        r#"{"exists":true,"status":20,"taken":false,"valid":true}"#,
    )));
    let results = check(&[REGISTERED], &transport);
    // A breach already seeded Spotify without a username: same account.
    let seeded = serde_json::json!({"platform": "spotify"});
    footprint::execute(&store, "add", &seeded, &[], 50).unwrap();

    let recorded = record_registrations(&store, &results, 100).unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].platform, "mozilla");
    assert_eq!(recorded[0].state, "likely_account");
    assert_eq!(recorded[0].source, "registration_check");
    assert_eq!(recorded[0].username, REGISTERED);

    let id = serde_json::json!({"id": recorded[0].id});
    footprint::execute(&store, "dismiss", &id, &[], 150).unwrap();
    assert!(
        record_registrations(&store, &results, 200)
            .unwrap()
            .is_empty(),
        "a dismissed account must not return"
    );
    let report = serde_json::json!({"redact": true});
    let report = footprint::execute(&store, "report", &report, &[], 200).unwrap();
    assert!(!report["report_html"].as_str().unwrap().contains(REGISTERED));
}
