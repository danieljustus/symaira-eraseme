//! Recording a request sent outside EraseMe (#1392).
//!
//! `campaign::record_sent` appends the `SENT` event with source `user` for a
//! request the person sent by hand. These tests pin the two halves of the
//! contract: which states accept the event, and that the deadline an EraseMe
//! send would record — the projection's `occurred_at + expected_response_days`
//! — is exactly what the hand-recorded send produces.

use serde_json::{Map, Value, json};
use symeraseme_core::campaign::{self, RecordSentError, SENT_RECORDABLE_STATUSES};
use symeraseme_core::storage::Store;
use symeraseme_core::storage::repository::Repository;
use symeraseme_core::storage::types::{EventType, Source};
use symeraseme_core::timeutil;
use tempfile::tempdir;
use time::OffsetDateTime;
use time::macros::datetime;

fn pinned_now() -> OffsetDateTime {
    datetime!(2026-12-03 12:00:00 +00:00)
}

fn open_store() -> (tempfile::TempDir, Store) {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("symeraseme.db")).expect("open store");
    (tree, store)
}

/// A request with a `PLANNED` event carrying the registry's response window.
fn planned_request(store: &Store, days: Option<i64>) -> i64 {
    let repository = Repository::new(store);
    let request_id = repository
        .create_removal_request("acxiom-us", "email", "campaign", "US", "", "")
        .expect("create removal request");
    let mut payload = Map::new();
    payload.insert("endpoint".to_owned(), json!("consumeradvo@acxiom.com"));
    if let Some(days) = days {
        payload.insert("expected_response_days".to_owned(), json!(days));
    }
    store
        .append_and_project(
            request_id,
            &EventType::Planned,
            &payload,
            &Source::System,
            pinned_now(),
        )
        .expect("planned event");
    request_id
}

fn events(store: &Store, request_id: i64) -> Vec<symeraseme_core::storage::EventRecord> {
    Repository::new(store)
        .get_events(request_id, 0)
        .expect("read events")
}

fn status(store: &Store, request_id: i64) -> Option<String> {
    Repository::new(store)
        .get_request_status(request_id)
        .expect("read status")
}

#[test]
fn a_planned_request_records_the_send_with_the_plan_window() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, Some(45));

    let recorded = campaign::record_sent(
        &store,
        request_id,
        " consumeradvo@acxiom.com ",
        Some("<hand-sent@example.invalid>"),
        pinned_now(),
    )
    .expect("record SENT");

    assert_eq!(recorded.request_id, request_id);
    assert_eq!(recorded.broker_id, "acxiom-us");
    assert_eq!(recorded.to, "consumeradvo@acxiom.com", "trimmed");
    assert_eq!(
        recorded.message_id.as_deref(),
        Some("<hand-sent@example.invalid>")
    );
    // Exactly the arithmetic the projection applies to a real send: 45 days.
    assert_eq!(recorded.deadline_at, "2027-01-17T12:00:00+00:00");
    assert_eq!(status(&store, request_id).as_deref(), Some("AWAITING_ACK"));
    // The reported deadline is the stored projection, not a second calculation.
    let stored: String = store
        .connection()
        .query_row(
            "SELECT deadline_at FROM request_state WHERE request_id = ?1",
            [request_id],
            |row| row.get(0),
        )
        .expect("stored deadline");
    assert_eq!(recorded.deadline_at, stored);

    let sent = events(&store, request_id)
        .into_iter()
        .find(|event| event.event_type == EventType::Sent)
        .expect("SENT event");
    assert_eq!(sent.source, Source::User, "a hand-send is a user event");
    assert_eq!(
        sent.payload.get("to").and_then(Value::as_str),
        Some("consumeradvo@acxiom.com")
    );
    assert_eq!(
        sent.payload.get("expected_response_days"),
        Some(&json!(45)),
        "the payload carries the plan's window so a replay reproduces the deadline"
    );
    assert_eq!(
        sent.payload.get("message_id").and_then(Value::as_str),
        Some("<hand-sent@example.invalid>")
    );
}

