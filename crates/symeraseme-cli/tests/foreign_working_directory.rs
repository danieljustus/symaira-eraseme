//! The working directory may be somebody else's checkout, so a file in it decides
//! nothing without consent. Post-cutover contract with no Go counterpart.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::json;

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

/// `.` and an empty entry in `PATH` mean the working directory.
#[test]
fn a_relative_path_entry_starts_nothing_from_the_working_directory() {
    let root = tempfile::tempdir().expect("test root");
    // A shell writes them: a concurrent test could inherit a descriptor of this
    // process, and Linux does not run a file that is open for writing.
    let written = Command::new("/bin/sh")
        .args([
            "-c",
            r#"for name in launchctl systemctl crontab security symvault; do
                printf '#!/bin/sh\necho "${0##*/}" >>"$HOME/started"\nexit 1\n' >"$name" &&
                    chmod 700 "$name" || exit 1
            done"#,
        ])
        .current_dir(root.path())
        .status()
        .expect("run sh");
    assert!(written.success());

    let params = json!({"name": "schedule_status", "arguments": {}});
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
    fs::write(root.path().join("request"), format!("{request}\n")).expect("request");
    let data = root.path().join("data");
    fs::create_dir(&data).expect("data directory");

    let started = |path: &str| {
        let run = |arguments: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
                .args(arguments)
                .current_dir(root.path())
                .env_clear()
                .env("HOME", root.path())
                .env("SYMERASEME_DATA_DIR", &data)
                .env("PATH", path)
                .stdin(fs::File::open(root.path().join("request")).expect("request"))
                .output()
                .expect("run symeraseme")
        };
        let output = run(&["mcp", "--stdio"]);
        assert!(output.status.success(), "{output:?}");
        // A reference in the account file is looked up by its program only, so
        // this test stays away from the keychain.
        for reference in ["keychain://a/b", "symvault://a/b"] {
            let account = format!(
                "host = \"127.0.0.1\"\nport = 1\nusername = \"u@example.test\"\nfrom = \"u@example.test\"\npassword = \"{reference}\"\n"
            );
            fs::write(data.join("mail-account.toml"), account).expect("mail account");
            let output = run(&["mail-account", "test"]);
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(error.contains("cannot resolve SMTP password"), "{error}");
        }
        let log = root.path().join("started");
        let names = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(log);
        names
    };

    // The same calls do start the programs behind an absolute entry.
    let names = started(root.path().to_str().expect("UTF-8 path"));
    let expected = if cfg!(target_os = "macos") {
        ["launchctl", "security", "symvault"].as_slice()
    } else {
        ["systemctl", "symvault"].as_slice()
    };
    for name in expected {
        assert!(names.contains(name), "{name} was not started: {names:?}");
    }
    for path in [".", ":"] {
        assert_eq!(started(path), "", "PATH={path}");
    }
}
