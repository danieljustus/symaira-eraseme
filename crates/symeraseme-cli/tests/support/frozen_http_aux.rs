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
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "3052f98eebcb45d4ecdf2773edb7d6a7ebafe48f6f389bea8ec34d4e77408a90",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "d118d803e7e7ed21e6d98513c5195623bec4741814ad6a9c5150a45442747187",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "ded9c262fe15941307544da09cc670c505e8ddb0a5d32466bd23c832274c4d90",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "2740689a18964fb50e1ccca395cec5fea69fb3e7b20a4c2aa96597731c692b83",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "a5a5ad0f6c80298b4c2afc4d2707a6bab427b8e48feeba4657801361f401a2b4",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "0e63ff1b7448440d6aace6aa46b1cdf26c221492ae57974258294b54c483cbb6",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "faec786d8bfd2dd3cc55d52c4c9f8b695698a40ab314cfd16dfaebdf01475ea9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "5fa247b15c2172e8cb9f10288d39becde7cc6a417bdda1257838e81f5c8dd842",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "e0ab051146e3166d8f598eb88f2c589164f709fb8639049132188e9451e00761",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "d6d01a23d84f6b97c7b6ad998621b7484d8dcd2c5cc90f0510b22015389e7eb1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "0c02d7d4091494334e20163ef14b62f6285a717ff73b8d8c3df3fac2aa558843",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "c5157dbd6c0a2c51f281856b55d497920a9aba0192b78590a7021f6a6b50f6c7",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "9cda0f14aa49c0e359cbd97a2031b9bcbab657a97cd199736baeb3af76ede67b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "1af7d6780483cb405dc1f679c1b3597b83403886a8cf4218bebc3aba90fb2008",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "0474e47d9d42ed818aa6584d44ce32accc1f0d735e33d20b0a33e5f2a82db314",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "f0c7a9cab64e1e4c666776a756fc2978ff760cfe7db803ab9394d4fb57ce0769",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "daba5e1cff927e44413ef7fc61e37dac38e131caed1cea9ff513657783094c63",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "a67187e089d0212d28963a1b1055a388e4d4a188c23a6e40e327002b334c178b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "5d50f9b346ac3836539aad89f4bddf3501a14e54d18a4db7b2de6cc648f57af0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "2d20b5866ca38aadded90a0d785162932bb4e8dd474d04c2d2c6143570ced4ca",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "b3c3b01e94e3beec53213adc78c02dc6afae0f42",
        "4aee8849bf1d899ccb2585fa60fd5c197c38518b38993d08dfaa35993d93ff8e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-2c4e0ca8/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
