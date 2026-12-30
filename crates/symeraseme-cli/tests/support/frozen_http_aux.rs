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
        "890150305a623a952473243782b2fdc41b816e70",
        "fb02c72543e5b50b6e8eca179df12279f74961acdda081e2ae313dbb3998e40f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "4c6f7d1d6e6b8b9f9b05a029c00127c9a25ae35756b295e775b302d741eb00f3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "91b6b2a1bc850e3697168f3e860aa3b70a831d432c880c559345cc5ed582a47e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "890150305a623a952473243782b2fdc41b816e70",
        "780eb49d9726336a9863e6b965f5271fd46060cf4f882f6c71936ee0df5dab2e",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "890150305a623a952473243782b2fdc41b816e70",
        "859c1626bfe81463b791eab40069b4921588ade9bbef55ee9b93546843d394e4",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "890150305a623a952473243782b2fdc41b816e70",
        "06fce656b2fd990aacf336cb3acfe3bc766e95e3d3e74f7cf83f6f54b884ff27",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "462b9e9e9367e2c88c64877471c8194489b575d43c00115574d91aca6c4553f0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "c985c2b4e7b18f70e22cd5d7fb3e56911444d2ed57c0753fe94ecd7f83162d42",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "c4f867ed3876e2436df9b9f120287f642cf12271ec6b4dbf8cf97067b14066f0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "3d3e6ef6155a3c4421b559010ed1bb365253e8b113534946f9e37bcf9b872535",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "890150305a623a952473243782b2fdc41b816e70",
        "4f4cf24b0fe9b72a1d96f05d4fe6d3f49fa71005267df4e7866fd1e0f025258b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "890150305a623a952473243782b2fdc41b816e70",
        "4e59e640527c2cb28bbd48c2b23aa874f9c2eed3eca9a406e6748de49fa3dc32",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "890150305a623a952473243782b2fdc41b816e70",
        "d2005d1eb50c8554701718e8687fecb35033d65507b548d4ed9eb1b82c945d17",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "225ab289f98ffad541d72cf63462b6328f9eec07b3628a65f18c92db39d84a3f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "b40fb6be98445f894cc9521af4fdc17446dfa2d00c036973ea4771aba8053fc1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "07369c263714f27f7d601e987dbbe1575b1689791a19739fe6e5612906508e8d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "d359dfd8e9615ecf5d058afb4338612fe42172326162e715c584f470c5147e91",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "890150305a623a952473243782b2fdc41b816e70",
        "5f28f7d33b16c5ca073c01bf201803fee4cc46f9a42c41a2f088e35986351fd0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "890150305a623a952473243782b2fdc41b816e70",
        "10a5c01dcf1129579e85895b371829729ec7243eb953e11d0d270fbde17f0300",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "890150305a623a952473243782b2fdc41b816e70",
        "ead87763f5235d670b038f49370980e0e1696b87eee1d76bc1d3d3d9e4c73b51",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "890150305a623a952473243782b2fdc41b816e70",
        "73a4a82c2724b6b963dde15efe2a5ea38cabf403beb2bf5ca4cf28fb8918de20",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-b712c8fb/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
