//! Sending a due reminder (#1375).
//!
//! A non-dry `tick` queues a due reminder as a `reminder_due` manual task
//! (#1362). This module turns such a task into the reminder email: it answers
//! the original request message (same recipient, `In-Reply-To` the original
//! Message-ID), hands it to an injected transport and then completes the task,
//! which records `REMINDER_SENT` with the new Message-ID.
//!
//! Nothing is sent unless the request still waits for this reminder: a broker
//! reply that arrived after `tick` moves the request out of
//! `AWAITING_USER_ACTION` and the reminder is refused.

use std::fmt;

use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};
use time::{OffsetDateTime, UtcOffset};

use crate::email::smtp::{EmailMessage, SmtpTransport, send_reply_at};
use crate::identity::Profile;
use crate::manualtasks;
use crate::storage::{EventType, Repository, Store};
use crate::templating::{RenderContext, render_reminder};

/// The reminder a `reminder_due` task would send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderDraft {
    pub task_id: i64,
    pub request_id: i64,
    pub broker_id: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    /// Message-ID of the original request, empty when it was not recorded.
    pub in_reply_to: String,
    pub reminder_number: i64,
    pub locale: String,
}

impl ReminderDraft {
    /// The draft as the JSON object CLI and MCP return.
    pub fn to_value(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("task_id".to_owned(), json!(self.task_id));
        out.insert("request_id".to_owned(), json!(self.request_id));
        out.insert("broker_id".to_owned(), json!(self.broker_id));
        out.insert("to".to_owned(), json!(self.to));
        out.insert("subject".to_owned(), json!(self.subject));
        out.insert("body".to_owned(), json!(self.body));
        out.insert("in_reply_to".to_owned(), json!(self.in_reply_to));
        out.insert("reminder_number".to_owned(), json!(self.reminder_number));
        out.insert("locale".to_owned(), json!(self.locale));
        out
    }
}

#[derive(Debug)]
pub enum ReminderError {
    TaskNotFound(i64),
    TaskNotPending {
        task_id: i64,
        status: String,
    },
    NotAReminder {
        task_id: i64,
        reason: String,
    },
    NoRequest(i64),
    RequestMoved {
        request_id: i64,
        status: String,
    },
    NotEmail {
        request_id: i64,
        channel: String,
    },
    NoOriginalMessage(i64),
    Profile(String),
    Template(String),
    Send(String),
    /// The reminder left the outbox but the task could not be completed.
    RecordAfterSend {
        message_id: String,
        error: String,
    },
    Database(rusqlite::Error),
}

impl fmt::Display for ReminderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TaskNotFound(id) => write!(formatter, "manual task #{id} not found"),
            Self::TaskNotPending { task_id, status } => write!(
                formatter,
                "manual task #{task_id} is {status}, only a pending task can be sent"
            ),
            Self::NotAReminder { task_id, reason } => write!(
                formatter,
                "manual task #{task_id} is a {reason} task; only reminder_due tasks can be sent (a DPA complaint is prepared by hand)"
            ),
            Self::NoRequest(task_id) => {
                write!(formatter, "manual task #{task_id} has no removal request")
            }
            Self::RequestMoved { request_id, status } => write!(
                formatter,
                "request #{request_id} is {status} now, so no reminder was sent; complete or cancel the task instead"
            ),
            Self::NotEmail {
                request_id,
                channel,
            } => write!(
                formatter,
                "request #{request_id} used the {channel} channel; only email reminders can be sent"
            ),
            Self::NoOriginalMessage(request_id) => write!(
                formatter,
                "request #{request_id} has no recorded SENT email to remind about"
            ),
            Self::Profile(message) | Self::Template(message) => formatter.write_str(message),
            Self::Send(message) => write!(formatter, "reminder not sent: {message}"),
            Self::RecordAfterSend { message_id, error } => write!(
                formatter,
                "reminder sent as {message_id}, but the task could not be completed: {error}; complete it with manual-tasks complete"
            ),
            Self::Database(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ReminderError {}

impl From<rusqlite::Error> for ReminderError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

/// A reminder that was sent and recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentReminder {
    pub draft: ReminderDraft,
    pub message_id: String,
}

