//! Sending a due reminder (#1375): `tick` queues a `reminder_due` task and
//! `reminders::send` turns it into the reminder email, threaded to the
//! original request and recorded as `REMINDER_SENT` with its Message-ID.

use std::cell::RefCell;

use serde_json::{Map, Value, json};
use symeraseme_core::deadlines::{RunOpts, apply_tick, run_tick};
use symeraseme_core::email::smtp::SmtpTransport;
use symeraseme_core::identity::Profile;
use symeraseme_core::manualtasks;
use symeraseme_core::reminders::{self, ReminderError};
use symeraseme_core::storage::{EventType, Repository, Source, Store};
use tempfile::tempdir;
use time::{Duration, OffsetDateTime, UtcOffset};

const ORIGINAL_ID: &str = "<orig-1@example.test>";
const BROKER_ADDRESS: &str = "privacy@broker.test";

#[derive(Default)]
struct Capture {
    sent: RefCell<Vec<(Vec<String>, String)>>,
    fail: bool,
}

impl SmtpTransport for Capture {
    fn send(&self, recipients: Option<&[String]>, message: &[u8]) -> Result<(), String> {
        if self.fail {
            return Err("550 synthetic rejection".to_owned());
        }
        self.sent.borrow_mut().push((
            recipients.unwrap_or_default().to_vec(),
            String::from_utf8(message.to_vec()).expect("MIME is UTF-8"),
        ));
        Ok(())
    }
}

fn now() -> OffsetDateTime {
    symeraseme_core::timeutil::parse_rfc3339("2026-08-06T12:00:00+00:00").expect("instant")
}

