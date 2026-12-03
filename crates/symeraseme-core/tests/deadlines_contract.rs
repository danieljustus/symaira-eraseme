use serde::Deserialize;
use serde_json::Value;
use symeraseme_core::{deadlines::actions_for_candidate, storage::TickCandidate};
use time::OffsetDateTime;

#[derive(Deserialize)]
struct GoldenTick {
    now: String,
    actions: Vec<Value>,
}

fn at(value: &str) -> OffsetDateTime {
    symeraseme_core::timeutil::parse_timestamp(value).expect("valid fixture timestamp")
}

#[allow(clippy::too_many_arguments)]
fn candidate(
    id: i64,
    broker_id: &str,
    status: &str,
    jurisdiction: &str,
    sent_at: &str,
    deadline_at: &str,
    resolved_at: &str,
    reminders_sent: i64,
    escalation_level: i64,
) -> TickCandidate {
    TickCandidate {
        id,
        broker_id: broker_id.into(),
        campaign_id: "golden-tick".into(),
        jurisdiction: jurisdiction.into(),
        current_status: status.into(),
        sent_at: sent_at.into(),
        deadline_at: deadline_at.into(),
        next_action_at: String::new(),
        acknowledged_at: String::new(),
        resolved_at: resolved_at.into(),
        reminders_sent,
        escalation_level,
        last_event_at: String::new(),
    }
}

#[test]
fn golden_tick_policy_matches_the_go_fixture() {
    let fixture: GoldenTick = serde_json::from_str(include_str!(
        "../../../tests/fixtures/event-store/golden-tick.json"
    ))
    .expect("golden tick fixture");
    let now = at(&fixture.now);
    let candidates = [
        candidate(
            1,
            "broker-a",
            "AWAITING_ACK",
            "GDPR",
            "2026-08-06T10:00:00+00:00",
            "",
            "",
            1,
            0,
        ),
        candidate(
            2,
            "broker-b",
            "AWAITING_RESPONSE",
            "GDPR",
            "2026-07-18T10:00:00+00:00",
            "2026-08-17T10:00:00+00:00",
            "",
            0,
            0,
        ),
        candidate(
            4,
            "broker-d",
            "CONFIRMED",
            "GDPR",
            "2026-05-19T10:00:00+00:00",
            "",
            "2026-05-21T10:00:00+00:00",
            0,
            0,
        ),
        candidate(
            3,
            "broker-c",
            "OVERDUE",
            "GDPR",
            "2026-07-08T10:00:00+00:00",
            "2026-08-07T10:00:00+00:00",
            "",
            0,
            1,
        ),
    ];
    let actual: Vec<Value> = candidates
        .iter()
        .flat_map(|request| actions_for_candidate(request, now, false))
        .map(|action| serde_json::to_value(action).expect("serializable action"))
        .collect();

    assert_eq!(actual, fixture.actions);
}

#[test]
fn policy_preserves_go_fallbacks_and_dry_run() {
    let now = at("2026-08-27T10:00:00+00:00");
    let request = candidate(
        7,
        "broker-ccpa",
        "AWAITING_RESPONSE",
        "CCPA",
        "2026-07-13T10:00:00+00:00",
        "",
        "",
        0,
        0,
    );
    let action = actions_for_candidate(&request, now, true)
        .pop()
        .expect("CCPA deadline is due");
    assert_eq!(action.event_type, "DEADLINE_REACHED");
    assert_eq!(action.payload["deadline_days"], 45);
    assert_eq!(action.payload["deadline_at"], "2026-08-27T10:00:00+00:00");
    assert!(action.dry_run);
}

#[test]
fn action_json_uses_the_go_field_order() {
    let now = at("2026-08-27T10:00:00+00:00");
    let request = candidate(
        1,
        "broker-a",
        "AWAITING_ACK",
        "GDPR",
        "2026-08-06T10:00:00+00:00",
        "",
        "",
        1,
        0,
    );
    let action = actions_for_candidate(&request, now, false)
        .pop()
        .expect("reminder is due");
    let encoded = serde_json::to_string(&action).expect("serializable action");
    assert_eq!(
        encoded,
        r#"{"request_id":1,"broker_id":"broker-a","campaign_id":"golden-tick","current_status":"AWAITING_ACK","action_type":"send_reminder","event_type":"REMINDER_SENT","description":"Send reminder #2 (21d since sent)","payload":{"count":2,"days_since_sent":21},"dry_run":false}"#
    );
}

