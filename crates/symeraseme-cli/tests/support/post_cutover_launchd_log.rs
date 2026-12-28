//! Explicit expected-value transform for the post-cutover contract change
//! "the scheduler logs next to its wrapper" (see
//! `docs/rust-port-contract-matrix.md`). The frozen Go records stay untouched.
#![allow(dead_code)] // Each including test target uses a subset.

/// What Go wrote into a launchd unit or its `install.sh`, and what is written
/// now.
pub const CHANGES: [(&str, &str); 4] = [
    (
        "<string>/tmp/com.symeraseme.",
        "<string>__WRAPPER_DIR__/com.symeraseme.",
    ),
    (
        ".err</string>\n",
        ".err</string>\n    <key>Umask</key>\n    <integer>63</integer>\n",
    ),
    (
        "DEST=\"$HOME/Library/LaunchAgents\"\nmkdir",
        r#"# Escaped for XML, then for the sed replacement below.
UNIT_DIR=$(printf '%s' "$SCRIPT_DIR" | sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g; s/[\&|]/\\&/g')
DEST="$HOME/Library/LaunchAgents"
mkdir"#,
    ),
    (r#"|$SCRIPT_DIR|g" "$plist""#, r#"|$UNIT_DIR|g" "$plist""#),
];

/// Undoes the change, so every other byte is still compared with the recorded
/// Go file. `directory` is the wrapper directory a unit names.
pub fn undo(written: &str, directory: &str) -> String {
    CHANGES.iter().fold(written.to_owned(), |text, (go, now)| {
        text.replace(&now.replace("__WRAPPER_DIR__", directory), go)
    })
}
