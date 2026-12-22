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
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "389006daff8df728fd4ef551d2cb8bac35ec3ba6c4d95918b7175df05a265e78",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "131d5f06f7296fd8e4548e0cda03c7384d25af2ab60b5aac83e1a88352534f3b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "1e7ae2c85073b8b111a3ddea3d32d4599f32f4338ed21e7c547af94f3ee4ab54",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "49814ea5d5d87cc2efc34022ce2faeb066c3486d2bad111406a8323bdc8a5ab0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "7e2f14f784e0a987cad1bf3c922b355e0b3ed48e0dfc1ad4706770dce9d68873",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "871979daaf133a27a9423eccc39e1bfd0757724ab33f1fca8a6db8d0a53d7fdb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "fd868676279abe09b79e9e44f5e6f854c41b587649f82a200c8ed52d1de65a59",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "27e566ca4031038ee57b0e189115cc00c9be5b2f7f5f326b417a4e973b719468",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "537a895786311b80f88f94702e45614e8a8607dfb50ae6ae75ac31bfde86d249",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "d8259c0f4b9515ad513b9b0393a4fa625b1796171c68f1e3c4a65fb00394c7a6",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "ace0d00ba23b443d4690b15bc93b586ef9d34bafcbf438b68f078d1393f04c2f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "1a7dc2a8b156799456293a7ce071fbf5c1ba422a2d3c9c5663adff775d61e811",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "17694ced432449a694aa18960a903cc7607385fc1a765266a564e08b6d337f55",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "ea15a0c24ff71c558184c3ca98d42db9d64b491bb4411f346f2c0a41888feeeb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "2bfd5f01c03fdaf63ccbfd3027729cbfe3bc2d33cdf6989ea64f3e3ba2f048a1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "314fdf67ec2ebb4b93f694a178da02b6de6b8ca4ac2565aa4217857ae97dbc00",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "d7c28d7de1a203a85d6f483624a2157c59b2bc553009e9040f899182f2d61493",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "9ad5819143e82d4c9131ada4f4d6ace92031d5688645f3ca1d8185b62b1b6ddb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "08bc41fd14b2ad994f223b77e833d08c96ddaef5a8def63145053dbc3f0655dc",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "50b8d28f6398927e75a090c1c83c1a7bfd99ee4a0b41a4b5dce999a5acb6bff9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "68ea247af36d61f6356242feb6ee7590ebbfeafc",
        "7eba800106a9d4ca18a2eebce6a6dd9b18e597096349371be875f9ade68ea051",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-93c7bb6e/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
