//! The inbox tables of the event store: the replies `classify-reply` and
//! `auto-confirm` read, and the high-water mark of every polled folder.

use crate::email::hwm::HwmStore;
use crate::email::service::ReplyStore;
use crate::email::types::MatchedMessage;
use crate::storage::Store;
use rusqlite::{OptionalExtension, params};

pub struct InboxStore<'a> {
    pub store: &'a Store,
    /// The login name: two mailboxes at one provider need a mark each.
    pub account: &'a str,
}

impl ReplyStore for InboxStore<'_> {
    fn insert(&self, reply: &MatchedMessage, snippet: &str) -> Result<(), String> {
        // Mail that answers no request is private and nothing here reads it.
        let Some(request_id) = reply.request_id else {
            return Ok(());
        };
        let message = &reply.message;
        let message_id = if message.message_id.is_empty() {
            &message.id
        } else {
            &message.message_id
        };
        self.store
            .connection()
            .execute(
                "INSERT OR IGNORE INTO inbox_replies
                     (request_id, message_id, thread_id, from_addr, subject, snippet)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    request_id,
                    message_id,
                    message.thread_id,
                    message.from,
                    message.subject,
                    snippet
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl HwmStore for InboxStore<'_> {
    fn get(&self, host: &str, folder: &str) -> Result<(Option<u32>, Option<u32>), String> {
        // Go kept one mark per host. The first login that polls there continues
        // it: a cold start would skip the replies from before the window.
        self.store
            .connection()
            .query_row(
                "SELECT uid_validity, last_uid FROM imap_state
                 WHERE folder = ?3 AND (host = ?1 || '@' || ?2 OR host = ?2 AND NOT EXISTS (
                     SELECT 1 FROM imap_state
                     WHERE folder = ?3 AND substr(host, -length(?2) - 1) = '@' || ?2))",
                params![self.account, host, folder],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map(Option::unwrap_or_default)
            .map_err(|error| error.to_string())
    }

    fn set(
        &self,
        host: &str,
        folder: &str,
        uid_validity: u32,
        last_uid: u32,
    ) -> Result<(), String> {
        self.store
            .connection()
            .execute(
                "INSERT INTO imap_state (host, folder, uid_validity, last_uid, updated_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now'))
                 ON CONFLICT(host, folder) DO UPDATE SET
                     uid_validity = excluded.uid_validity,
                     last_uid = excluded.last_uid,
                     updated_at = excluded.updated_at",
                params![
                    format!("{}@{host}", self.account),
                    folder,
                    uid_validity,
                    last_uid
                ],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}
