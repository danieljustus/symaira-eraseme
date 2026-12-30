//! Inbox service: poll, correlate, persist, and only then commit the
//! high-water mark. A failed insert leaves the persisted mark untouched, so a
//! retry can safely ingest the same batch again.
//!
//! Ported from `internal/email/service.go`.

use crate::email::hwm::{HwmStore, MemoryHwmStore, StagingHwmStore};
use crate::email::policy::{match_reply_to_request, poll_folders};
use crate::email::session::ImapDialer;
use crate::email::types::{ImapConfig, ImapError, MatchedMessage, RemovalRequest};
use std::collections::HashMap;

/// Room for a letter with its links. The classifier takes less than this.
const REPLY_TEXT_BYTES: usize = 10_000;

/// The start of a reply that is stored, cut between two characters.
fn stored_text(text: &str) -> &str {
    let text = text.trim();
    &text[..text.floor_char_boundary(REPLY_TEXT_BYTES)]
}

/// Persistence boundary for inbox replies. Implementations store bounded
/// snippets and parsed metadata — never credentials or raw authentication
/// responses.
pub trait ReplyStore {
    fn insert(&self, reply: &MatchedMessage, snippet: &str) -> Result<(), String>;
}

pub struct InboxService<'a> {
    dialer: &'a dyn ImapDialer,
    state: Option<&'a dyn HwmStore>,
}

impl<'a> InboxService<'a> {
    pub fn new(dialer: &'a dyn ImapDialer, state: Option<&'a dyn HwmStore>) -> Self {
        Self { dialer, state }
    }

    pub fn poll_and_match(
        &self,
        config: &ImapConfig,
        folders: &[String],
        requests: &[RemovalRequest],
        thread_map: &HashMap<String, i64>,
        store: Option<&dyn ReplyStore>,
    ) -> Result<Vec<MatchedMessage>, ImapError> {
        let owned_state = MemoryHwmStore::new();
        let state: &dyn HwmStore = self.state.unwrap_or(&owned_state);
        let staged = StagingHwmStore::new(Some(state));
        let messages = poll_folders(config, folders, self.dialer, &staged)?;
        let matched = match_reply_to_request(&messages.unwrap_or_default(), requests, thread_map);
        if let Some(store) = store {
            for reply in &matched {
                store
                    .insert(reply, stored_text(&reply.message.text))
                    .map_err(|cause| {
                        ImapError::new(format!("email: persist inbox reply: {cause}"))
                    })?;
            }
        }
        staged.commit().map_err(|cause| {
            ImapError::new(format!("email: commit inbox high-water mark: {cause}"))
        })?;
        Ok(matched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_reply_keeps_its_limit_and_whole_characters() {
        let ascii = "a".repeat(REPLY_TEXT_BYTES + 1);
        assert_eq!(stored_text(&ascii).len(), REPLY_TEXT_BYTES);
        assert_eq!(stored_text(&ascii[1..]), &ascii[1..]);
        let umlauts = format!("a{}", "ü".repeat(REPLY_TEXT_BYTES));
        let stored = stored_text(&umlauts);
        assert_eq!(stored.len(), REPLY_TEXT_BYTES - 1);
        assert!(stored.ends_with('ü'));
    }
}