#[test]
fn reminder_counter_matches_go_i64_wrapping() {
    let now = at("2026-08-27T10:00:00+00:00");
    let cases = [
        (
            9,
            -1,
            "2026-08-20T10:00:00+00:00",
            0,
            "Send reminder #0 (7d since sent)",
        ),
        (
            10,
            61,
            "2026-08-20T10:00:00+00:00",
            62,
            "Send reminder #62 (7d since sent)",
        ),
        (
            11,
            1,
            "2026-08-13T10:00:00+00:00",
            2,
            "Send reminder #2 (14d since sent)",
        ),
        (
            12,
            64,
            "2026-08-20T10:00:00+00:00",
            65,
            "Send reminder #65 (7d since sent)",
        ),
        (
            13,
            i64::MAX,
            "2026-08-20T10:00:00+00:00",
            i64::MIN,
            "Send reminder #-9223372036854775808 (7d since sent)",
        ),
    ];
    for (id, reminders_sent, sent_at, expected_count, expected_description) in cases {
        let request = candidate(
            id,
            "broker-counter",
            "AWAITING_ACK",
            "GDPR",
            sent_at,
            "",
            "",
            reminders_sent,
            0,
        );
        let action = actions_for_candidate(&request, now, false)
            .pop()
            .expect("Go wrapping makes this reminder due");
        assert_eq!(action.payload["count"].as_i64(), Some(expected_count));
        assert_eq!(action.description, expected_description);
    }
}

#[test]
fn boundary_contract_table_covers_each_tick_action() {
    struct Boundary {
        name: &'static str,
        request: TickCandidate,
        dry_run: bool,
        event_type: Option<&'static str>,
    }

    let now = at("2026-08-27T10:00:00+00:00");
    let rows = [
        Boundary {
            name: "reminder-7",
            request: candidate(
                20,
                "broker-reminder",
                "AWAITING_ACK",
                "GDPR",
                "2026-08-20T10:00:00+00:00",
                "",
                "",
                0,
                0,
            ),
            dry_run: true,
            event_type: Some("REMINDER_SENT"),
        },
        Boundary {
            name: "reminder-14",
            request: candidate(
                21,
                "broker-reminder",
                "AWAITING_ACK",
                "GDPR",
                "2026-08-13T10:00:00+00:00",
                "",
                "",
                1,
                0,
            ),
            dry_run: false,
            event_type: Some("REMINDER_SENT"),
        },
        Boundary {
            name: "deadline-30",
            request: candidate(
                22,
                "broker-gdpr",
                "AWAITING_RESPONSE",
                "GDPR",
                "2026-07-28T10:00:00+00:00",
                "",
                "",
                0,
                0,
            ),
            dry_run: true,
            event_type: Some("DEADLINE_REACHED"),
        },
        Boundary {
            name: "deadline-45",
            request: candidate(
                23,
                "broker-ccpa",
                "AWAITING_RESPONSE",
                "CCPA",
                "2026-07-13T10:00:00+00:00",
                "",
                "",
                0,
                0,
            ),
            dry_run: false,
            event_type: Some("DEADLINE_REACHED"),
        },
        Boundary {
            name: "deadline-invalid-explicit-fallback",
            request: candidate(
                24,
                "broker-fallback",
                "AWAITING_RESPONSE",
                "GDPR",
                "2026-07-28T10:00:00+00:00",
                "not-a-timestamp",
                "",
                0,
                0,
            ),
            dry_run: false,
            event_type: Some("DEADLINE_REACHED"),
        },
        Boundary {
            name: "dpa-14",
            request: candidate(
                25,
                "broker-dpa",
                "OVERDUE",
                "GDPR",
                "2026-07-08T10:00:00+00:00",
                "2026-08-13T10:00:00+00:00",
                "",
                0,
                1,
            ),
            dry_run: true,
            event_type: Some("DPA_COMPLAINT_DRAFTED"),
        },
        Boundary {
            name: "dpa-escalated",
            request: candidate(
                26,
                "broker-dpa",
                "OVERDUE",
                "GDPR",
                "2026-07-08T10:00:00+00:00",
                "2026-08-13T10:00:00+00:00",
                "",
                0,
                2,
            ),
            dry_run: false,
            event_type: None,
        },
        Boundary {
            name: "rescan-90",
            request: candidate(
                27,
                "broker-rescan",
                "CONFIRMED",
                "GDPR",
                "2026-05-19T10:00:00+00:00",
                "",
                "2026-05-29T10:00:00+00:00",
                0,
                0,
            ),
            dry_run: true,
            event_type: Some("RE_SCAN_TRIGGERED"),
        },
    ];

    for row in rows {
        let actions = actions_for_candidate(&row.request, now, row.dry_run);
        match row.event_type {
            Some(event_type) => {
                let action = actions.first().unwrap_or_else(|| panic!("{}", row.name));
                assert_eq!(action.event_type, event_type, "{}", row.name);
                assert_eq!(action.dry_run, row.dry_run, "{}", row.name);
            }
            None => assert!(actions.is_empty(), "{}", row.name),
        }
    }
}

