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
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "4951250720eba4f51d35c44134c65d453bdc2e0f9425220170e52e3ab88502ec",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "128f696a12e8624680f847ff67a676f99ad68661c5cb752facbe99dc9358d98e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "c3d8be808e28ea79a2f36c83d85d59d0bd5791edcef83b67b97cde533c7357db",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "9586676f1799e7dd69c6d0cb8cd830f3397253a0b7022c0f86fb602f8037100c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "7a8b14a8f64dbfc62242d9c65b84ac90a59eea96969f7303fac3ef7d57742ab6",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "7b1467293796e87e3c0386e2c3627fc6d50e4d2bdc41e7f71189a06bbdc5579f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "0140f4ce03410f87d5c23c2d998715a196807ff919adf643de447461fbb4bdb3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "9a3131e2f51c9e1f2b310b1c41014f5f79cec3f963587f3049d3d2a04b52f049",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "b3b8a94df2aed8e4c770eb521b864aa965b685da8281b64a4f07b21e840b6662",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "836c0713c67a41114e34341424a9bfa927e8bfe627b9e0f7362253650c107f11",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "eac52abf7bf5b777d9afd9a5449b8f407c2b745e4f2117f6daf390c3f2ddd746",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "49ec609a7572f3becebec1e9d0c1ef4070b9893147e6fe6dfe9f7569ea88ecc3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "5ce9f1a033c2734296138a75883f4d32a78ca97937a8950e77a6ad7c317bb29f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "b23e1b0b213ffe220849443b59e5901870da30880d15ecb57e9a1069015686a2",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "1bc771cbb12bb8e70bd2295547275db8602a275bc531be6d0eb678818af48bba",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "9c75ca4adc6e14dafa0069110a7105eaf2b912526f1dbe2c6362ad74161dab5b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "dcd31a105d0681d80af60befce4e7c4eed2bdf959c206e43845d26e37991d229",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "6bd26c81058e268ac4f0e0c3a6e5fba7d962afdb0b8f277f9c7a1a998191eeb6",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "893edaa691f327c0783b28f58cf7640465dd02ea204f54234bf11cd453daca60",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "48b172395f80feb883768fcff6c4b5433762430d109bf66d9889842f43e90d61",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "ca2932aca9dffaceda4aeaf2b70b60e82a92dc18",
        "f21357be5c7117dece8384035d6274aa27d56e23bd191783059c3d3f19062899",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-84dc536c/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
