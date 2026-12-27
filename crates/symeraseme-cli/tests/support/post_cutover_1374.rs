//! Explicit expected-value transform for the post-cutover contract change
//! #1374 (see `docs/rust-port-contract-matrix.md`).
//!
//! The frozen Go records stay untouched. Go's real `schedule install` wrote
//! all three units with wrappers in `./schedules` under the working directory.
//! The CLI now installs only `tick`, with its wrappers in
//! `<data_dir>/schedules` and `<data_dir>` as working directory. The records
//! carry only digests, so the two files whose bytes changed are checked by
//! undoing exactly that one change and matching the recorded Go digest.
#![allow(dead_code)] // Each including test target uses a subset.

#[path = "post_cutover_launchd_log.rs"]
mod post_cutover_launchd_log;

use post_cutover_launchd_log::undo_log_directory;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The data directory a sandbox HOME of `<CASE>/home` resolves to.
pub const DATA_DIR: &str = "<CASE>/home/.local/share/symeraseme";

const AGENT_TICK: &str = "home/Library/LaunchAgents/com.symeraseme.tick.plist";

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recorded Go wrappers of the two units `schedule install` no longer
/// installs.
const RETIRED_WRAPPERS: [&str; 2] = ["symeraseme-poll.sh", "symeraseme-rescan.sh"];

/// The unit files of the two retired units per scheduler (cron keeps only
/// the wrappers).
fn retired_unit_files() -> Vec<String> {
    let mut names = RETIRED_WRAPPERS.map(String::from).to_vec();
    for unit in ["poll", "rescan"] {
        names.push(format!("com.symeraseme.{unit}.plist"));
        names.push(format!("symeraseme-{unit}.service"));
        names.push(format!("symeraseme-{unit}.timer"));
    }
    names
}

/// The MCP `schedule_install` response: Go reported `./schedules` and every
/// unit's files under the working directory `root`; the tool now writes only
/// the tick's files under `schedules` (`<data_dir>/schedules`). Exactly those
/// values are rewritten in the raw JSON-RPC line, which embeds the result as
/// escaped JSON.
pub fn mcp_install_response(recorded: &str, root: &str, schedules: &str) -> String {
    let output_dir = "\\\"OutputDir\\\":\\\"./schedules\\\"";
    assert_eq!(
        recorded.matches(output_dir).count(),
        1,
        "recorded OutputDir"
    );
    let mut updated = recorded.replacen(
        output_dir,
        &format!("\\\"OutputDir\\\":\\\"{schedules}\\\""),
        1,
    );
    for wrapper in RETIRED_WRAPPERS {
        assert!(
            updated.contains(&format!("{root}/schedules/{wrapper}")),
            "recorded {wrapper}"
        );
    }
    for name in retired_unit_files() {
        updated = updated.replacen(&format!("\\\"{root}/schedules/{name}\\\","), "", 1);
    }
    updated.replace(&format!("{root}/schedules/"), &format!("{schedules}/"))
}

/// The recorded Go file listing of a cron install without the retired
/// wrappers.
pub fn cron_install_file_names(recorded: &[String]) -> Vec<String> {
    for wrapper in RETIRED_WRAPPERS {
        assert!(
            recorded.iter().any(|name| name == wrapper),
            "recorded {wrapper}"
        );
    }
    recorded
        .iter()
        .filter(|name| !RETIRED_WRAPPERS.contains(&name.as_str()))
        .cloned()
        .collect()
}

