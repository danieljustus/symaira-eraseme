//! Planning exactly the brokers a caller named (#1392).
//!
//! `plan_campaign` normally narrows the registry by jurisdiction, law, priority,
//! category and status and then caps the result with `max_brokers`. An explicit
//! `broker_ids` list replaces that chain: the plan contains exactly those
//! brokers, in the order given, and an id the registry does not contain is an
//! error rather than an empty plan.

use serde_json::Value;
use symeraseme_core::campaign::{self, PlanError, PlanOpts};
use symeraseme_core::registry::load_embedded;
use symeraseme_core::storage::Store;
use tempfile::tempdir;
use time::macros::datetime;

fn now() -> time::OffsetDateTime {
    datetime!(2026-12-03 12:00:00 +00:00)
}

fn open_store() -> (tempfile::TempDir, Store) {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("symeraseme.db")).expect("open store");
    (tree, store)
}

fn plan(store: &Store, opts: PlanOpts) -> Result<campaign::PlanResult, PlanError> {
    let brokers = load_embedded().expect("embedded registry");
    campaign::plan_campaign(store, &brokers, "", &opts, now())
}

fn broker_ids(result: &campaign::PlanResult) -> Vec<String> {
    result
        .requests
        .iter()
        .map(|request| request.broker_id.clone())
        .collect()
}

#[test]
fn an_explicit_list_plans_exactly_those_brokers_in_order() {
    let (_tree, store) = open_store();
    let result = plan(
        &store,
        PlanOpts {
            campaign_id: "explicit".to_owned(),
            status: "active".to_owned(),
            max_brokers: 30,
            broker_ids: vec!["acxiom-us".to_owned(), "redfin-us".to_owned()],
            ..PlanOpts::default()
        },
    )
    .expect("plan");

    assert_eq!(broker_ids(&result), ["acxiom-us", "redfin-us"]);
    assert_eq!(result.total_brokers, 2);
    assert_eq!(result.matched, 2);
    assert_eq!(result.planned, 2);
    assert_eq!(result.skipped, 0);
    // The email request keeps the registry's response window; that window is
    // what `requests record-sent` later turns into a deadline.
    let acxiom = serde_json::to_value(&result.requests[0]).expect("request JSON");
    assert_eq!(acxiom["channel"], Value::from("email"));
    assert_eq!(acxiom["template"], Value::from("ccpa-deletion.en.md.j2"));
}

#[test]
fn an_explicit_list_ignores_the_metadata_filters_and_the_cap() {
    let (_tree, store) = open_store();
    // `redfin-us` is `US`/`CCPA`/`marketing`; the filters below name a
    // different jurisdiction, law, category and priority, and `--max 1` would
    // keep a single broker. An explicit selection must ignore all of them,
    // otherwise naming a broker could silently plan nothing.
    let result = plan(
        &store,
        PlanOpts {
            campaign_id: "filters".to_owned(),
            jurisdiction: "GDPR".to_owned(),
            law: "GDPR".to_owned(),
            priority: "high".to_owned(),
            category: "people-search".to_owned(),
            status: "out-of-business".to_owned(),
            max_brokers: 1,
            broker_ids: vec!["redfin-us".to_owned(), "acxiom-us".to_owned()],
            ..PlanOpts::default()
        },
    )
    .expect("plan");

    assert_eq!(broker_ids(&result), ["redfin-us", "acxiom-us"]);
    assert_eq!(result.planned, 2);
}

#[test]
fn a_repeated_id_plans_one_request() {
    let (_tree, store) = open_store();
    let result = plan(
        &store,
        PlanOpts {
            campaign_id: "duplicate".to_owned(),
            broker_ids: vec![
                "acxiom-us".to_owned(),
                "acxiom-us".to_owned(),
                "redfin-us".to_owned(),
            ],
            ..PlanOpts::default()
        },
    )
    .expect("plan");

    assert_eq!(broker_ids(&result), ["acxiom-us", "redfin-us"]);
    assert_eq!(result.total_brokers, 2);
}

#[test]
fn an_unknown_id_is_an_error_not_an_empty_plan() {
    let (_tree, store) = open_store();
    let error = plan(
        &store,
        PlanOpts {
            campaign_id: "unknown".to_owned(),
            broker_ids: vec!["acxiom-us".to_owned(), "not-a-broker".to_owned()],
            ..PlanOpts::default()
        },
    )
    .expect_err("unknown broker");

    assert!(matches!(error, PlanError::UnknownBroker(_)));
    assert_eq!(
        error.to_string(),
        "campaign: unknown broker \"not-a-broker\""
    );
    // The campaign row exists (the planner creates it first) but nothing was
    // planned for the known broker that preceded the failure.
    let planned: i64 = store
        .connection()
        .query_row("SELECT COUNT(*) FROM removal_requests", [], |row| {
            row.get(0)
        })
        .expect("count requests");
    assert_eq!(planned, 0);
}

#[test]
fn re_naming_an_already_planned_broker_is_skipped() {
    let (_tree, store) = open_store();
    let opts = |ids: &[&str]| PlanOpts {
        campaign_id: "repeat".to_owned(),
        broker_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        ..PlanOpts::default()
    };

    plan(&store, opts(&["acxiom-us"])).expect("first plan");
    let second = plan(&store, opts(&["acxiom-us", "redfin-us"])).expect("second plan");

    assert_eq!(broker_ids(&second), ["redfin-us"]);
    assert_eq!(second.planned, 1);
    assert_eq!(second.skipped, 1);
}

#[test]
fn the_filter_path_is_unchanged_without_an_explicit_list() {
    let (_tree, store) = open_store();
    let result = plan(
        &store,
        PlanOpts {
            campaign_id: "filters-only".to_owned(),
            category: "marketing".to_owned(),
            status: "active".to_owned(),
            max_brokers: 3,
            ..PlanOpts::default()
        },
    )
    .expect("plan");

    assert!(result.planned <= 3, "{result:?}");
    assert!(
        result
            .requests
            .iter()
            .all(|request| request.broker_id != "acxiom-us"),
        "acxiom-us is category `other`: {result:?}"
    );
}
