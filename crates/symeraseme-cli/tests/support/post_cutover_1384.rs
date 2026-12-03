//! Explicit expected-value transform for the post-cutover contract change
//! #1384 (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. Go printed only `success` for the
//! text mode of `review`; the replay derives the redacted text from the
//! recorded Go JSON payload of the same input and nothing else.
#![allow(dead_code)] // Each including test target uses a subset.

/// Replaces a recorded text-mode `success\n` of `review` with the redacted
/// text carried by the recorded JSON string `recorded_json`, ending in exactly
/// one newline. Any other recorded text passes through unchanged.
pub fn review_text(recorded_text: &[u8], recorded_json: &[u8]) -> Vec<u8> {
    if recorded_text != b"success\n" {
        return recorded_text.to_vec();
    }
    let mut text: String =
        serde_json::from_slice(recorded_json).expect("recorded review JSON string");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.into_bytes()
}

#[test]
fn review_transform_is_narrow() {
    let json = b"\"Name: A\\nMail: a*b@c*.com\\n\"\n";
    assert_eq!(
        review_text(b"success\n", json),
        b"Name: A\nMail: a*b@c*.com\n"
    );
    assert_eq!(review_text(b"error\n", json), b"error\n");
    assert_eq!(review_text(b"success\n", b"\"x\""), b"x\n");
}
