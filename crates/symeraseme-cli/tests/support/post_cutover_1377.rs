//! Explicit expected-value transform for the post-cutover registry update
//! #1377 (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. They embed the registry of the
//! retirement revision, where `actioniq-eu` still named
//! `privacy@actioniq.com`; that mailbox no longer exists (DSN 5.1.3) and the
//! current registry names `privacy@uniphore.com`. The transform rewrites
//! exactly that one endpoint inside the `actioniq-eu` record of a compact
//! JSON broker listing and passes anything else through.
#![allow(dead_code)] // Each including test target uses a subset.

const RECORD: &[u8] = b"{\"id\":\"actioniq-eu\",";
const RETIRED: &[u8] = b"\"endpoint\":\"privacy@actioniq.com\"";
const CURRENT: &[u8] = b"\"endpoint\":\"privacy@uniphore.com\"";

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

/// Rewrites the `actioniq-eu` email endpoint of a recorded broker listing.
pub fn registry_update(recorded: &[u8]) -> Vec<u8> {
    let Some(record) = find(recorded, RECORD, 0) else {
        return recorded.to_vec();
    };
    let record_end = find(recorded, b"{\"id\":\"", record + RECORD.len()).unwrap_or(recorded.len());
    let Some(endpoint) = find(recorded, RETIRED, record).filter(|at| *at < record_end) else {
        return recorded.to_vec();
    };
    let mut updated = recorded[..endpoint].to_vec();
    updated.extend_from_slice(CURRENT);
    updated.extend_from_slice(&recorded[endpoint + RETIRED.len()..]);
    updated
}

#[test]
fn registry_update_is_narrow() {
    let listing = b"[{\"id\":\"a\",\"opt_out\":[{\"endpoint\":\"privacy@actioniq.com\"}]},{\"id\":\"actioniq-eu\",\"opt_out\":[{\"type\":\"email\",\"endpoint\":\"privacy@actioniq.com\"}]}]";
    assert_eq!(
        registry_update(listing),
        b"[{\"id\":\"a\",\"opt_out\":[{\"endpoint\":\"privacy@actioniq.com\"}]},{\"id\":\"actioniq-eu\",\"opt_out\":[{\"type\":\"email\",\"endpoint\":\"privacy@uniphore.com\"}]}]".to_vec()
    );
    let other =
        b"{\"id\":\"actioniq-eu\",\"x\":1},{\"id\":\"b\",\"endpoint\":\"privacy@actioniq.com\"}";
    assert_eq!(registry_update(other), other.to_vec());
    assert_eq!(registry_update(b"success\n"), b"success\n".to_vec());
}
