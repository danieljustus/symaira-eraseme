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
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "4d7e5d4d0c70f2f43b3db82e029321c7b83f519253a397b7a228b0ef0f5fe554",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "12aca887d863e81a36e3c8054773c5f3dfd67b2911d07ca6eb69f357f24266b1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "23d82617564418db8b7dfddb00219a06e5e6a08f8fb43b80cd7cb231c757e695",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "119b3e74117f5432ebd6eb77ad1701588cac60a6561f314ea6385162406dc157",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "6537a3afa85d892025e845f6db8eeb58f9af33c8775f045b8bb348b0860585a3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "f9b956868d48b2765654de92aa9897cec329a0e410902e4e8b78d7e55af91adb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "7ba3667f0782413acb0b6d64a6d9c556efcd6c260c0fffcb8e869cda8f394c14",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "e5fd76cae278eaa3304560dc80e58dedc14be89052cbd510c85755d878f49c4f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "ee6f38e0e7e7571021bed1c6ffd294477898d643921f56d220e1f5dadfd6d194",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "3737290cae4eca437f6607ada1a56c0ae5a1fa072beb7711e6951bf2b0505d23",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "7bd48b7196d64f7f94f1bd22ddac4e274d5fb598d1dc1d061dcaa22269fbb305",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "4d0c12a60155723499a9dbc8c28ac6be3e0677aeb4b63a1bd8368282c16907b0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "659080d41b78a03ce9e1a86a4d21b3e9f9dea06affe88d4f1093dba53092c9ba",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "81abd2a933d3fc2687eee3f440d8e0adbc6072fc01a51d546bd69fc0fabfcd71",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "cdd676e2dfd0582c11d2ba513fb2f00e78d5c7ab0d6da4e836588ba98c5810bb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "765b1d8fe03a9a37028c28ab27d03cfa1c7213f1b84a5110234c1f0989298fa1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "99569a9263c21e24af7867c23ae596e8a6f598d51849af215b174bb873c5bada",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "d57406dbe8bd50f32d68dd43d395f1828273cf1dde9eb91a31ba5d982cbbbaea",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "d1e4ab1a9e317a9edf72e4e5a4d7084d50d12997b371889a273315c0929c2a7a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "ae6f16abf3f0a7ec855f90cf1e62e70d98eaa56f6afee0acd83a61917005811d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "16c49f3ecae7ecb233265be77eeb376449c6f930",
        "f920a2ec565dcefec7197830aa6950f0cbc34bb74bff07aae71d829295afd747",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-98bbc187/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
