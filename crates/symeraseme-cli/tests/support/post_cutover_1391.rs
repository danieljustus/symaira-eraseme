//! Explicit expected-value transform for the post-cutover registry update
//! #1391 (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. They embed the registry of the
//! retirement revision, where `adikteev-eu`, `adroll-eu` and `adspirit-eu`
//! were `web_form` entries. None of those URLs hosts a usable erasure form
//! (privacy policy only, HTTP 404, homepage), so the current registry sends
//! the request by email to each broker's data protection contact. The
//! transform replaces exactly the recorded `opt_out` array of those three
//! records in a compact JSON broker listing and passes anything else through.
#![allow(dead_code)] // Each including test target uses a subset.

/// `(record prefix, retired opt_out array, current opt_out array)`.
const UPDATES: [(&[u8], &[u8], &[u8]); 3] = [
    (
        b"{\"id\":\"adikteev-eu\",",
        b"\"opt_out\":[{\"type\":\"web_form\",\"url\":\"https://www.adikteev.com/privacy\",\"form_spec\":{\"steps\":[{\"goto\":\"https://www.adikteev.com/privacy\"}]},\"template\":\"gdpr-art17\",\"locale\":\"de\",\"required_fields\":[\"full_name\",\"email\"],\"supports_suppression\":false,\"expected_response_days\":45}]",
        b"\"opt_out\":[{\"type\":\"email\",\"endpoint\":\"dpo@adikteev.com\",\"template\":\"gdpr-art17\",\"locale\":\"de\",\"required_fields\":[\"full_name\",\"email\"],\"supports_suppression\":false,\"expected_response_days\":45}]",
    ),
    (
        b"{\"id\":\"adroll-eu\",",
        b"\"opt_out\":[{\"type\":\"web_form\",\"url\":\"https://www.adroll.com/privacy/opt-out\",\"form_spec\":{\"steps\":[{\"goto\":\".\"},{\"click\":\"#cookie-consent-accept\"},{\"fill\":{\"#adroll-email\":\"${email}\"}},{\"click\":\"#opt-out-submit\"},{\"wait_for\":\"#opt-out-confirmed\"},{\"screenshot\":\"result\"}],\"timeout_seconds\":30,\"rate_limit_delay\":1.5}}]",
        b"\"opt_out\":[{\"type\":\"email\",\"endpoint\":\"dpo@nextroll.com\",\"template\":\"gdpr-art17\",\"locale\":\"de\"}]",
    ),
    (
        b"{\"id\":\"adspirit-eu\",",
        b"\"opt_out\":[{\"type\":\"web_form\",\"url\":\"https://www.adspirit.de/\",\"form_spec\":{\"steps\":[{\"goto\":\"https://www.adspirit.de/\"}]},\"template\":\"gdpr-art17\",\"locale\":\"de\",\"required_fields\":[\"full_name\",\"email\"],\"supports_suppression\":false,\"expected_response_days\":45}]",
        b"\"opt_out\":[{\"type\":\"email\",\"endpoint\":\"datenschutz@adspirit.de\",\"template\":\"gdpr-art17\",\"locale\":\"de\",\"required_fields\":[\"full_name\",\"email\"],\"supports_suppression\":false,\"expected_response_days\":45}]",
    ),
];

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

fn replace_in_record(recorded: Vec<u8>, record: &[u8], retired: &[u8], current: &[u8]) -> Vec<u8> {
    let Some(start) = find(&recorded, record, 0) else {
        return recorded;
    };
    let record_end = find(&recorded, b"{\"id\":\"", start + record.len()).unwrap_or(recorded.len());
    let Some(at) = find(&recorded, retired, start).filter(|at| at + retired.len() <= record_end)
    else {
        return recorded;
    };
    let mut updated = recorded[..at].to_vec();
    updated.extend_from_slice(current);
    updated.extend_from_slice(&recorded[at + retired.len()..]);
    updated
}

/// Rewrites the `opt_out` arrays of the three updated records of a recorded
/// broker listing.
pub fn registry_update(recorded: &[u8]) -> Vec<u8> {
    UPDATES
        .iter()
        .fold(recorded.to_vec(), |listing, (record, retired, current)| {
            replace_in_record(listing, record, retired, current)
        })
}

#[test]
fn registry_update_is_narrow() {
    let mut listing = b"[".to_vec();
    for (record, retired, _) in UPDATES {
        listing.extend_from_slice(record);
        listing.extend_from_slice(retired);
        listing.extend_from_slice(b",\"status\":\"active\"},");
    }
    listing.extend_from_slice(b"{\"id\":\"other\",");
    listing.extend_from_slice(UPDATES[0].1);
    listing.extend_from_slice(b"}]");

    let mut expected = b"[".to_vec();
    for (record, _, current) in UPDATES {
        expected.extend_from_slice(record);
        expected.extend_from_slice(current);
        expected.extend_from_slice(b",\"status\":\"active\"},");
    }
    expected.extend_from_slice(b"{\"id\":\"other\",");
    expected.extend_from_slice(UPDATES[0].1);
    expected.extend_from_slice(b"}]");
    assert_eq!(registry_update(&listing), expected);

    // A record whose opt_out differs from the retired bytes stays unchanged.
    let changed = b"{\"id\":\"adroll-eu\",\"opt_out\":[{\"type\":\"email\"}]},{\"id\":\"b\"}";
    assert_eq!(registry_update(changed), changed.to_vec());
    assert_eq!(registry_update(b"success\n"), b"success\n".to_vec());
}