fn profile() -> Profile {
    Profile {
        full_name: "Erika Example".to_owned(),
        email_addresses: vec!["erika@example.test".to_owned()],
        ..Profile::default()
    }
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

/// One email request sent 21 days ago and a non-dry tick, which queues its
/// first reminder as a task. Returns the request and task ids.
fn seed(store: &Store, locale: Option<&str>, template: &str) -> (i64, i64) {
    let repository = Repository::new(store);
    repository
        .create_campaign("reminder-campaign", "initial", "")
        .expect("campaign");
    let request_id = repository
        .create_removal_request("broker-a", "email", "reminder-campaign", "DE", template, "")
        .expect("request");
    let mut planned = json!({
        "broker_name": "Broker A",
        "channel": "email",
        "endpoint": BROKER_ADDRESS,
        "template": template,
        "expected_response_days": 45
    });
    if let Some(locale) = locale {
        planned["locale"] = json!(locale);
    }
    store
        .append_and_project(
            request_id,
            &EventType::Planned,
            &object(planned),
            &Source::System,
            now() - Duration::days(22),
        )
        .expect("planned");
    store
        .append_and_project(
            request_id,
            &EventType::Sent,
            &object(json!({
                "to": BROKER_ADDRESS,
                "template": template,
                "expected_response_days": 45,
                "message_id": ORIGINAL_ID
            })),
            &Source::System,
            now() - Duration::days(21),
        )
        .expect("sent");
    let actions = run_tick(
        store,
        &RunOpts {
            dry_run: false,
            batch_size: 0,
        },
        now(),
    )
    .expect("tick");
    let outcomes = apply_tick(store, &actions, now());
    assert_eq!(outcomes.len(), 1, "{outcomes:?}");
    let task_id = outcomes[0].manual_task_id.expect("reminder task");
    (request_id, task_id)
}

fn status(store: &Store, request_id: i64) -> (String, i64) {
    store
        .connection()
        .query_row(
            "SELECT current_status, reminders_sent FROM request_state WHERE request_id = ?",
            [request_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("state")
}

fn last_event(store: &Store, request_id: i64, event_type: &str) -> Option<(Value, String)> {
    store
        .connection()
        .query_row(
            "SELECT payload_json, source FROM request_events
             WHERE request_id = ? AND event_type = ? ORDER BY id DESC LIMIT 1",
            rusqlite::params![request_id, event_type],
            |row| {
                let payload: String = row.get(0)?;
                Ok((
                    serde_json::from_str(&payload).expect("payload"),
                    row.get(1)?,
                ))
            },
        )
        .ok()
}

fn task_status(store: &Store, task_id: i64) -> String {
    manualtasks::get(store, task_id)
        .expect("get task")
        .expect("task")
        .status
}

#[test]
fn reminder_answers_the_original_message_and_is_recorded() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let (request_id, task_id) = seed(&store, Some("de"), "gdpr-art17.de.md.j2");
    let transport = Capture::default();

    let sent = reminders::send(
        &store,
        task_id,
        &profile(),
        "erika@example.test",
        &transport,
        now(),
        UtcOffset::UTC,
    )
    .expect("send");

    let messages = transport.sent.borrow();
    assert_eq!(messages.len(), 1);
    let (recipients, mime) = &messages[0];
    assert_eq!(recipients, &[BROKER_ADDRESS.to_owned()]);
    for header in [
        "From: erika@example.test\r\n",
        "To: privacy@broker.test\r\n",
        "Subject: Erinnerung: Löschungsantrag gemäß Art. 17 DSGVO vom 16.07.2026\r\n",
        "In-Reply-To: <orig-1@example.test>\r\n",
        "References: <orig-1@example.test>\r\n",
    ] {
        assert!(mime.contains(header), "missing {header:?} in\n{mime}");
    }
    assert!(mime.contains(&format!("Message-ID: {}\r\n", sent.message_id)));
    assert!(
        mime.contains("am 16.07.2026 habe ich Sie gebeten"),
        "{mime}"
    );
    assert!(mime.contains("an privacy@broker.test"), "{mime}");
    assert!(
        mime.contains("Erika Example (erika@example.test)"),
        "{mime}"
    );
    assert!(!mime.contains("Dies ist meine"), "first reminder: {mime}");
    assert_eq!(sent.draft.reminder_number, 1);

    assert_eq!(task_status(&store, task_id), "completed");
    assert_eq!(
        last_event(&store, request_id, "REMINDER_SENT"),
        Some((
            json!({
                "count": 1,
                "days_since_sent": 21,
                "message_id": sent.message_id,
                "to": BROKER_ADDRESS
            }),
            "user".to_owned()
        ))
    );
    assert_eq!(status(&store, request_id), ("AWAITING_ACK".to_owned(), 1));
    let again = run_tick(
        &store,
        &RunOpts {
            dry_run: false,
            batch_size: 0,
        },
        now(),
    )
    .expect("tick");
    assert!(again.is_empty(), "{again:?}");
}

#[test]
fn prepare_previews_without_writing() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let (request_id, task_id) = seed(&store, None, "gdpr-art17.en.md.j2");
    let before = Repository::new(&store)
        .get_events(request_id, 0)
        .expect("events")
        .len();

    let draft = reminders::prepare(&store, task_id, &profile()).expect("prepare");

    assert_eq!(draft.locale, "en");
    assert_eq!(draft.to, BROKER_ADDRESS);
    assert_eq!(draft.in_reply_to, ORIGINAL_ID);
    assert_eq!(
        draft.subject,
        "Reminder: erasure request under Art. 17 GDPR of 2026-07-16"
    );
    assert!(
        draft.body.starts_with("Dear Sir or Madam,"),
        "{}",
        draft.body
    );
    assert_eq!(task_status(&store, task_id), "pending");
    assert_eq!(
        Repository::new(&store)
            .get_events(request_id, 0)
            .expect("events")
            .len(),
        before
    );
}

#[test]
fn a_broker_reply_after_tick_stops_the_reminder() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let (request_id, task_id) = seed(&store, Some("de"), "gdpr-art17.de.md.j2");
    store
        .append_and_project(
            request_id,
            &EventType::Ack,
            &Map::new(),
            &Source::Inbox,
            now() + Duration::hours(1),
        )
        .expect("ack");
    let transport = Capture::default();

    let error = reminders::send(
        &store,
        task_id,
        &profile(),
        "erika@example.test",
        &transport,
        now() + Duration::hours(2),
        UtcOffset::UTC,
    )
    .expect_err("moved request");

    assert!(
        matches!(error, ReminderError::RequestMoved { .. }),
        "{error}"
    );
    assert!(transport.sent.borrow().is_empty());
    assert_eq!(task_status(&store, task_id), "pending");
    assert!(last_event(&store, request_id, "REMINDER_SENT").is_none());
}

