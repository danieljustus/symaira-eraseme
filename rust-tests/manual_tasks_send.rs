//! Narrow, explicit override for the post-cutover addition #1375
//! (`manual_tasks_send`, see `docs/rust-port-contract-matrix.md`).
//!
//! The recorded Go `tools/list` response stays untouched history. Tests derive
//! the current expectation by inserting exactly the new tool entry directly
//! after the recorded `manual_tasks_complete` entry, pinned here independently
//! of `internal/mcp/tools.json`.

#![allow(dead_code)]

/// `manual_tasks_complete` as recorded (sorted keys, compact).
pub const FROZEN_COMPLETE_TOOL: &str = r#"{"description":"Mark a manual task as completed.","inputSchema":{"properties":{"notes":{"default":"","description":"Completion notes","type":"string"},"task_id":{"description":"Manual task ID","type":"integer"}},"required":["task_id"],"type":"object"},"name":"manual_tasks_complete"}"#;

/// `manual_tasks_send` since #1375.
pub const SEND_TOOL: &str = r#"{"description":"Send the reminder of a pending reminder_due task by email as a reply to the original request, then complete the task. Needs a mail account (symeraseme mail-account) or SYMERASEME_SMTP_* and, unless dry_run, a consent token from grant execute.","inputSchema":{"properties":{"consent_file":{"description":"Path to consent token file","type":"string"},"consent_token":{"description":"Consent token value for destructive operations","type":"string"},"dry_run":{"default":false,"description":"Return the reminder without sending","type":"boolean"},"task_id":{"description":"Manual task ID","type":"integer"}},"required":["task_id"],"type":"object"},"name":"manual_tasks_send"}"#;

/// The recorded `tools/list` response with the one added tool inserted.
pub fn with_manual_tasks_send_tool(frozen: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(frozen).expect("recorded tools/list is UTF-8");
    assert_eq!(
        text.matches(FROZEN_COMPLETE_TOOL).count(),
        1,
        "the recorded tools/list must carry manual_tasks_complete exactly once"
    );
    text.replace(
        FROZEN_COMPLETE_TOOL,
        &format!("{FROZEN_COMPLETE_TOOL},{SEND_TOOL}"),
    )
    .into_bytes()
}

/// The recorded `manual-tasks --help` with the `send` row inserted between
/// the recorded (description-less) `list` and `show` rows.
pub fn manual_tasks_help_with_send(recorded: &[u8]) -> Vec<u8> {
    const RECORDED: &str = "  list        \n  show        \n";
    const CURRENT: &str =
        "  list        \n  send        Send the reminder of a reminder_due task\n  show        \n";
    let text = std::str::from_utf8(recorded).expect("recorded help is UTF-8");
    assert_eq!(
        text.matches(RECORDED).count(),
        1,
        "the recorded manual-tasks help must carry the list and show rows once"
    );
    text.replace(RECORDED, CURRENT).into_bytes()
}
