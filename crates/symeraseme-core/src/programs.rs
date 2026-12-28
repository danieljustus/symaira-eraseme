//! Finds the programs that Symaira EraseMe starts by name.

use std::path::{Path, PathBuf};

/// Go's `exec.LookPath`: the first match in `PATH`, but nothing when that match
/// comes from a relative entry such as `.`, because the working directory may be
/// somebody else's checkout. Only `PATH` counts. `std::process::Command` alone
/// would accept such an entry, and without a `PATH` it would search a system
/// default.
pub fn look_path(name: &str) -> Option<PathBuf> {
    let directories = std::env::var_os("PATH")?;
    std::env::split_paths(&directories)
        .map(|directory| directory.join(name))
        .find(|program| is_executable(program))
        .filter(|program| program.is_absolute())
}

pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}
