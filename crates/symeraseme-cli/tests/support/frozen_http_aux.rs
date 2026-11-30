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
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "57d54caa19522847a05b38947e732a8b55619e618f99ed4d617b46be4aa49283",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "0ad75bd851d48c1f741a5d957b09b857f08dba202dd8e536ae358e07b1c25d08",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "bc2bf49e2ce3a0dbcb786c0d4cf271ffde3099b33b045a112d0e85812d7110b3",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "188aa2800e98d9e967544927b10211b9029b4c3256a1bbdf3b5c01310c16a1e8",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "f1d353a5db56bcee6eb7057c41330b548c58e204c80e5bbd78814d07d824b7a4",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "bb1e95c1a9a87beb356865504850bb4eef996495de4bbdd12ec04dd143359c7c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "66d5843ccc0664dd22295db94d8310aca05919a11b30db2ae2a527cd1e4076a7",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "9ab90b2f4600037564dc5cb2bcd777389bfe47081741b82948dbc7f0192a9225",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "ce9d9428b807a969a9c0053215bd54981d40b1fbc1b8dfaa33677959667ec353",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "bf42c234416b2759bccfa490f8bafb010549fdd63f5894b4d11198f71c799b85",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "172b07d229bd854194f3490c625e69e90db3f6c22e6cf969bc7de6b049fcd877",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "7dae1b7dd1c4ddaaded1091ee8083d3365542afe4c2c02e00ee33af483a89d68",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "cfc5fe9a1fe6a8c71e21e6a5b99a5a8fba7fea9c87ff5bab265bb1b5e8f5cfd9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "21ebf2a0af19dfacf81c21c43f073518839f9adf51a6b1071187b4ab4141565c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "5d17d0e36addf8a85567461312f333c82d98f32f06a85b9a50934a35d0d4d9d9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "83fbe30f8724a09f1ce6a610dbd8803f8a1edad1aa6d0fc9e5e63a4b17a49517",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "b4e39dfa18847a7c1fa091a1d359cdc40036af41438e8e3f98fdc87efd4b972d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "a3e4410128155124b734c6e67ae86d0e187e6ec7cdfa3392cf54c793b0488c56",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "07d745635f6dcb024d9ecec036b4639f7f8c26de29473c0d7d4b4ea7f9328a00",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "5d9fb364f7bd34a1afc449ea824ffbb8d0086904430eae618d1197c1351afe13",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "f5d1c740e71727e855fd34aee645d673c96a07ab",
        "774304924f4ad7e4d4d2331c3107ee1361d06ab075ca287d6b14ac82ebfdfe04",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-9bc878c3/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
