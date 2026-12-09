//! Auxiliary HTTP process comparators backed only by measured native Go observations.
//!
//! A target without a record keeps executing actual Go, exactly as before.
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Component, Path};
use std::process::Command;

#[path = "go_source_pin.rs"]
#[allow(clippy::duplicate_mod)] // mcp_http_process also loads it via frozen_http_wire.
mod go_source_pin;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const SOURCE_ROOTS: [&str; 4] = [
    "cmd",
    "internal",
    "rust-tests/parity/oracle/agent-cancel",
    "rust-tests/parity/oracle/provider-cancel",
];
// (target, test, source revision, whole-record SHA-256, record). Populate only
// after retaining and independently verifying actual native captures.
pub(crate) const RECORDS: &[(&str, &str, &str, &str, &[u8])] = &[
    (
        "linux/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "d0cbae8ebbbaecbd88a859961ea916d2a35e845fb83581b315e8731865da3d21",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "523bbb8c901c546f891bd7ef2ffcba28be755286c8547a6bf3c46dd64fa7f5c9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "ee8b36621d68621f3894de800d726960693d503d3150879645c68fbe589a5b81",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "d5ade4e0bb7b04777033892f251faa0af33c45570aa85edf52a6c845d727fd6f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "98854005d6fc163aa88d33738ce72584ad09bfd8835e9b2ce05bbeb33a4a9565",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "881e1e7ed213b450063fb92e0413736852e8988523ab7f4cfaa8c7eca3c4487d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "136423ca8dfcf85b683cd1df5bb276e3179ea4c37a8b285dd970e0495461fa5a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "c9503ed4e89328878e1a6275f46413dd0215b5a2e697540c7044a611cea7a8f3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "8e52295ebeea2007c5503bae2e242e986134e8dd24c9633befa9a5b95ac04f24",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "d5bd86daee7b84291c155badcfe76976a096870bf5aa010cfb84fb1bee2b443d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "06ec48951be74667a1025cbf21f42b96087f234f71f7c603b6064e31193cc39e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "3d89410556365d34712991317939e5076c304b763270e7c39c927e2054cfbe58",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "16a3746c95eba326abcdba8e52d098047f73c8f7ed06f3dc0238c52836f7cf0c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "e3226678ab384624671457910a99864f5bd4780c6cc6b468176447f714cae51d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "c4b1bcbb9b9a2c6f78699082fd18238e20f72494418b5242b197f133bcae8d27",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "b75e7216fbd92459490a406b0fa70d12c02b44b04623512ef1be0ca08022e747",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "51e6d7e76104facfe04ad94d50714d042308d40026d40b1c0926929044e22232",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "11ee1c348abcec8422d0136b74d30987b09ea901cc02496ce8bb3eff91342d48",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "97b1654365bc55e50cef6b3fdb6d812630a7fd62a0f2f1da4f4909f1a013b844",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "4b36cc6bf43c5ef3dc07c3a2335c4856cfc4373ae0259b4e34cfbb74423291a3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "c116cabf4a41c71cd28048dd940f9ac422073ecf",
        "ca44a838fc04a3e8e2e597ec2a9526aba3b09e0f983bbb300cf6a3645b206c40",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-41043aff/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
];

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn git(args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "immutable auxiliary HTTP producer must remain verifiable"
    );
    output.stdout
}

pub fn native_target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux/amd64",
        ("linux", "aarch64") => "linux/arm64",
        ("macos", "aarch64") => "darwin/arm64",
        _ => return None,
    })
}

