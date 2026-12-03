//! `requests record-sent` (#1392): a post-cutover command with no Go
//! counterpart, so it is tested against its own contract.
//!
//! The point of the command is that a request sent by hand stops being
//! `SEND_FAILED` and gets the deadline an EraseMe send would have recorded, so
//! the reminders and the silent-broker escalation apply to it.

use serde_json::{Map, Value, json};
use std::path::Path;
use std::process::{Command, Output};
use symeraseme_core::storage::Store;
use symeraseme_core::storage::types::{EventType, Source};
use symeraseme_core::timeutil;

fn run(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(args)
        .env_clear()
        .env("HOME", data_dir)
        .env("SYMERASEME_DATA_DIR", data_dir)
        .output()
        .expect("run symeraseme")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn store(data_dir: &Path) -> Store {
    Store::open(data_dir.join("symeraseme.db")).expect("open store")
}

/// Plans one request for `acxiom-us`, whose registry entry records a 45-day
/// response window, and returns its id.
fn planned_request(data_dir: &Path) -> i64 {
    let output = run(
        data_dir,
        &[
            "plan",
            "create",
            "--campaign",
            "hand-sent",
            "--broker",
            "acxiom-us",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "planned 1 request(s) for campaign hand-sent\n"
    );
    1
}

/// The projection row of one request: the status and deadline the CLI reports.
fn request_row(store: &Store, request_id: i64) -> Map<String, Value> {
    store
        .connection()
        .query_row(
            "SELECT current_status, deadline_at FROM request_state WHERE request_id = ?1",
            [request_id],
            |row| {
                let mut map = Map::new();
                map.insert("current_status".to_owned(), json!(row.get::<_, String>(0)?));
                map.insert(
                    "deadline_at".to_owned(),
                    json!(row.get::<_, Option<String>>(1)?),
                );
                Ok(map)
            },
        )
        .expect("request projection")
}

#[test]
fn a_planned_request_is_recorded_with_the_plan_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let request_id = planned_request(dir.path());

    let output = run(
        dir.path(),
        &[
            "requests",
            "record-sent",
            &request_id.to_string(),
            "--to",
            "consumeradvo@acxiom.com",
            "--message-id",
            "<hand-sent@example.invalid>",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        format!(
            "recorded SENT for request 1 (acxiom-us): to=consumeradvo@acxiom.com, deadline_at={}\n",
            stored_deadline(dir.path(), request_id)
        )
    );

    let store = store(dir.path());
    let row = request_row(&store, request_id);
    assert_eq!(row["current_status"], json!("AWAITING_ACK"));
    // Exactly the 45 days the registry records for acxiom-us, counted from the
    // moment the SENT event was recorded — the send path's own arithmetic.
    assert_eq!(
        row["deadline_at"],
        json!(expected_deadline(&store, request_id, 45))
    );

    let sent = store
        .connection()
        .query_row(
            "SELECT payload_json, source FROM request_events
             WHERE request_id = ?1 AND event_type = 'SENT'",
            [request_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .expect("SENT event");
    assert_eq!(sent.1, "user");
    let payload: Value = serde_json::from_str(&sent.0).expect("payload");
    assert_eq!(payload["to"], json!("consumeradvo@acxiom.com"));
    assert_eq!(payload["expected_response_days"], json!(45));
    assert_eq!(payload["message_id"], json!("<hand-sent@example.invalid>"));
}

fn stored_deadline(data_dir: &Path, request_id: i64) -> String {
    let store = store(data_dir);
    store
        .connection()
        .query_row(
            "SELECT deadline_at FROM request_state WHERE request_id = ?1",
            [request_id],
            |row| row.get(0),
        )
        .expect("deadline")
}

/// `occurred_at + days`, computed here from the recorded event so the test does
/// not read the value it is checking.
fn expected_deadline(store: &Store, request_id: i64, days: i64) -> String {
    let occurred_at: String = store
        .connection()
        .query_row(
            "SELECT occurred_at FROM request_events
             WHERE request_id = ?1 AND event_type = 'SENT'",
            [request_id],
            |row| row.get(0),
        )
        .expect("SENT occurred_at");
    let occurred_at = timeutil::parse_timestamp(&occurred_at).expect("timestamp");
    timeutil::format_iso(occurred_at + time::Duration::days(days))
}

#[test]
fn the_json_form_carries_the_same_record() {
    let dir = tempfile::tempdir().unwrap();
    let request_id = planned_request(dir.path());

    let output = run(
        dir.path(),
        &[
            "requests",
            "record-sent",
            &request_id.to_string(),
            "--to",
            "consumeradvo@acxiom.com",
            "--output",
            "json",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let json: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(json["request_id"], json!(request_id));
    assert_eq!(json["broker_id"], json!("acxiom-us"));
    assert_eq!(json["to"], json!("consumeradvo@acxiom.com"));
    assert!(
        json.get("message_id").is_none(),
        "an unknown Message-ID is omitted: {json}"
    );
    assert_eq!(
        json["deadline_at"],
        json!(expected_deadline(&store(dir.path()), request_id, 45))
    );
}

#[test]
fn a_send_failed_request_can_be_recorded_and_leaves_that_state() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path()).unwrap();
    let seeded = store(dir.path());
    let request_id = {
        let mut planned = Map::new();
        planned.insert("endpoint".to_owned(), json!("consumeradvo@acxiom.com"));
        planned.insert("expected_response_days".to_owned(), json!(30));
        let id = symeraseme_core::storage::repository::Repository::new(&seeded)
            .create_removal_request("acxiom-us", "email", "campaign", "US", "", "")
            .expect("create request");
        seeded
            .append_and_project(
                id,
                &EventType::Planned,
                &planned,
                &Source::System,
                time::macros::datetime!(2026-12-01 09:00:00 +00:00),
            )
            .expect("planned");
        let mut failure = Map::new();
        failure.insert("error".to_owned(), json!("smtp: connection refused"));
        seeded
            .append_and_project(
                id,
                &EventType::SendFailed,
                &failure,
                &Source::System,
                time::macros::datetime!(2026-12-01 09:05:00 +00:00),
            )
            .expect("send failed");
        id
    };
    assert_eq!(
        seeded
            .connection()
            .query_row(
                "SELECT current_status FROM request_state WHERE request_id = ?1",
                [request_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        "SEND_FAILED"
    );

    let output = run(
        dir.path(),
        &[
            "requests",
            "record-sent",
            &request_id.to_string(),
            "--to",
            "consumeradvo@acxiom.com",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));

    let store = store(dir.path());
    let row = request_row(&store, request_id);
    assert_eq!(row["current_status"], json!("AWAITING_ACK"));
    assert_eq!(
        row["deadline_at"],
        json!(expected_deadline(&store, request_id, 30))
    );
}

#[test]
fn unknown_and_invalid_requests_are_refused_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let request_id = planned_request(dir.path());

    let output = run(
        dir.path(),
        &["requests", "record-sent", "99", "--to", "a@b.example"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "request 99 not found\n");
    assert!(output.stdout.is_empty());

    let output = run(
        dir.path(),
        &[
            "requests",
            "record-sent",
            &request_id.to_string(),
            "--to",
            "   ",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "--to is required\n");

    let output = run(
        dir.path(),
        &["requests", "record-sent", "abc", "--to", "a@b.example"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "invalid request ID \"abc\"\n");

    let output = run(dir.path(), &["requests", "record-sent"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "accepts 1 arg(s), received 0\n");

    let opened = store(dir.path());
    assert_eq!(
        request_row(&opened, request_id)["current_status"],
        json!("PLANNED")
    );
    assert_eq!(
        opened
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM request_events WHERE event_type = 'SENT'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0,
        "no refused call appends a SENT event"
    );
}

#[test]
fn a_request_that_already_moved_past_the_send_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let request_id = planned_request(dir.path());
    let args = [
        "requests",
        "record-sent",
        &request_id.to_string(),
        "--to",
        "consumeradvo@acxiom.com",
    ];
    let first = run(dir.path(), &args);
    assert!(first.status.success(), "{}", stderr(&first));

    let second = run(dir.path(), &args);
    assert_eq!(second.status.code(), Some(1));
    assert_eq!(
        stderr(&second),
        "request 1 is AWAITING_ACK: SENT can only be recorded for PLANNED or SEND_FAILED requests\n"
    );
    let opened = store(dir.path());
    assert_eq!(
        opened
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM request_events WHERE event_type = 'SENT'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}

#[test]
fn an_unknown_output_format_is_refused_before_the_store_is_touched() {
    let dir = tempfile::tempdir().unwrap();
    let request_id = planned_request(dir.path());
    let output = run(
        dir.path(),
        &[
            "requests",
            "record-sent",
            &request_id.to_string(),
            "--to",
            "consumeradvo@acxiom.com",
            "--output",
            "yaml",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "invalid output format \"yaml\": use text or json\n"
    );
    assert_eq!(
        request_row(&store(dir.path()), request_id)["current_status"],
        json!("PLANNED")
    );
}
