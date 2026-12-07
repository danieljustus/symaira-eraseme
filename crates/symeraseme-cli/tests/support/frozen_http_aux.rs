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
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "1e03c9a6634990ff1ebaf8fd792807de74d91546f2aba5e70c4cd59189df29ab",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "b7f3dc4050390f5d220ba19ba11838ac08a1ed1c283f412c7eda53117eb94a39",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "78aedefd2bed9c11f7d7e94001a12cf11c4dba7e55d47f087b95c70e178a6eaf",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "1094088794a9098801f40c2277055bf5cf9506e7ee162534e7afaee41d66a109",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "2c996fde03f82914a6e1d152f3229296447ef9fb228a0c0c0942b0ca59f27b50",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "ec3aa41d3e28e9d15a76e966f2740cc24f6922b7405d4958740b3ff74baa6048",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "1ed42fb3acb370d24fc5edc46730815233ab87944f85bdeb9b8f343b0df4b239",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "3983579beb180e8583a2a9c8be2bd625dde3f0b16dfe21c46a2bf770495e3f4d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "cf745ad89eee79b98f5c454601ca3fa52ebdecabd61aa54975a57414bf1bb7d6",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "c9afe016e023851b65cf79e7ef8304c9a86b41847970761fa0b31718e4ef26ab",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "71834d96ac4b92d9fe2a7031c64265f111b7b710a6b7486474898fce6bccbf8f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "9629ed6111058d213be74c3ec5403c46f36b1aba917abc4a8ea66cf7906f7ae1",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "2d4da2df17fd1976dc4193f19c4d88ab326f38c493897930c63aa6720da67100",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "2e6c5acacaeddb166f9403332d9bd0aa6dc197e32bebaa51c7f765d80b978f11",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "5cbd71f33327aef75977447e4fb4ff6805ad50a44e5dbaa74fdcec39a2d3529d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "0d32cbd4e51fcaf175eb08fb67b45fa975b6448fb153d1b60f2d1534b9da8e0c",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "9b4872ffb7931e4e40f88b5deb9432ee7fda48892690bb5d73af00a91375db3b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "817f450037b8b602c4d8640258488e57a110beb593afefcefa6239ca2ec03314",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "25ebe4b3a92743b69471aec081c4692953d4740cbcc4e4707eac898f37eb4599",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "8e20a56dae7f7e4a698aa13e658ae273cab666272bef7b2ef8a6050e596a3c0b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "0ae903afd4e23ecac34f4af4dac5bcffc43b6813",
        "14e8614abea292db410df1fe374bfdd357f85ab4bd75b0a63b6f7e70da04ca25",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-cbb18d50/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