pub fn verify(
    raw: &[u8],
    pin: &str,
    revision: &str,
    target: &str,
    test_file: &str,
    test: &str,
) -> Value {
    assert!(raw.len() <= 1024 * 1024);
    assert_eq!(digest(raw), pin, "whole measured auxiliary HTTP record");
    let record: Value = serde_json::from_slice(raw).unwrap();
    assert_eq!(record["schema"], "symeraseme.actual-go.http-aux.v1");
    assert_eq!(record["source_revision"], revision);
    assert_eq!(record["native_target"], target);
    assert_eq!(record["go_version"], "go1.26.6");
    assert_eq!(record["test_file"], test_file);
    assert_eq!(record["test"], test);
    assert!(record["observation"].is_object());
    let build = record["embedded_build_info"].as_str().unwrap();
    let (os, arch) = target.split_once('/').unwrap();
    for expected in [
        format!("vcs.revision={revision}"),
        "vcs.modified=false".into(),
        format!("GOOS={os}"),
        format!("GOARCH={arch}"),
    ] {
        assert!(build.contains(&expected));
    }
    let autocrlf = record["checkout_autocrlf"].as_str().unwrap();
    assert!(["true", "false", "input"].contains(&autocrlf));

    let mut sources: BTreeSet<String> = git(&[
        &["ls-tree", "-r", "-z", "--name-only", revision, "--"][..],
        &SOURCE_ROOTS[..],
    ]
    .concat())
    .split(|byte| *byte == 0)
    .filter(|name| name.ends_with(b".go"))
    .map(|name| String::from_utf8(name.to_vec()).unwrap())
    .collect();
    sources.extend(["go.mod".to_owned(), "go.sum".to_owned()]);
    let generators: BTreeSet<String> = [
        test_file,
        "crates/symeraseme-cli/tests/support/mcp_http_port.rs",
        "crates/symeraseme-cli/tests/support/capture_http_aux.rs",
        "Cargo.lock",
    ]
    .map(str::to_owned)
    .into();
    for (field, expected) in [
        ("source_files", sources),
        ("archived_generators", generators),
    ] {
        let files = record[field].as_object().unwrap();
        assert_eq!(
            files.keys().cloned().collect::<BTreeSet<_>>(),
            expected,
            "{field}"
        );
        for (name, recorded) in files {
            let path = Path::new(name);
            assert!(
                !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_)))
            );
            let archive = git(&[
                "-c",
                &format!("core.autocrlf={autocrlf}"),
                "cat-file",
                "--filters",
                &format!("{revision}:{name}"),
            ]);
            assert_eq!(recorded["bytes"], archive.len(), "{name}");
            assert_eq!(recorded["sha256"], digest(&archive), "{name}");
            let retired_producer = field == "archived_generators"
                && matches!(
                    name.as_str(),
                    "crates/symeraseme-cli/tests/mcp_http_process.rs"
                        | "crates/symeraseme-cli/tests/mcp_http_native_contract.rs"
                        | "crates/symeraseme-cli/tests/support/capture_http_aux.rs"
                );
            if retired_producer {
                let producer = git(&["cat-file", "blob", &format!("{revision}:{name}")]);
                go_source_pin::assert_retired_generator_matches_archive(ROOT, name, &producer);
            } else if go_source_pin::current_tree_bound(name) {
                let current = go_source_pin::current_source(ROOT, name);
                go_source_pin::assert_current_matches_archive(name, &archive, &current);
            }
        }
    }
    record
}

/// Measured bytes written by `capture_http_aux::bytes`.
pub fn bytes(value: &Value) -> Vec<u8> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(value["base64"].as_str().unwrap())
        .unwrap();
    assert!(raw.len() <= 1024 * 1024);
    assert_eq!(value["bytes"], raw.len());
    assert_eq!(value["sha256"], digest(&raw));
    raw
}

/// A recorded startup failure, with this run's port restored in its diagnostic.
pub fn startup_failure(case: &Value, label: &str, port: u16) -> (Option<i32>, Vec<u8>) {
    assert_eq!(case["case"], label);
    let stderr = case["stderr"].as_str().unwrap();
    assert_eq!(stderr.matches(":<port>:").count(), 1);
    let exit_code = match &case["exit_code"] {
        Value::Null => None,
        code => Some(i32::try_from(code.as_i64().unwrap()).unwrap()),
    };
    (
        exit_code,
        stderr
            .replace(":<port>:", &format!(":{port}:"))
            .into_bytes(),
    )
}

/// The recorded Go observation for `test`, or `None` when actual Go must run:
/// explicit capture/live modes and targets without a verified record.
pub fn observation(test_file: &str, test: &str) -> Option<Value> {
    if std::env::var_os("SYMERASEME_CAPTURE_HTTP_AUX").is_some_and(|value| !value.is_empty()) {
        return None;
    }
    match std::env::var("SYMERASEME_PARITY_LIVE_GO").as_deref() {
        Ok("1") => return None,
        Ok("0") | Err(std::env::VarError::NotPresent) => {}
        _ => panic!("SYMERASEME_PARITY_LIVE_GO must be 0 or 1"),
    }
    let target = native_target()?;
    let (_, _, revision, pin, raw) = RECORDS
        .iter()
        .find(|record| record.0 == target && record.1 == test)?;
    let record = verify(raw, pin, revision, target, test_file, test);
    let mut corrupt = raw.to_vec();
    corrupt.push(b'!');
    assert!(
        std::panic::catch_unwind(|| verify(&corrupt, pin, revision, target, test_file, test))
            .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| verify(
            &raw[..raw.len() - 1],
            pin,
            revision,
            target,
            test_file,
            test
        ))
        .is_err()
    );
    let mut changed = record.clone();
    changed["source_revision"] = "fabricated-source".into();
    assert!(
        std::panic::catch_unwind(|| verify(
            &serde_json::to_vec(&changed).unwrap(),
            pin,
            revision,
            target,
            test_file,
            test
        ))
        .is_err()
    );
    Some(record["observation"].clone())
}