#[test]
fn a_request_without_a_plan_window_gets_the_thirty_day_default() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, None);

    let recorded =
        campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now()).expect("send");

    assert_eq!(recorded.deadline_at, "2027-01-02T12:00:00+00:00");
    assert_eq!(recorded.message_id, None);
    let sent = events(&store, request_id)
        .into_iter()
        .find(|event| event.event_type == EventType::Sent)
        .expect("SENT event");
    assert!(
        !sent.payload.contains_key("message_id"),
        "an unknown Message-ID is omitted, never recorded as null: {sent:?}"
    );
}

#[test]
fn a_send_failed_request_can_record_the_hand_send() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, Some(30));
    let mut failure = Map::new();
    failure.insert("error".to_owned(), json!("smtp: connection refused"));
    store
        .append_and_project(
            request_id,
            &EventType::SendFailed,
            &failure,
            &Source::System,
            pinned_now(),
        )
        .expect("send failed");
    assert_eq!(status(&store, request_id).as_deref(), Some("SEND_FAILED"));

    let recorded =
        campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now()).expect("send");

    assert_eq!(recorded.deadline_at, "2027-01-02T12:00:00+00:00");
    assert_eq!(status(&store, request_id).as_deref(), Some("AWAITING_ACK"));
}

#[test]
fn a_request_that_already_moved_past_the_send_is_refused() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, Some(30));
    campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now())
        .expect("first send");

    let error = campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now())
        .expect_err("a second SENT would restart the deadline");
    assert_eq!(
        error.to_string(),
        "request 1 is AWAITING_ACK: SENT can only be recorded for PLANNED or SEND_FAILED requests"
    );
    assert!(matches!(
        error,
        RecordSentError::StatusNotRecordable {
            status: Some(_),
            ..
        }
    ));
    // Nothing was appended by the refused call.
    assert_eq!(
        events(&store, request_id)
            .iter()
            .filter(|event| event.event_type == EventType::Sent)
            .count(),
        1
    );
}

#[test]
fn a_resolved_request_is_refused() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, Some(30));
    store
        .append_and_project(
            request_id,
            &EventType::Confirmed,
            &Map::new(),
            &Source::Inbox,
            pinned_now(),
        )
        .expect("confirmed");

    let error = campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now())
        .expect_err("refused");
    assert_eq!(
        error.to_string(),
        "request 1 is CONFIRMED: SENT can only be recorded for PLANNED or SEND_FAILED requests"
    );
}

#[test]
fn a_request_without_a_projection_row_is_refused() {
    let (_tree, store) = open_store();
    let request_id = Repository::new(&store)
        .create_removal_request("acxiom-us", "email", "campaign", "US", "", "")
        .expect("create removal request");

    let error = campaign::record_sent(&store, request_id, "a@b.example", None, pinned_now())
        .expect_err("refused");
    assert_eq!(
        error.to_string(),
        "request 1 has no recorded state: SENT can only be recorded for PLANNED or SEND_FAILED requests"
    );
}

#[test]
fn unknown_requests_and_empty_recipients_are_refused() {
    let (_tree, store) = open_store();
    let request_id = planned_request(&store, Some(30));

    let error =
        campaign::record_sent(&store, 99, "a@b.example", None, pinned_now()).expect_err("unknown");
    assert_eq!(error.to_string(), "request 99 not found");
    assert!(matches!(error, RecordSentError::RequestNotFound(99)));

    let error =
        campaign::record_sent(&store, request_id, "   ", None, pinned_now()).expect_err("empty to");
    assert_eq!(error.to_string(), "--to requires the recipient address");
    assert_eq!(status(&store, request_id).as_deref(), Some("PLANNED"));
}

#[test]
fn the_recordable_states_are_planned_and_send_failed() {
    assert_eq!(SENT_RECORDABLE_STATUSES, ["PLANNED", "SEND_FAILED"]);
    // The deadline the projection stores is the send path's own arithmetic.
    let now = pinned_now();
    assert_eq!(
        timeutil::format_iso(now + time::Duration::days(45)),
        "2027-01-17T12:00:00+00:00"
    );
}
