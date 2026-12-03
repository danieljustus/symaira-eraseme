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
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "92c48cfca97c74351d0bd24e3543e9ad77f643d612d661a6be8e9b6eb97ba5cf",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "be048ccc85b0fafae908c75b4fcc52eda9b02ade54a0b333a32d8a498ad90355",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "47b00d0563224f9f0237ae258fc8de143b9bdee49841526159f68c2eed9c57bb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "7c97f69cb92111b3436311ab650ad44a21209b9deb7248e4362a1718e576b301",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "226b2280cc6eabb914ffdedc0e68883423a07819d81fbc403f53d7410e27f5bb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "ed562a0deb0a7efd77f12db84306b553674eb9a617e7066753698eba2d83f48b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "34fa98eb34a4fca53e4864fe9f78c19241980f1eb9b38b2b455553cf29c8f285",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "d8df3b2809d294a5e3af3e004329715981c16a064d21ea17b4f6ee5b01651a68",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "b541d921dcd7e7f92d43f45fa8a9af26d9cdaad713211a20af8d2ee07ef0d225",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "a9fdfe0d9a81cfef3939082ab8496d8c1cfc5415d6054ed42b84165bda8f429a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "e2fde1b219dd1a91b683fd0df26d64f3cf0dbba4834f73283f99710e22f2e87c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "017289aad8d706252f57e8843d11d5d816efc1ffc0ac105b8ea9b8e9986c30f5",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "8deae05739ee32acc93b4874cb5759c66818207282cdc8b43ce8a05173146c11",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "fc17db93885cf63988d625c532f7e4d119851a30db878146ed876e7f6f9a3e2b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "c266d5e20d613d83db05c97a658dc7d39f8d7e116a1aaf53ce3d0b6b57f6057a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "86a6aef1b5ccbc48292f29de70ba3a71d0e2d3197d802a5e4e533b640c8c7f3d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "20731ef48db660bf8f6ee38312baeb6e9ba9d9108f7ea0b4aea2ffde52ef5454",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "72f9a44529e9d075566d8552dd000ae76e9b625b7473709c8a993b2f570d3754",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "34d7f894d181d81008a060d599ef52c8af7b50c58f25b9af91c6657417f31e7e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "6d780250dec58762928cfd144030f65552e2b9c592f98a8d39074df5de892138",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "4bfe4efc11bd7e45c83707463302ba95f0d1da77",
        "d80bdf90037ca22415189742630c40fcc6217981930ad1def45318d0a561b698",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-3d56b7d0/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
