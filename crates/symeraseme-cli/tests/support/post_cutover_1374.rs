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
    for name in ["com.symeraseme.tick.plist", "install.sh", "uninstall.sh"] {
        expected.insert(
            format!("{schedules}/{name}"),
            go(&format!("schedules/{name}")),
        );
    }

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
    let undone = String::from_utf8_lossy(&agent).replacen(
        &format!("<string>{DATA_DIR}/schedules/symeraseme-tick.sh</string>"),
        "<string>./schedules/symeraseme-tick.sh</string>",
        1,
    );
    assert_eq!(
        digest(undone.as_bytes()),
        go(AGENT_TICK),
        "the tick unit differs from Go beyond its wrapper path"
    );
    expected.insert(AGENT_TICK.to_owned(), digest(&agent));
    expected
}

#[test]
fn launchd_install_transform_is_narrow() {
    let plist = |path: &str| {
        format!("<plist><array><string>/bin/bash</string><string>{path}</string></array></plist>\n")
    };
    let wrapper = |dir: &str| format!("#!/usr/bin/env bash\ncd '{dir}'\n\nexec tick\n");
    let mut recorded = BTreeMap::new();
    for name in ["com.symeraseme.tick.plist", "install.sh", "uninstall.sh"] {
        recorded.insert(format!("schedules/{name}"), digest(name.as_bytes()));
    }
    recorded.insert(
        "schedules/symeraseme-tick.sh".to_owned(),
        digest(wrapper("<CASE>").as_bytes()),
    );
    recorded.insert(
        AGENT_TICK.to_owned(),
        digest(plist("./schedules/symeraseme-tick.sh").as_bytes()),
    );
    let written = |path: &str| -> Vec<u8> {
        if path == AGENT_TICK {
            plist(&format!("{DATA_DIR}/schedules/symeraseme-tick.sh")).into_bytes()
        } else {
            wrapper(DATA_DIR).into_bytes()
        }
    };
    let expected = launchd_install_files(&recorded, written);
    assert_eq!(expected.len(), 5);
    assert_eq!(
        expected[AGENT_TICK],
        digest(plist(&format!("{DATA_DIR}/schedules/symeraseme-tick.sh")).as_bytes())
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
