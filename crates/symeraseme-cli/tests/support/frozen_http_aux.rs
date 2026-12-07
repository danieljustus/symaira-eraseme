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
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "d5e67213f66e6942a13831b66de3825f4030f2b7a0f08098e34057a177feab3d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "1375cf4d40affce5ffedd7f7e0e26591aeac05aef1da590a95da3a930c240234",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "182bdfe790d43d584786849a2cd252f5cd25c49838f336fda16993f1d202721f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "661d85793c007b6fad634371e8806ae56cfb2d07dd6c1623af456932c7441c35",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "da7b4dd2c9ebc3b72cff0f4d72919f49663c6df1e3c6597aa67ab4042715ecb1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "7547c6cb4a3d7c957681ef58ba7b521c4fe641ab34fcb73de21ce611159c11c4",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "1b6e22acddacd0308310e6b0837f48322c19bfc780c6bada74befaa619c63fe5",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "0684dbff8f0e76931f1b313f98bdf9076940203da759176266b5d7a4561b68d8",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "5562c3eb3aaa2ec031bfd517abb20e5ac4970562d5e0e4a072c96cbc50f5d98c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "ed4aca844485dac4e742be45eb861d66fe07a91e51af1c77d4d24a6ae562ecd1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "e372847d892806f1482a0e06d19aa5ff613d50525a6560448cfb49447a0dcc8e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "17d131cf855cc3ee4eaa37bd74298b8b5f0d9bf1a7fb8bc3a396df42c3d0b5ce",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "b14a2ff28ae9260a0be5343f02943224f8d2edb16ca794f93b82cad37f87f803",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "1fcc4a244e6ad8a8ed754a89638cb2c229654c7ce21cf3e9f656077be90ff92f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "91fc21a1796bda673c5ec5491eaded6bfcdbf226535894cd60a9bb830729f93b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "9e5a4d19e693be7cff3a6dac5a2aef777a23bf9977de2cc84abfff07335add0f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "6783ffc11665bcbdf1b090b04925299269b07d87f0f82310391f072cbe7c3f07",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "35c29bf437c7bfd7b795b2a53ff7ab42ea4ee92912d7213d954b6930e137f23f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "6340d1bede5d6b0a69d5dfe3f448de1755385b5d8852d50fcd85f15ee3c9363a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "cf03f57020c162a1bdfb5bbe1d900e4a8804fa65227f705f7366217626366a6d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "fb48b22b640c120037f8cf688f5ec49f91dee910",
        "b90eb6fe72d90afd52f777073246438212dabf0f5dcd2050865392624037be8c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-f10876af/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
