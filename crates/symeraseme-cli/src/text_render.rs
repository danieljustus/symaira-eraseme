//! Text-mode rendering of read-only command results (post-cutover contract
//! change #1302, see `docs/rust-port-contract-matrix.md`).
//!
//! The retired Go CLI printed only `success` in text mode and kept the payload
//! for `--output json`. These pure functions turn the same payload into
//! readable lines; the JSON bytes are never touched.

use serde_json::Value;
use symeraseme_core::timeutil;
use symeraseme_core::triage_contract::ClassificationResult;
use time::OffsetDateTime;

/// `manual-tasks`, `poll-inbox`: the tool already carries a human `message`.
pub fn message(result: &Value) -> String {
    result
        .get("message")
        .and_then(Value::as_str)
        .map_or_else(|| "success".to_owned(), str::to_owned)
}

/// `grant`: the new token alone, so `--consent "$(symeraseme grant execute)"`
/// works, the stored tokens, or how many were revoked.
pub fn grant(result: &Value) -> String {
    if result.get("token").is_some() {
        return text(result, "token").to_owned();
    }
    if result.get("revoked").is_some() {
        return format!("revoked {} consent token(s)", number(result, "revoked"));
    }
    let Some(tokens) = result.get("tokens") else {
        return message(result);
    };
    let mut out = format!("Consent tokens: {}", number(result, "count"));
    for token in tokens.as_array().into_iter().flatten() {
        let expires = OffsetDateTime::from_unix_timestamp(number(token, "expires_at"))
            .map_or_else(|_| "-".to_owned(), timeutil::format_rfc3339_nano);
        out.push_str(&format!(
            "\n  {} for {}, expires {expires}",
            text(token, "token"),
            text(token, "command"),
        ));
    }
    out
}

/// `classify-reply`: what the reply means. The summary is model text about a
/// stranger's mail, so it gets one line without control characters.
pub fn classification(request_id: i64, result: &ClassificationResult) -> String {
    let mut out = format!(
        "request #{request_id}: {} (confidence {:.2}{})",
        result.classification,
        result.confidence,
        if result.needs_human_review {
            ", check by hand"
        } else {
            ""
        }
    );
    let line = |text: &str| text.replace(char::is_control, " ");
    let summary = line(&String::from_utf8_lossy(result.summary.as_bytes()));
    if !summary.is_empty() {
        out.push_str(&format!("\n  {summary}"));
    }
    for (name, value) in &result.extracted_fields {
        out.push_str(&format!("\n  {}: {value}", line(name)));
    }
    out
}

/// `generate-rebuttal`: the letter alone, ready to copy or to save.
pub fn letter(result: &Value) -> String {
    text(result, "rebuttal_body").trim_end().to_owned()
}

/// `manual-tasks send` (#1375): what was sent, or the full reminder of a dry
/// run so it can be reviewed before sending.
pub fn reminder(result: &Value) -> String {
    let heading = format!(
        "Reminder #{} for request #{} ({})",
        number(result, "reminder_number"),
        number(result, "request_id"),
        text(result, "broker_id")
    );
    if result.get("sent").and_then(Value::as_bool) == Some(true) {
        return format!(
            "{heading} sent to {} as {}; task #{} completed",
            text(result, "to"),
            text(result, "message_id"),
            number(result, "task_id")
        );
    }
    format!(
        "{heading}, not sent (dry run)\nTo: {}\nIn-Reply-To: {}\nSubject: {}\n\n{}",
        text(result, "to"),
        or_dash(text(result, "in_reply_to")),
        text(result, "subject"),
        text(result, "body").trim_end()
    )
}

