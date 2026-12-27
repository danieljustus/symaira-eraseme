//! Explicit expected-value transform for the post-cutover contract change
//! "the scheduler logs next to its wrapper" (see
//! `docs/rust-port-contract-matrix.md`). The frozen Go records stay untouched.

/// Undoes the log directory of a written launchd unit, so every other byte is
/// still compared with the recorded Go unit. `directory` is the wrapper
/// directory the unit names.
pub fn undo_log_directory(unit: &str, directory: &str) -> String {
    unit.replace(
        &format!("<string>{directory}/com.symeraseme."),
        "<string>/tmp/com.symeraseme.",
    )
}
