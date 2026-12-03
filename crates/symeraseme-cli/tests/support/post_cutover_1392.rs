//! Narrow expected-value transforms for the post-cutover contract change #1392
//! (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. A replay applies exactly one named
//! transform per changed field and nothing else: no sorting, no trimming, no
//! broad normalization. Each transform asserts that its recorded anchor occurs
//! exactly once, so a drifting fixture fails loudly instead of silently
//! rewriting the wrong row.
#![allow(dead_code)] // Each including test target uses a subset.

/// `plan_create`'s recorded MCP entry, from its description up to the first
/// property key. `"campaign_id"` alone is not unique (three tools start with it),
/// so the description anchors the entry.
pub const FROZEN_PLAN_CREATE: &str = r#""description":"Create a removal campaign plan selecting brokers by jurisdiction and law.","inputSchema":{"properties":{"campaign_id""#;

/// The same entry with #1392's two changes, and nothing else: the description
/// names the explicit selection and `broker_ids` joins the properties. Keys are
/// sorted, so `broker_ids` precedes `campaign_id`.
pub const CURRENT_PLAN_CREATE: &str = r#""description":"Create a removal campaign plan selecting brokers by jurisdiction and law, or plan exactly the brokers named in broker_ids.","inputSchema":{"properties":{"broker_ids":{"description":"Plan exactly these broker ids, in this order. An unknown id is an error; the metadata filters and max_brokers do not apply.","items":{"type":"string"},"type":"array"},"campaign_id""#;

/// Rewrites exactly the recorded `plan_create` entry of a recorded `tools/list`
/// response; every other byte is kept.
pub fn plan_create_broker_selection(recorded: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(recorded).expect("recorded tools/list is UTF-8");
    assert_eq!(
        text.matches(FROZEN_PLAN_CREATE).count(),
        1,
        "the recorded tools/list must carry the plan_create entry once"
    );
    text.replace(FROZEN_PLAN_CREATE, CURRENT_PLAN_CREATE)
        .into_bytes()
}

/// The recorded `plan create --help` flag block: `--campaign` is the first row
/// and the label column is as wide as cobra made it for the recorded labels.
const RECORDED_PLAN_CREATE_FLAGS: &str = "      --campaign string       campaign identifier\n";

/// The same block with the added repeatable `--broker` row (#1392); cobra sorts
/// flags by name, so `--broker` precedes `--campaign`.
const CURRENT_PLAN_CREATE_FLAGS: &str = "      --broker string         plan exactly this broker id (repeatable)\n      --campaign string       campaign identifier\n";

/// Inserts exactly the new `--broker` row into recorded `plan create --help`.
pub fn plan_create_help_with_broker(recorded: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(recorded).expect("recorded help is UTF-8");
    assert_eq!(
        text.matches(RECORDED_PLAN_CREATE_FLAGS).count(),
        1,
        "the recorded plan create help must carry the --campaign row once"
    );
    text.replace(RECORDED_PLAN_CREATE_FLAGS, CURRENT_PLAN_CREATE_FLAGS)
        .into_bytes()
}

/// The recorded `requests --help` command list: one description-less row.
const RECORDED_REQUESTS_COMMANDS: &str = "Available Commands:\n  list        \n";

/// The same list with the added `record-sent` row (#1392); cobra lists
/// subcommands alphabetically, so it follows `list`.
const CURRENT_REQUESTS_COMMANDS: &str =
    "Available Commands:\n  list        \n  record-sent Record a request sent outside EraseMe\n";

/// Inserts exactly the new `record-sent` row into recorded `requests --help`.
pub fn requests_help_with_record_sent(recorded: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(recorded).expect("recorded help is UTF-8");
    assert_eq!(
        text.matches(RECORDED_REQUESTS_COMMANDS).count(),
        1,
        "the recorded requests help must carry the single list row once"
    );
    text.replace(RECORDED_REQUESTS_COMMANDS, CURRENT_REQUESTS_COMMANDS)
        .into_bytes()
}

#[test]
fn transforms_are_narrow() {
    let recorded = format!(
        "{{\"result\":{{\"tools\":[{{{FROZEN_PLAN_CREATE}:\
         {{\"description\":\"Campaign identifier\",\"type\":\"string\"}}}}}}]}}}}"
    );
    let expected = format!(
        "{{\"result\":{{\"tools\":[{{{CURRENT_PLAN_CREATE}:\
         {{\"description\":\"Campaign identifier\",\"type\":\"string\"}}}}}}]}}}}"
    );
    assert_eq!(
        plan_create_broker_selection(recorded.as_bytes()),
        expected.into_bytes()
    );
    // Only the two named fields move: the neighbouring `campaign_id` property
    // and every other tool byte stay as recorded.
    let transformed = plan_create_broker_selection(recorded.as_bytes());
    let transformed = std::str::from_utf8(&transformed).expect("UTF-8");
    assert!(transformed.contains(r#"{"description":"Campaign identifier","type":"string"}"#));

    let help = "Flags:\n      --campaign string       campaign identifier\n      --max int               maximum brokers (default 30)\n";
    assert_eq!(
        plan_create_help_with_broker(help.as_bytes()),
        b"Flags:\n      --broker string         plan exactly this broker id (repeatable)\n      --campaign string       campaign identifier\n      --max int               maximum brokers (default 30)\n"
    );

    let requests = "Available Commands:\n  list        \n\nFlags:\n";
    assert_eq!(
        requests_help_with_record_sent(requests.as_bytes()),
        b"Available Commands:\n  list        \n  record-sent Record a request sent outside EraseMe\n\nFlags:\n"
    );
}