/// The `error` of a tool result that reports `success: false`.
///
/// Tools such as `manual_tasks_show` answer a missing task with a payload, not
/// a transport error; text mode shows that error instead of `success`.
pub fn failure(result: &Value) -> Option<String> {
    if result.get("success").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    result
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// `generate-report` (#1366): the written path and format when `--output`
/// named a file, otherwise the report itself. Returns the complete stdout,
/// ending in exactly one newline.
pub fn generated_report(result: &Value) -> String {
    if let Some(path) = result.get("output_file").and_then(Value::as_str) {
        return format!("wrote {path} ({})\n", text(result, "format"));
    }
    let report = text(result, "report");
    if report.ends_with('\n') {
        report.to_owned()
    } else {
        format!("{report}\n")
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn or_dash(value: &str) -> &str {
    if value.is_empty() { "-" } else { value }
}

/// `requests list`: a count line, then one line per request.
pub fn requests_list(result: &Value) -> String {
    let rows = result
        .get("requests")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut out = format!(
        "Requests: {} of {} (page {}, {} per page)",
        rows.len(),
        number(result, "total"),
        number(result, "page"),
        number(result, "page_size"),
    );
    if rows.is_empty() {
        out.push_str("\nNo requests found.");
    }
    for row in rows {
        out.push_str(&format!(
            "\n  #{} [{}] {} via {} campaign={} created={} deadline={}",
            number(row, "id"),
            text(row, "current_status"),
            text(row, "broker_id"),
            text(row, "channel"),
            or_dash(text(row, "campaign_id")),
            text(row, "created_at"),
            or_dash(text(row, "deadline_at")),
        ));
    }
    out
}

/// `events show`: the event list, or null when the request has no events.
pub fn events(result: &Value) -> String {
    let events = result.as_array().map_or(&[][..], Vec::as_slice);
    if events.is_empty() {
        return "No events found.".to_owned();
    }
    let mut out = format!("Events ({}):", events.len());
    for event in events {
        out.push_str(&format!(
            "\n  #{} {} {} ({})",
            number(event, "ID"),
            text(event, "OccurredAt"),
            text(event, "EventType"),
            text(event, "Source"),
        ));
    }
    out
}

/// Whole days that have passed since an overdue marker, measured from the
/// result's `as_of`.
///
/// `days_from_now` stays the Go-compatible floor, so a marker 13 days and
/// 10 minutes ago carries -14 (#1367). Without parseable timestamps the wire
/// value is used as before.
fn days_overdue(as_of: &str, entry: &Value) -> i64 {
    let parse = symeraseme_core::timeutil::parse;
    match (parse(as_of), parse(text(entry, "marker_at"))) {
        (Ok(now), Ok(at)) if at <= now => (now - at).whole_days(),
        _ => -number(entry, "days_from_now"),
    }
}

/// `calendar`: a header with the totals, then the entries grouped by week.
pub fn calendar(result: &Value) -> String {
    let totals = result.get("totals").unwrap_or(&Value::Null);
    let scope = result
        .get("scope")
        .map_or("all", |scope| text(scope, "campaign_id"));
    let mut out = format!(
        "Calendar for {scope}: {} entries, {} overdue, next {} weeks (until {})",
        number(totals, "entries"),
        number(totals, "overdue"),
        number(result, "horizon_weeks"),
        text(result, "horizon_until"),
    );
    let weeks = result
        .get("weeks")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    if weeks.is_empty() {
        out.push_str("\nNo unresolved actions in this period.");
    }
    for week in weeks {
        out.push_str(&format!("\n{}", text(week, "week")));
        let entries = week
            .get("entries")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for entry in entries {
            let when = if entry.get("overdue").and_then(Value::as_bool) == Some(true) {
                match days_overdue(text(result, "as_of"), entry) {
                    0 => "overdue today".to_owned(),
                    1 => "1 day overdue".to_owned(),
                    days => format!("{days} days overdue"),
                }
            } else {
                match number(entry, "days_from_now") {
                    0 => "today".to_owned(),
                    1 => "in 1 day".to_owned(),
                    days => format!("in {days} days"),
                }
            };
            out.push_str(&format!(
                "\n  #{} {} [{}] {} {} ({when})",
                number(entry, "request_id"),
                text(entry, "broker_id"),
                text(entry, "current_status"),
                text(entry, "marker"),
                text(entry, "marker_at"),
            ));
        }
    }
    out
}

/// `dashboard`: the request counters on one line plus the campaign count.
pub fn dashboard(result: &Value) -> String {
    let campaigns = result
        .get("campaigns")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    format!(
        "Dashboard: {} requests (planned {}, sent {}, awaiting ack {}, awaiting response {}, confirmed {}, rejected {}, overdue {})\nCampaigns: {campaigns}",
        number(result, "total_requests"),
        number(result, "planned"),
        number(result, "sent"),
        number(result, "awaiting_ack"),
        number(result, "awaiting_response"),
        number(result, "confirmed"),
        number(result, "rejected"),
        number(result, "overdue"),
    )
}

/// `plan execute`: how many requests of the batch succeeded, then one line per
/// failed request. Each request's own `success` decides; a captured failure is
/// never counted as executed.
pub fn plan_execute(result: &Value, dry_run: bool) -> String {
    let results = result
        .get("results")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let failed = results
        .iter()
        .filter(|entry| entry.get("success").and_then(Value::as_bool) != Some(true))
        .collect::<Vec<_>>();
    let succeeded = results.len() - failed.len();
    let mut out = if dry_run {
        format!(
            "dry run: {succeeded} of {} request(s) ready to send",
            results.len()
        )
    } else {
        format!("executed {succeeded} of {} request(s)", results.len())
    };
    if !failed.is_empty() {
        out.push_str(&format!(", {} failed", failed.len()));
    }
    for entry in failed {
        out.push_str(&format!(
            "\n  #{}: {}",
            number(entry, "request_id"),
            text(entry, "error")
        ));
    }
    out
}

/// `schedule status`: the platform, then one line per scheduler unit.
pub fn schedule_status(result: &Value) -> String {
    let mut out = format!("Scheduler platform: {}", text(result, "Platform"));
    let entries = result
        .get("Entries")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    for entry in entries {
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool) == Some(true);
        out.push_str(&format!(
            "\n  {}: {}, {}{} ({})",
            text(entry, "Label"),
            if flag("Installed") {
                "installed"
            } else {
                "not installed"
            },
            if flag("Active") { "active" } else { "inactive" },
            if flag("Legacy") { ", legacy" } else { "" },
            text(entry, "Path"),
        ));
        let error = text(entry, "Error");
        if !error.is_empty() {
            out.push_str(&format!(" - {error}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use symeraseme_core::triage_contract::parse_classification_response;

    #[test]
    fn a_classification_stays_on_its_lines() {
        let answer = r#"{"classification":"verification","confidence":0.95,
            "summary":"Wants\u001b[2J\nproof","extracted_fields":{"case":"A-7"}}"#;
        assert_eq!(
            classification(2, &parse_classification_response(answer)),
            "request #2: verification (confidence 0.95)\n  Wants [2J proof\n  case: \"A-7\""
        );
    }

    #[test]
    fn plan_execute_counts_only_successful_requests() {
        let ready = json!({"batch_size": 1, "results": [
            {"request_id": 1, "success": true, "dry_run": true, "to": "privacy@example.test"},
        ]});
        assert_eq!(
            plan_execute(&ready, true),
            "dry run: 1 of 1 request(s) ready to send"
        );
        let mixed = json!({"batch_size": 2, "results": [
            {"request_id": 3, "success": true},
            {"request_id": 4, "success": false, "error": "smtp: connection refused"},
        ]});
        assert_eq!(
            plan_execute(&mixed, false),
            "executed 1 of 2 request(s), 1 failed\n  #4: smtp: connection refused"
        );
        let empty = json!({"batch_size": 0, "results": []});
        assert_eq!(plan_execute(&empty, false), "executed 0 of 0 request(s)");
    }

    #[test]
    fn requests_list_prints_counts_and_one_line_per_request() {
        let result = json!({
            "page": 1, "page_size": 100, "total": 2,
            "requests": [
                {"id": 7, "broker_id": "acme", "channel": "email", "campaign_id": "pop",
                 "created_at": "2026-01-02T03:04:05Z", "current_status": "SENT",
                 "deadline_at": "2026-02-01T00:00:00Z"},
                {"id": 8, "broker_id": "beta", "channel": "web_form", "campaign_id": "",
                 "created_at": "2026-01-03T00:00:00Z", "current_status": "PLANNED",
                 "deadline_at": null},
            ],
        });
        assert_eq!(
            requests_list(&result),
            "Requests: 2 of 2 (page 1, 100 per page)\n  #7 [SENT] acme via email campaign=pop created=2026-01-02T03:04:05Z deadline=2026-02-01T00:00:00Z\n  #8 [PLANNED] beta via web_form campaign=- created=2026-01-03T00:00:00Z deadline=-"
        );
        let empty = json!({"page": 1, "page_size": 100, "total": 0, "requests": null});
        assert_eq!(
            requests_list(&empty),
            "Requests: 0 of 0 (page 1, 100 per page)\nNo requests found."
        );
    }

    #[test]
    fn events_render_the_list_or_report_none() {
        let list = json!([
            {"ID": 1, "RequestID": 1, "OccurredAt": "2026-08-07T08:59:00Z", "EventType": "PLANNED", "Source": "system"},
            {"ID": 2, "RequestID": 1, "OccurredAt": "2026-08-07T09:00:00Z", "EventType": "SENT", "Source": "user"},
        ]);
        assert_eq!(
            events(&list),
            "Events (2):\n  #1 2026-08-07T08:59:00Z PLANNED (system)\n  #2 2026-08-07T09:00:00Z SENT (user)"
        );
        assert_eq!(events(&Value::Null), "No events found.");
    }

    #[test]
    fn calendar_groups_entries_by_week_and_marks_overdue() {
        let result = json!({
            "horizon_weeks": 4, "horizon_until": "2026-03-01T00:00:00Z",
            "scope": {"campaign_id": "all"},
            "totals": {"entries": 2, "overdue": 1, "weeks_with_actions": 1},
            "weeks": [{"week": "2026-W06", "entries": [
                {"request_id": 3, "broker_id": "acme", "current_status": "SENT",
                 "marker": "deadline", "marker_at": "2026-02-02T00:00:00Z",
                 "days_from_now": -2, "overdue": true},
                {"request_id": 4, "broker_id": "beta", "current_status": "SENT",
                 "marker": "next_action", "marker_at": "2026-02-09T00:00:00Z",
                 "days_from_now": 5, "overdue": false},
            ]}],
        });
        assert_eq!(
            calendar(&result),
            "Calendar for all: 2 entries, 1 overdue, next 4 weeks (until 2026-03-01T00:00:00Z)\n2026-W06\n  #3 acme [SENT] deadline 2026-02-02T00:00:00Z (2 days overdue)\n  #4 beta [SENT] next_action 2026-02-09T00:00:00Z (in 5 days)"
        );
        let empty = json!({"horizon_weeks": 4, "horizon_until": "u", "scope": {"campaign_id": "all"},
            "totals": {"entries": 0, "overdue": 0}, "weeks": []});
        assert!(calendar(&empty).ends_with("\nNo unresolved actions in this period."));
    }

    #[test]
    fn calendar_counts_elapsed_whole_days_for_overdue_markers() {
        // `days_from_now` is the floored wire value: -14 for 13 days and
        // 10 minutes ago. The text counts the whole days that have passed.
        let entry = |id: i64, at: &str, days: i64, overdue: bool| {
            json!({"request_id": id, "broker_id": "b", "current_status": "SENT",
                   "marker": "deadline", "marker_at": at, "days_from_now": days,
                   "overdue": overdue})
        };
        let result = json!({
            "as_of": "2026-11-28T01:55:00+00:00",
            "horizon_weeks": 4, "horizon_until": "u", "scope": {"campaign_id": "all"},
            "totals": {"entries": 5, "overdue": 3},
            "weeks": [{"week": "2026-W46", "entries": [
                entry(1, "2026-11-15 01:45:00", -14, true),
                entry(2, "2026-11-26T01:55:00Z", -2, true),
                entry(3, "2026-11-28 01:45:00", -1, true),
                entry(4, "2026-11-28T12:00:00Z", 0, false),
                entry(5, "2026-11-29T12:00:00Z", 1, false),
            ]}],
        });
        let text = calendar(&result);
        for expected in [
            "#1 b [SENT] deadline 2026-11-15 01:45:00 (13 days overdue)",
            "#2 b [SENT] deadline 2026-11-26T01:55:00Z (2 days overdue)",
            "#3 b [SENT] deadline 2026-11-28 01:45:00 (overdue today)",
            "#4 b [SENT] deadline 2026-11-28T12:00:00Z (today)",
            "#5 b [SENT] deadline 2026-11-29T12:00:00Z (in 1 day)",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in\n{text}");
        }
    }

    #[test]
    fn generated_report_prints_the_report_or_names_the_file() {
        let inline = json!({"success": true, "report": "a,b\n1,2\n", "format": "csv"});
        assert_eq!(generated_report(&inline), "a,b\n1,2\n");
        let unterminated = json!({"success": true, "report": "{}", "format": "json"});
        assert_eq!(generated_report(&unterminated), "{}\n");
        let written = json!({"success": true, "output_file": "/tmp/r.csv",
                             "size_bytes": 8, "format": "csv"});
        assert_eq!(generated_report(&written), "wrote /tmp/r.csv (csv)\n");
    }

    #[test]
    fn schedule_status_lists_every_unit() {
        let result = json!({"Platform": "launchd", "Entries": [
            {"Label": "symeraseme-tick", "Installed": true, "Active": true,
             "Path": "/a/tick.plist", "Legacy": false, "Error": ""},
            {"Label": "symeraseme-poll", "Installed": false, "Active": false,
             "Path": "/a/poll.plist", "Legacy": true, "Error": "launchctl failed"},
        ]});
        assert_eq!(
            schedule_status(&result),
            "Scheduler platform: launchd\n  symeraseme-tick: installed, active (/a/tick.plist)\n  symeraseme-poll: not installed, inactive, legacy (/a/poll.plist) - launchctl failed"
        );
    }

    #[test]
    fn message_and_failure_read_the_tool_payload() {
        assert_eq!(
            message(&json!({"message": "Manual tasks (1):"})),
            "Manual tasks (1):"
        );
        assert_eq!(message(&json!({"success": true})), "success");
        assert_eq!(
            failure(&json!({"success": false, "error": "not found"})),
            Some("not found".to_owned())
        );
        assert_eq!(failure(&json!({"success": true, "error": "x"})), None);
    }

    #[test]
    fn dashboard_summarises_counters() {
        let result = json!({"total_requests": 5, "planned": 1, "sent": 2, "awaiting_ack": 1,
            "awaiting_response": 0, "confirmed": 1, "rejected": 0, "overdue": 1,
            "campaigns": [{}, {}]});
        assert_eq!(
            dashboard(&result),
            "Dashboard: 5 requests (planned 1, sent 2, awaiting ack 1, awaiting response 0, confirmed 1, rejected 0, overdue 1)\nCampaigns: 2"
        );
    }
}