#[test]
fn a_failed_send_records_nothing() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let (request_id, task_id) = seed(&store, Some("de"), "gdpr-art17.de.md.j2");
    let transport = Capture {
        fail: true,
        ..Capture::default()
    };

    let error = reminders::send(
        &store,
        task_id,
        &profile(),
        "erika@example.test",
        &transport,
        now(),
        UtcOffset::UTC,
    )
    .expect_err("rejected");

    assert_eq!(
        error.to_string(),
        "reminder not sent: email: smtp error: 550 synthetic rejection"
    );
    assert_eq!(task_status(&store, task_id), "pending");
    assert!(last_event(&store, request_id, "REMINDER_SENT").is_none());
    assert_eq!(
        status(&store, request_id),
        ("AWAITING_USER_ACTION".to_owned(), 0)
    );
}

#[test]
fn only_pending_reminder_tasks_can_be_sent() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let (_, task_id) = seed(&store, Some("de"), "gdpr-art17.de.md.j2");

    assert!(matches!(
        reminders::prepare(&store, 999, &profile()),
        Err(ReminderError::TaskNotFound(999))
    ));
    let nameless = Profile::default();
    assert!(matches!(
        reminders::prepare(&store, task_id, &nameless),
        Err(ReminderError::Profile(_))
    ));
    manualtasks::complete(&store, task_id, "sent by hand", true, now())
        .expect("complete")
        .expect("task");
    assert!(matches!(
        reminders::prepare(&store, task_id, &profile()),
        Err(ReminderError::TaskNotPending { .. })
    ));
}

/// #1375: a request found 153 days after sending gets reminder #1 and then
/// nothing on the following daily ticks. #1382: its deadline passed long ago,
/// so once the broker has ignored the reminder for seven days the request is
/// marked overdue instead of getting reminder #2.
#[test]
fn a_late_request_is_not_reminded_on_every_tick() {
    let tree = tempdir().expect("temp dir");
    let store = Store::open(tree.path().join("db.sqlite")).expect("store");
    let repository = Repository::new(&store);
    repository
        .create_campaign("late-campaign", "initial", "")
        .expect("campaign");
    let request_id = repository
        .create_removal_request("broker-late", "email", "late-campaign", "DE", "", "")
        .expect("request");
    store
        .append_and_project(
            request_id,
            &EventType::Sent,
            &object(json!({"to": BROKER_ADDRESS, "message_id": ORIGINAL_ID})),
            &Source::System,
            now() - Duration::days(153),
        )
        .expect("sent");
    let tick_at = |at: OffsetDateTime| {
        let actions = run_tick(
            &store,
            &RunOpts {
                dry_run: false,
                batch_size: 0,
            },
            at,
        )
        .expect("tick");
        apply_tick(&store, &actions, at)
    };
    let first = tick_at(now());
    assert_eq!(first.len(), 1, "{first:?}");
    reminders::send(
        &store,
        first[0].manual_task_id.expect("task"),
        &profile(),
        "erika@example.test",
        &Capture::default(),
        now(),
        UtcOffset::UTC,
    )
    .expect("send first reminder");

    for day in 1..7 {
        assert!(
            tick_at(now() + Duration::days(day)).is_empty(),
            "day {day} after the first reminder"
        );
    }
    let second = tick_at(now() + Duration::days(7));
    assert_eq!(second.len(), 1, "{second:?}");
    assert_eq!(second[0].action, "mark_overdue");
    assert_eq!(second[0].event_type, "DEADLINE_REACHED");
}
