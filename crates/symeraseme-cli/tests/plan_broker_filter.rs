//! `plan create --broker` (#1392): the CLI half of planning exactly the
//! brokers a person names.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn run(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(args)
        .env_clear()
        .env("HOME", data_dir)
        .env("SYMERASEME_DATA_DIR", data_dir)
        .output()
        .expect("run symeraseme")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn broker_ids(output: &Output) -> Vec<String> {
    let json: Value = serde_json::from_slice(&output.stdout).expect("plan JSON");
    json["requests"]
        .as_array()
        .expect("requests array")
        .iter()
        .map(|request| request["broker_id"].as_str().expect("broker id").to_owned())
        .collect()
}

#[test]
fn repeated_broker_flags_plan_exactly_those_brokers() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "explicit",
            "--broker",
            "acxiom-us",
            "--broker",
            "redfin-us",
            "--output",
            "json",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(broker_ids(&output), ["acxiom-us", "redfin-us"]);
    let json: Value = serde_json::from_slice(&output.stdout).expect("plan JSON");
    assert_eq!(json["total_brokers"], 2);
    assert_eq!(json["matched"], 2);
    assert_eq!(json["planned"], 2);

    // The requests are readable through the sibling command.
    let show = run(
        dir.path(),
        &["plan", "show", "--campaign", "explicit", "--output", "json"],
    );
    assert!(show.status.success(), "{}", stderr(&show));
    assert_eq!(broker_ids(&show), ["acxiom-us", "redfin-us"]);
}

#[test]
fn the_metadata_filters_and_the_cap_do_not_drop_a_named_broker() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "named",
            // redfin-us is US/CCPA/marketing; none of these filters match it.
            "--broker",
            "redfin-us",
            "--jurisdiction",
            "GDPR",
            "--law",
            "GDPR",
            "--priority",
            "high",
            "--category",
            "people-search",
            "--max",
            "1",
            "--output",
            "json",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(broker_ids(&output), ["redfin-us"]);
}

#[test]
fn an_unknown_broker_id_fails_with_a_clear_message() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "unknown",
            "--broker",
            "not-a-broker",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "campaign: unknown broker \"not-a-broker\"\n"
    );

    let show = run(
        dir.path(),
        &["plan", "show", "--campaign", "unknown", "--output", "json"],
    );
    assert!(show.status.success(), "{}", stderr(&show));
    let json: Value = serde_json::from_slice(&show.stdout).expect("plan JSON");
    assert_eq!(json["total"], 0, "nothing was planned: {json}");
}

#[test]
fn repeating_a_broker_plans_it_once_and_replanning_skips_it() {
    let dir = tempfile::tempdir().unwrap();
    let first = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "repeat",
            "--broker",
            "acxiom-us",
            "--broker",
            "acxiom-us",
            "--output",
            "json",
        ],
    );
    assert!(first.status.success(), "{}", stderr(&first));
    assert_eq!(broker_ids(&first), ["acxiom-us"]);
    let json: Value = serde_json::from_slice(&first.stdout).expect("plan JSON");
    assert_eq!(json["total_brokers"], 1);

    let second = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "repeat",
            "--broker",
            "acxiom-us",
            "--broker",
            "redfin-us",
            "--output",
            "json",
        ],
    );
    assert!(second.status.success(), "{}", stderr(&second));
    assert_eq!(broker_ids(&second), ["redfin-us"]);
    let json: Value = serde_json::from_slice(&second.stdout).expect("plan JSON");
    assert_eq!(json["skipped"], 1);
}

#[test]
fn the_text_form_reports_the_planned_count() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(
        dir.path(),
        &[
            "plan",
            "create",
            "--campaign",
            "text",
            "--broker",
            "acxiom-us",
            "--broker",
            "redfin-us",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "planned 2 request(s) for campaign text\n"
    );
}
