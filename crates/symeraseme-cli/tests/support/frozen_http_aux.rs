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
        "36aad37729890573e780b82590e78ced5855b9d3",
        "f74ba905b5bfa6dfd58a5edb46f9b64e1f491113b3dad8bf7bbcdf9458fe9a89",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "c1a8428427d2f8c2794123bf09c2646415dfb3f184af9fec690571ea045854f4",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/arm64",
        "native_bind_failures_match_checked_out_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "f03c90ebdb7e4a5cfe9ef414b4b98cf9bedd06ad95b45c58a63906a664aa8452",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "5a3bb1d03886b44e25c519a1422c62bf8504015c62e3c8da00270ee0ae419f82",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "97e11ee1880bdb2ab427633d1b8268a8a111fb5e8eb0e85ba5fe6875bea47725",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "d991bce0ef7e3232abc626a64dd6d781711c26e74861ea625bd1b089c0376303",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/arm64",
        "unavailable_local_address_error_matches_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "6bdbcf348d7e76a517a871a1cab351371087019c944144cd376a3ce691feb3f9",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-arm64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "327ac5d935da0bce73cdba8c66fd4d88662f55ae15bcf4d71c863f5e65016a3f",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "a2842a4a729bffe8dfe7c3c14c091bf945af71e9ae3abadd277bdd14c2ec14d2",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "linux/amd64",
        "native_bind_failures_match_checked_out_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "d222232a6f13658451a46909811ae2905070da13a5bf9c9dd39c135791eedf4b",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "linux/amd64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "798ff262a42ad8d6d95280245dc36777f012b8595893aff87a3f4c7d8fbe2a9a",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "linux/amd64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "a78f19bbe34eaf64c95274c4878c2ee2867e0bc4aad9a8e51ecb47257b4c57ac",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "linux/amd64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "00c80f6a6f1ca80c4d066bc01d04b8e54627d777de787d2aca4c6f8e6e54508d",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "linux/amd64",
        "unavailable_local_address_error_matches_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "cefaff79a0dbd7152a39dc6d5909f46bac4bb2c21ba07b1e4e42a98ddbeabf98",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/linux-amd64/unavailable_local_address_error_matches_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_and_reaps_host_agent_like_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "536fbed9aa5dac57b1ac2f9317d30a12a70035e5eda2a786916cd76305b311b7",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/live_http_disconnect_cancels_and_reaps_host_agent_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "live_http_disconnect_cancels_provider_request_like_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "dd0e17b0be1d52d8f68b75337f3cc8475e317eab1c380ddd2d6b068c297429cf",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/live_http_disconnect_cancels_provider_request_like_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "native_bind_failures_match_checked_out_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "c82d71051f0dcee40aafd1f893cd17c7e1db779da9266350c246701363227e54",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/native_bind_failures_match_checked_out_go.json"
        ),
    ),
    (
        "darwin/arm64",
        "obs_text_origin_rejection_matches_go_and_rust_processes",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "26ea9600bb6fa0b95540b3000aa0ac5bf18f256fa40aa24560b514cf0e0d9ed0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/obs_text_origin_rejection_matches_go_and_rust_processes.json"
        ),
    ),
    (
        "darwin/arm64",
        "occupied_bind_error_matches_go_for_ipv4_and_ipv6",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "8ef28f817e0990123b5fd1755b8d713dcac9e7752da88a150a727a976a614f33",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/occupied_bind_error_matches_go_for_ipv4_and_ipv6.json"
        ),
    ),
    (
        "darwin/arm64",
        "startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "4849d2395155da2f326a5f09c29e50e4131872620fa10c79da321335d56aa1d0",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/startup_handoff_reselects_a_stolen_candidate_and_rejects_stale_readiness.json"
        ),
    ),
    (
        "darwin/arm64",
        "unavailable_local_address_error_matches_go",
        "36aad37729890573e780b82590e78ced5855b9d3",
        "96d97d1ee350693f0a27f0cd28fdedf4c9687373a6c0f69f1d30758d758f36bb",
        include_bytes!(
            "../../../../tests/fixtures/go-frozen/refresh-29110de6/http-aux/darwin-arm64/unavailable_local_address_error_matches_go.json"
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