/// Derives the expected file digests of a launchd install from the recorded Go
/// digests. `folded` returns the folded bytes the CLI wrote at a relative path.
pub fn launchd_install_files(
    recorded: &BTreeMap<String, String>,
    folded: impl Fn(&str) -> Vec<u8>,
) -> BTreeMap<String, String> {
    let go = |name: &str| {
        recorded
            .get(name)
            .unwrap_or_else(|| panic!("recorded Go install lacks {name}"))
            .clone()
    };
    let schedules = format!("{}/schedules", DATA_DIR.trim_start_matches("<CASE>/"));
    let mut expected = BTreeMap::new();
    for name in ["install.sh", "uninstall.sh"] {
        expected.insert(
            format!("{schedules}/{name}"),
            go(&format!("schedules/{name}")),
        );
    }

    let unit_path = format!("{schedules}/com.symeraseme.tick.plist");
    let unit = folded(&unit_path);
    let undone = undo_log_directory(&String::from_utf8_lossy(&unit), "__WRAPPER_DIR__");
    assert_eq!(
        digest(undone.as_bytes()),
        go("schedules/com.symeraseme.tick.plist"),
        "the generated tick unit differs from Go beyond its log directory"
    );
    expected.insert(unit_path, digest(&unit));

    let wrapper_path = format!("{schedules}/symeraseme-tick.sh");
    let wrapper = folded(&wrapper_path);
    let undone = String::from_utf8_lossy(&wrapper).replacen(
        &format!("cd '{DATA_DIR}'\n"),
        "cd '<CASE>'\n",
        1,
    );
    assert_eq!(
        digest(undone.as_bytes()),
        go("schedules/symeraseme-tick.sh"),
        "the tick wrapper differs from Go beyond its working directory"
    );
    expected.insert(wrapper_path, digest(&wrapper));

    let agent = folded(AGENT_TICK);
    let undone = undo_log_directory(
        &String::from_utf8_lossy(&agent),
        &format!("{DATA_DIR}/schedules"),
    )
    .replacen(
        &format!("<string>{DATA_DIR}/schedules/symeraseme-tick.sh</string>"),
        "<string>./schedules/symeraseme-tick.sh</string>",
        1,
    );
    assert_eq!(
        digest(undone.as_bytes()),
        go(AGENT_TICK),
        "the tick unit differs from Go beyond its wrapper path and log directory"
    );
    expected.insert(AGENT_TICK.to_owned(), digest(&agent));
    expected
}

#[test]
fn launchd_install_transform_is_narrow() {
    let plist = |scripts: &str, logs: &str| {
        format!(
            "<plist><string>{scripts}/symeraseme-tick.sh</string><string>{logs}/com.symeraseme.tick.log</string></plist>\n"
        )
    };
    let wrapper = |dir: &str| format!("#!/usr/bin/env bash\ncd '{dir}'\n\nexec tick\n");
    let mut recorded = BTreeMap::new();
    for name in ["install.sh", "uninstall.sh"] {
        recorded.insert(format!("schedules/{name}"), digest(name.as_bytes()));
    }
    recorded.insert(
        "schedules/com.symeraseme.tick.plist".to_owned(),
        digest(plist("__WRAPPER_DIR__", "/tmp").as_bytes()),
    );
    recorded.insert(
        "schedules/symeraseme-tick.sh".to_owned(),
        digest(wrapper("<CASE>").as_bytes()),
    );
    recorded.insert(
        AGENT_TICK.to_owned(),
        digest(plist("./schedules", "/tmp").as_bytes()),
    );
    let installed = format!("{DATA_DIR}/schedules");
    let written = |path: &str| -> Vec<u8> {
        if path == AGENT_TICK {
            plist(&installed, &installed).into_bytes()
        } else if path.ends_with(".plist") {
            plist("__WRAPPER_DIR__", "__WRAPPER_DIR__").into_bytes()
        } else {
            wrapper(DATA_DIR).into_bytes()
        }
    };
    let expected = launchd_install_files(&recorded, written);
    assert_eq!(expected.len(), 5);
    assert_eq!(
        expected[AGENT_TICK],
        digest(plist(&installed, &installed).as_bytes())
    );
    // Any other difference in the wrapper is not absorbed by the transform.
    let changed = std::panic::catch_unwind(|| {
        launchd_install_files(&recorded, |path: &str| {
            let mut bytes = written(path);
            if path != AGENT_TICK {
                bytes.extend_from_slice(b"extra\n");
            }
            bytes
        })
    });
    assert!(changed.is_err());
}

#[test]
fn mcp_install_transform_is_narrow() {
    let recorded = r#"{"result":{"content":[{"text":"{\"OutputDir\":\"./schedules\",\"Files\":[\"<R>/schedules/crontab.txt\",\"<R>/schedules/symeraseme-poll.sh\",\"<R>/schedules/symeraseme-rescan.sh\",\"<R>/schedules/symeraseme-tick.sh\"]}"}]}}"#;
    assert_eq!(
        mcp_install_response(recorded, "<R>", "<R>/data/schedules"),
        r#"{"result":{"content":[{"text":"{\"OutputDir\":\"<R>/data/schedules\",\"Files\":[\"<R>/data/schedules/crontab.txt\",\"<R>/data/schedules/symeraseme-tick.sh\"]}"}]}}"#
    );
    let names = ["a", "symeraseme-poll.sh", "symeraseme-rescan.sh", "b"].map(String::from);
    assert_eq!(
        cron_install_file_names(&names),
        ["a", "b"].map(String::from)
    );
}
