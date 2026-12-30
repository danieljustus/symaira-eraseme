use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use symeraseme_core::breach::{HttpResponse, TransportError};
use symeraseme_core::footprint::{
    self, ScanTransport, record_hits, scan_with_transport, validate_username,
};
use symeraseme_core::storage::Store;

const RECORDED: &str = include_str!("fixtures/footprint/site-responses.json");

struct Recorded {
    by_url: BTreeMap<String, (String, String)>,
    responses: BTreeMap<(String, String), u16>,
    timeouts: Mutex<Vec<u64>>,
}

impl Recorded {
    fn load() -> Self {
        let document: Value = serde_json::from_str(RECORDED).expect("recorded JSON");
        let mut by_url = BTreeMap::new();
        let mut responses = BTreeMap::new();
        for site in document["sites"].as_array().expect("sites array") {
            let name = site["site"].as_str().expect("site name").to_owned();
            for request in site["requests"].as_array().expect("requests array") {
                let username = request["username"].as_str().expect("username").to_owned();
                let key = (name.clone(), username.clone());
                by_url.insert(
                    request["url"].as_str().expect("url").to_owned(),
                    key.clone(),
                );
                responses.insert(
                    key,
                    u16::try_from(request["status"].as_u64().expect("status")).expect("u16"),
                );
            }
        }
        Self {
            by_url,
            responses,
            timeouts: Mutex::new(Vec::new()),
        }
    }
}

impl ScanTransport for Recorded {
    fn get(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
        timeout_ms: u64,
    ) -> Result<HttpResponse, TransportError> {
        self.timeouts.lock().unwrap().push(timeout_ms);
        let status = self
            .by_url
            .get(url)
            .and_then(|key| self.responses.get(key).copied())
            .unwrap_or(404);
        Ok(HttpResponse::new(status, &[], ""))
    }
}

#[test]
fn recorded_responses_reproduce_hits_and_misses_for_every_curated_site() {
    let recorded = Recorded::load();
    let (attribution, sites) = footprint::sites::load().expect("site definitions");
    assert_eq!(attribution.license, "MIT");
    assert_eq!(attribution.project, "sherlock-project/sherlock");
    let document: Value = serde_json::from_str(RECORDED).expect("recorded JSON");
    let recorded_ids: Vec<&str> = document["sites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|site| site["site"].as_str().unwrap())
        .collect();
    let defined_ids: Vec<&str> = sites.iter().map(|site| site.id.as_str()).collect();
    assert_eq!(recorded_ids, defined_ids, "every curated site has fixtures");

    for site in document["sites"].as_array().unwrap() {
        let name = site["site"].as_str().unwrap();
        for request in site["requests"].as_array().unwrap() {
            let username = request["username"].as_str().unwrap().to_owned();
            let outcome = scan_with_transport(std::slice::from_ref(&username), &recorded).unwrap();
            let result = outcome
                .results
                .iter()
                .find(|result| result.site == name)
                .expect("result for site");
            let expected = request["case"].as_str().unwrap();
            assert_eq!(
                (result.status.as_str(), result.http_status),
                (
                    if expected == "hit" { "hit" } else { "miss" },
                    Some(request["status"].as_u64().unwrap() as u16)
                ),
                "recorded {expected} for {name}/{username}"
            );
        }
    }
    assert!(
        recorded
            .timeouts
            .lock()
            .unwrap()
            .iter()
            .all(|timeout| *timeout == 8000)
    );
}

#[test]
fn only_not_found_answers_count_as_a_missing_account() {
    struct Fixed(u16);
    impl ScanTransport for Fixed {
        fn get(
            &self,
            _url: &str,
            _headers: &[(&str, &str)],
            _timeout_ms: u64,
        ) -> Result<HttpResponse, TransportError> {
            Ok(HttpResponse::new(self.0, &[], ""))
        }
    }
    for (code, expected) in [
        (200, "hit"),
        (404, "miss"),
        (410, "miss"),
        (301, "unknown"),
        (308, "unknown"),
        (403, "unknown"),
        (429, "unknown"),
        (503, "unknown"),
    ] {
        let outcome = scan_with_transport(&["blue".to_owned()], &Fixed(code)).unwrap();
        for result in &outcome.results {
            assert_eq!(result.status, expected, "{code} from {}", result.site);
            assert_eq!(result.http_status, Some(code));
        }
        assert_eq!(outcome.hits.is_empty(), expected != "hit", "{code}");
    }
}

#[test]
fn missing_marker_rule_and_validation_fail_closed() {
    let source = include_str!("../src/footprint/sites.yaml");
    let (_, mut sites) = footprint::sites::parse_and_validate(source).unwrap();
    sites[0].missing_marker = Some("No such user.".to_owned());
    assert!(!sites[0].is_hit(&HttpResponse::new(200, &[], "No such user.")));
    assert!(sites[0].is_hit(&HttpResponse::new(200, &[], "profile")));

    // "Not found" and the marker count before the accepted statuses.
    sites[0].statuses.push(404);
    for (status, body, expected) in [
        (200, "profile", "hit"),
        (200, "No such user.", "miss"),
        (302, "No such user.", "miss"),
        (404, "profile", "miss"),
        (302, "profile", "unknown"),
    ] {
        let response = HttpResponse::new(status, &[], body);
        assert_eq!(sites[0].verdict(&response), expected, "{status} {body}");
    }

    let bad = source.replacen("category: technology", "category: unknown", 1);
    assert!(footprint::sites::parse_and_validate(&bad).is_err());
    assert!(validate_username("bad/name").is_err());
    assert!(validate_username("good.name-1").is_ok());
}

#[test]
fn scan_concurrency_is_bounded_to_four() {
    struct SlowTransport {
        active: Arc<AtomicUsize>,
        maximum: Arc<AtomicUsize>,
    }
    impl ScanTransport for SlowTransport {
        fn get(
            &self,
            _url: &str,
            _headers: &[(&str, &str)],
            _timeout_ms: u64,
        ) -> Result<HttpResponse, TransportError> {
            let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.maximum.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            self.active.fetch_sub(1, Ordering::SeqCst);
            Ok(HttpResponse::new(404, &[], ""))
        }
    }
    let transport = SlowTransport {
        active: Arc::new(AtomicUsize::new(0)),
        maximum: Arc::new(AtomicUsize::new(0)),
    };
    let outcome = scan_with_transport(&["first".into(), "second".into()], &transport).unwrap();
    assert_eq!(outcome.hits.len(), 0);
    assert_eq!(outcome.results.len(), 16);
    let max = transport.maximum.load(Ordering::SeqCst);
    assert!((2..=4).contains(&max), "observed concurrency {max}");
}

#[test]
fn hits_are_recorded_as_unconfirmed_profiles_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("db")).unwrap();
    let hit = footprint::ScanHit {
        site: "github".to_owned(),
        platform: "github".to_owned(),
        category: "technology".to_owned(),
        username: "blue".to_owned(),
        url: "https://github.com/blue".to_owned(),
    };
    let recorded = record_hits(&store, std::slice::from_ref(&hit), 100).unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].state, "likely_account");
    assert_eq!(recorded[0].source, "public_check");
    assert_eq!(recorded[0].url, "https://github.com/blue");
    let again = record_hits(&store, &[hit], 200).unwrap();
    assert!(again.is_empty(), "existing hit must not be duplicated");
    let listed = footprint::execute(&store, "list", &serde_json::json!({}), &[], 200).unwrap();
    assert_eq!(listed["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(listed["profiles"][0]["state"], "likely_account");
}