/// Builds the reminder for a pending `reminder_due` task without sending it.
pub fn prepare(
    store: &Store,
    task_id: i64,
    profile: &Profile,
) -> Result<ReminderDraft, ReminderError> {
    let task = manualtasks::get(store, task_id)?.ok_or(ReminderError::TaskNotFound(task_id))?;
    if task.status != "pending" {
        return Err(ReminderError::TaskNotPending {
            task_id,
            status: task.status,
        });
    }
    if task.reason != "reminder_due" {
        return Err(ReminderError::NotAReminder {
            task_id,
            reason: task.reason,
        });
    }
    let request_id = task
        .request_id
        .filter(|id| *id != 0)
        .ok_or(ReminderError::NoRequest(task_id))?;

    let state: Option<(Option<String>, Option<i64>)> = store
        .connection()
        .query_row(
            "SELECT current_status, reminders_sent FROM request_state WHERE request_id = ?",
            params![request_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (status, reminders_sent) = state.unwrap_or((None, None));
    let status = status.unwrap_or_default();
    if status != "AWAITING_USER_ACTION" {
        return Err(ReminderError::RequestMoved { request_id, status });
    }

    let repository = Repository::new(store);
    let request = repository
        .get_removal_request(request_id)?
        .ok_or(ReminderError::NoRequest(task_id))?;
    if !request.channel.is_empty() && request.channel != "email" {
        return Err(ReminderError::NotEmail {
            request_id,
            channel: request.channel,
        });
    }
    let events = repository.get_events(request_id, 0)?;
    let original = events
        .iter()
        .find(|event| {
            event.event_type == EventType::Sent
                && event
                    .payload
                    .get("to")
                    .and_then(Value::as_str)
                    .is_some_and(|to| !to.trim().is_empty())
        })
        .ok_or(ReminderError::NoOriginalMessage(request_id))?;
    let planned = events
        .iter()
        .find(|event| event.event_type == EventType::Planned)
        .map(|event| &event.payload);
    let text = |payload: Option<&Map<String, Value>>, key: &str| {
        payload
            .and_then(|payload| payload.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let to = text(Some(&original.payload), "to");
    let in_reply_to = text(Some(&original.payload), "message_id");
    let locale = match text(planned, "locale").as_str() {
        "de" => "de",
        "" if request.template_id.contains(".de.") => "de",
        _ => "en",
    }
    .to_owned();
    let mut broker_name = text(planned, "broker_name");
    if broker_name.is_empty() {
        broker_name = request.broker_id.clone();
    }

    if profile.full_name.trim().is_empty() {
        return Err(ReminderError::Profile(
            "the identity profile has no full name; run 'symeraseme init-profile' first".to_owned(),
        ));
    }
    let reminder_number = reminders_sent.unwrap_or(0).saturating_add(1);
    let sent = original.occurred_at;
    let sent_date = if locale == "de" {
        format!(
            "{:02}.{:02}.{}",
            sent.day(),
            u8::from(sent.month()),
            sent.year()
        )
    } else {
        format!(
            "{}-{:02}-{:02}",
            sent.year(),
            u8::from(sent.month()),
            sent.day()
        )
    };
    let mut context = RenderContext {
        full_name: profile.full_name.clone(),
        email_addresses: profile.email_addresses.clone(),
        broker_name,
        ..RenderContext::default()
    };
    context
        .extra
        .insert("original_sent_date".to_owned(), json!(sent_date));
    context.extra.insert("original_to".to_owned(), json!(to));
    context
        .extra
        .insert("reminder_number".to_owned(), json!(reminder_number));
    let rendered = render_reminder(&locale, &context)
        .map_err(|error| ReminderError::Template(error.to_string()))?;
    let (subject, body) = split_subject(&rendered);

    Ok(ReminderDraft {
        task_id,
        request_id,
        broker_id: request.broker_id,
        to,
        subject,
        body,
        in_reply_to,
        reminder_number,
        locale,
    })
}

/// Sends the reminder of a pending `reminder_due` task through `transport`
/// and completes the task, recording `REMINDER_SENT` with the Message-ID.
pub fn send(
    store: &Store,
    task_id: i64,
    profile: &Profile,
    from: &str,
    transport: &dyn SmtpTransport,
    now: OffsetDateTime,
    local_offset: UtcOffset,
) -> Result<SentReminder, ReminderError> {
    let draft = prepare(store, task_id, profile)?;
    let message = EmailMessage {
        to: draft.to.clone(),
        subject: draft.subject.clone(),
        body: draft.body.clone(),
        cc: String::new(),
        bcc: String::new(),
    };
    let message_id = send_reply_at(
        &message,
        &draft.in_reply_to,
        from,
        now,
        local_offset,
        "",
        transport,
    )
    .map_err(|error| ReminderError::Send(error.to_string()))?;
    let mut details = Map::new();
    details.insert("message_id".to_owned(), json!(message_id));
    details.insert("to".to_owned(), json!(draft.to));
    let notes = format!("Reminder #{} sent by email", draft.reminder_number);
    manualtasks::complete_with_details(store, task_id, &notes, &details, now).map_err(|error| {
        ReminderError::RecordAfterSend {
            message_id: message_id.clone(),
            error: error.to_string(),
        }
    })?;
    Ok(SentReminder { draft, message_id })
}

/// Splits a leading `Betreff:` / `Subject:` line off a rendered letter.
pub(crate) fn split_subject(rendered: &str) -> (String, String) {
    let (first, rest) = rendered.split_once('\n').unwrap_or((rendered, ""));
    for prefix in ["Betreff:", "Subject:"] {
        if let Some(subject) = first.strip_prefix(prefix) {
            return (
                subject.trim().to_owned(),
                rest.trim_start_matches(['\r', '\n']).to_owned(),
            );
        }
    }
    (String::new(), rendered.to_owned())
}

#[cfg(test)]
mod tests {
    use super::split_subject;

    #[test]
    fn subject_line_is_split_off_and_blank_lines_dropped() {
        assert_eq!(
            split_subject("Betreff: Erinnerung\n\nSehr geehrte"),
            ("Erinnerung".to_owned(), "Sehr geehrte".to_owned())
        );
        assert_eq!(
            split_subject("Subject: Reminder\r\n\r\nDear"),
            ("Reminder".to_owned(), "Dear".to_owned())
        );
        assert_eq!(
            split_subject("No subject"),
            (String::new(), "No subject".to_owned())
        );
    }
}
