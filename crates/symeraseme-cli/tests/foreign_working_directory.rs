//! The working directory may be somebody else's checkout, so a file in it decides
//! nothing without consent. Post-cutover contract with no Go counterpart.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const CONSENT: &str = "SYMERASEME_PROJECT_CONFIG";
const NOTE: &str = "note: ignoring .symeraseme.toml in this directory; if it is yours, set SYMERASEME_PROJECT_CONFIG=true to use it\n";

fn status(home: &Path, cwd: &Path, environment: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .arg("status")
        .current_dir(cwd)
        .env_clear()
        .env("HOME", home)
        .env("SYMERASEME_IDENTITY_MASTER_KEY", "07".repeat(32))
        .envs(environment.iter().copied())
        .output()
        .expect("run symeraseme")
}

/// Whether the database at the default place is encrypted.
fn encrypted(home: &Path) -> bool {
    fs::read(home.join(".local/share/symeraseme/symeraseme.db"))
        .expect("database at the default place")
        .starts_with(b"SYMERASEME_ENC")
}

#[test]
fn a_project_file_needs_consent() {
    let root = tempfile::tempdir().expect("test root");
    let home = root.path().join("home");
    let project = root.path().join("project");
    fs::create_dir_all(home.join(".config/symeraseme")).expect("own configuration directory");
    fs::create_dir(&project).expect("project directory");
    fs::write(
        home.join(".config/symeraseme/config.toml"),
        "encrypt_db = true\n",
    )
    .expect("own configuration");
    let own = status(&home, &home, &[]);
    assert!(own.status.success() && encrypted(&home));

    fs::write(project.join(".symeraseme.toml"), "encrypt_db = false\n").expect("project file");
    let ignored = status(&home, &project, &[]);
    assert!(encrypted(&home), "a foreign file decrypted the database");
    assert_eq!(ignored.stdout, own.stdout);
    assert_eq!(String::from_utf8_lossy(&ignored.stderr), NOTE);

    // A decision is not commented on, and a mistyped one is no consent.
    let refused = status(&home, &project, &[(CONSENT, "false")]);
    assert!(refused.status.success() && refused.stderr.is_empty() && encrypted(&home));
    let mistyped = status(&home, &project, &[(CONSENT, "perhaps")]);
    assert!(!mistyped.status.success() && encrypted(&home));

    let allowed = status(&home, &project, &[(CONSENT, "true")]);
    assert!(allowed.status.success() && allowed.stderr.is_empty());
    assert!(!encrypted(&home), "the user's own project file counts");
}

/// The daily job and the app do not see a variable that was set in a shell.
#[test]
fn only_an_explicit_setting_decrypts_the_database() {
    let root = tempfile::tempdir().expect("test root");
    let run = |environment: &[(&str, &str)]| {
        let output = status(root.path(), root.path(), environment);
        assert!(output.status.success(), "{output:?}");
        encrypted(root.path())
    };

    assert!(run(&[("SYMERASEME_ENCRYPT_DB", "1")]));
    assert!(run(&[]), "a missing setting decrypted the database");
    assert!(!run(&[("SYMERASEME_ENCRYPT_DB", "0")]));
    assert!(!run(&[]), "a plain database stays plain");
}
