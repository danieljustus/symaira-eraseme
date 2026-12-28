//! Explicit expected-value transform for the post-cutover contract change
//! #1477 (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. Go printed only `success` for the
//! text mode of `generate-rebuttal`, which dropped the letter. The replay takes
//! it from the answer Go's own MCP tool recorded for the same request and agent.

use base64::Engine;
use serde_json::Value;

/// Same `rebuttal-nosave` answer on every recorded platform.
const GO_MCP_RECORD: &str = include_str!(
    "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/native-triage/darwin-arm64/mcp.json"
);

/// Replaces a recorded text-mode `success\n` of `generate-rebuttal` with that
/// letter. Any other recorded output passes through unchanged.
pub fn rebuttal_text(recorded: &[u8]) -> Vec<u8> {
    if recorded != b"success\n" {
        return recorded.to_vec();
    }
    let record: Value = serde_json::from_str(GO_MCP_RECORD).expect("recorded MCP cases");
    let case = record["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["id"] == "rebuttal-nosave")
        .expect("recorded rebuttal");
    let frame = base64::engine::general_purpose::STANDARD
        .decode(case["stdout_base64"].as_str().expect("recorded stdout"))
        .expect("recorded base64");
    let frame: Value = serde_json::from_slice(&frame).expect("recorded frame");
    let text = frame["result"]["content"][0]["text"]
        .as_str()
        .expect("text");
    let answer: Value = serde_json::from_str(text).expect("recorded answer");
    let letter = answer["RebuttalBody"].as_str().expect("recorded letter");
    format!("{}\n", letter.trim_end()).into_bytes()
}

#[test]
fn rebuttal_transform_is_narrow() {
    assert!(rebuttal_text(b"success\n").starts_with(b"Subject: RE: Request for erasure"));
    assert_eq!(rebuttal_text(b"other\n"), b"other\n");
    assert_eq!(rebuttal_text(b""), b"");
}