#[test]
fn malformed_or_non_due_inputs_produce_no_action() {
    let now = at("2026-08-27T10:00:00+00:00");
    let mut request = candidate(
        8,
        "broker-invalid",
        "AWAITING_ACK",
        "UNKNOWN",
        "not-a-timestamp",
        "",
        "",
        0,
        0,
    );
    assert!(actions_for_candidate(&request, now, false).is_empty());

    request.current_status = "CONFIRMED".into();
    request.resolved_at = "2026-08-01T10:00:00+00:00".into();
    assert!(actions_for_candidate(&request, now, false).is_empty());
}

/// #1375: from the second reminder on, the previous interval must also have
/// passed since the last event. A request whose age already exceeds several
/// doubled thresholds gets its next reminder 7 days after the previous one,
/// not on the next daily tick; without a recorded last event (the Go fixture
/// shape) the rule does not apply.
#[test]
fn later_reminders_wait_for_the_previous_interval_since_the_last_event() {
    let now = at("2026-08-27T10:00:00+00:00");
    let mut late = candidate(
        1,
        "broker-a",
        "AWAITING_ACK",
        "GDPR",
        "2026-03-27T10:00:00+00:00",
        "",
        "",
        1,
        0,
    );
    late.last_event_at = "2026-08-24T10:00:00+00:00".into();
    assert!(actions_for_candidate(&late, now, false).is_empty());

    late.last_event_at = "2026-08-20T10:00:00+00:00".into();
    let due = actions_for_candidate(&late, now, false);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].description, "Send reminder #2 (153d since sent)");

    late.reminders_sent = 2;
    assert!(
        actions_for_candidate(&late, now, false).is_empty(),
        "third reminder waits 14 days after the second"
    );
    late.last_event_at = String::new();
    assert_eq!(actions_for_candidate(&late, now, false).len(), 1);
}

/// #1382: a broker that never acknowledges is escalated once its recorded
/// deadline has passed, at least one reminder went out and seven days passed
/// since it. Before the first reminder, or before the deadline, the reminder
/// schedule is unchanged.
#[test]
fn an_unacknowledged_request_past_its_deadline_is_marked_overdue() {
    let now = at("2026-12-01T09:00:00+00:00");
    let mut silent = candidate(
        3223,
        "acxiom-eu",
        "AWAITING_ACK",
        "EU",
        "2026-06-29T13:00:22+00:00",
        "2026-07-29T13:00:22+00:00",
        "",
        1,
        0,
    );
    silent.last_event_at = "2026-11-30T11:33:40+00:00".into();
    assert!(
        actions_for_candidate(&silent, now, false).is_empty(),
        "the broker keeps seven days to answer the reminder"
    );
    let now = at("2026-12-07T12:00:00+00:00");
    let actions = actions_for_candidate(&silent, now, false);
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].action_type, "mark_overdue");
    assert_eq!(actions[0].event_type, "DEADLINE_REACHED");
    assert_eq!(actions[0].current_status, "AWAITING_ACK");

    silent.reminders_sent = 0;
    let first = actions_for_candidate(&silent, now, false);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].action_type, "send_reminder", "remind once first");

    silent.reminders_sent = 1;
    silent.deadline_at = "2026-12-20T13:00:22+00:00".into();
    assert!(
        actions_for_candidate(&silent, now, false)
            .iter()
            .all(|action| action.action_type != "mark_overdue"),
        "deadline not reached yet"
    );
}
