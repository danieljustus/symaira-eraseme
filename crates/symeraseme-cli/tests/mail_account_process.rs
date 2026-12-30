//! `mail-account` end to end (#1494): real CLI processes with a temporary home
//! and data directory and a local SMTP server. Only secret references are
//! stored, so no test reaches a keychain.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

const SECRET: &str = "dummy-mail-password";
const REFERENCE: &str = "env://TEST_MAIL_SECRET";
const USER: &str = "erika@example.test";

struct Sandbox {
    root: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        for directory in ["home", "data", "cwd"] {
            fs::create_dir_all(root.path().join(directory)).expect("sandbox directory");
        }
        Self { root }
    }

    fn file(&self) -> PathBuf {
        self.root.path().join("data").join("mail-account.toml")
    }

    fn run_with(&self, args: &[&str], variables: &[(&str, &str)], input: &str) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"));
        command
            .args(args)
            .current_dir(self.root.path().join("cwd"))
            .env_clear()
            .env("HOME", self.root.path().join("home"))
            .env("USERPROFILE", self.root.path().join("home"))
            .env("SYMERASEME_DATA_DIR", self.root.path().join("data"))
            .env("TEST_MAIL_SECRET", SECRET)
            .envs(variables.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("CLI process");
        // A refused command may exit before it reads anything.
        let _ = child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.as_bytes());
        let output = child.wait_with_output().expect("CLI output");
        let printed = [output.stdout.as_slice(), &output.stderr].concat();
        assert!(
            !String::from_utf8_lossy(&printed).contains(SECRET),
            "{args:?} printed the password"
        );
        output
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(args, &[], "")
    }

    fn set(&self, host: &str, port: u16) -> Output {
        self.run(&[
            "mail-account",
            "set",
            "--host",
            host,
            "--port",
            &port.to_string(),
            "--username",
            USER,
            "--password-ref",
            REFERENCE,
        ])
    }

    fn show(&self, variables: &[(&str, &str)]) -> Value {
        let output = self.run_with(&["mail-account", "show", "--output", "json"], variables, "");
        assert!(output.status.success(), "{}", stderr(&output));
        serde_json::from_slice(&output.stdout).expect("show JSON")
    }

    /// A local server without TLS needs the line the command never writes.
    fn without_tls(&self) {
        let mut text = fs::read_to_string(self.file()).expect("account file");
        text.push_str("tls = false\n");
        fs::write(self.file(), text).expect("account file");
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `script` gives the command a terminal. The host is refused after the
/// password was read, so nothing reaches a keychain.
#[test]
fn a_password_typed_at_a_terminal_is_not_shown() {
    let sandbox = Sandbox::new();
    let binary = env!("CARGO_BIN_EXE_symeraseme-rust");
    let arguments =
        "mail-account set --host bad@host --username erika@example.test --password-stdin";
    let mut command = Command::new("script");
    if cfg!(target_os = "macos") {
        command
            .args(["-q", "/dev/null", binary])
            .args(arguments.split(' '));
    } else {
        command.args(["-qec", &format!("'{binary}' {arguments}"), "/dev/null"]);
    }
    let mut child = command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", sandbox.root.path().join("home"))
        .env("SYMERASEME_DATA_DIR", sandbox.root.path().join("data"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("script");
    let mut stdout = child.stdout.take().unwrap();
    let mut shown = Vec::new();
    while !shown.ends_with(b"Password: ") {
        let mut byte = [0];
        let read = std::io::Read::read(&mut stdout, &mut byte).unwrap();
        assert_eq!(read, 1, "no prompt: {}", String::from_utf8_lossy(&shown));
        shown.push(byte[0]);
    }
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(format!("{SECRET}\n").as_bytes()).unwrap();
    std::io::Read::read_to_end(&mut stdout, &mut shown).unwrap();
    drop(stdin);
    child.wait().unwrap();
    let shown = String::from_utf8_lossy(&shown);
    assert!(shown.contains("must be a server name"), "{shown}");
    assert!(!shown.contains(SECRET), "the password was shown");
}

#[test]
fn an_account_is_set_shown_and_removed() {
    let sandbox = Sandbox::new();
    assert_eq!(
        sandbox.show(&[]),
        json!({"source": "none", "host": null, "port": null, "encryption": null,
               "username": null, "from": null, "password": null})
    );
    let output = sandbox.set("smtp.example.test", 465);
    assert!(output.status.success(), "{}", stderr(&output));
    let stored = fs::read_to_string(sandbox.file()).expect("account file");
    assert!(stored.contains(REFERENCE) && !stored.contains(SECRET));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(sandbox.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let account = json!({"source": "account", "host": "smtp.example.test", "port": 465,
        "encryption": "tls", "username": USER, "from": USER, "password": "reference"});
    assert_eq!(sandbox.show(&[]), account);
    let text = sandbox.run(&["mail-account", "show"]);
    assert_eq!(
        String::from_utf8_lossy(&text.stdout),
        format!(
            "source: account\nserver: smtp.example.test\nport: 465\nencryption: tls\nuser name: {USER}\nsender: {USER}\npassword: reference\n"
        )
    );

    // The variables decide alone when the host is set.
    assert_eq!(
        sandbox.show(&[
            ("SYMERASEME_SMTP_HOST", "smtp.environment.test"),
            ("SYMERASEME_SMTP_USER", "environment@example.test"),
            ("SYMERASEME_SMTP_PASSWORD", "env://UNSET_REFERENCE"),
        ]),
        json!({"source": "environment", "host": "smtp.environment.test", "port": 587,
            "encryption": "starttls", "username": "environment@example.test",
            "from": "environment@example.test", "password": "environment"})
    );

    for expected in [true, false] {
        let output = sandbox.run(&["mail-account", "remove", "--output", "json"]);
        assert!(output.status.success(), "{}", stderr(&output));
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result, json!({"removed": expected, "success": true}));
    }
    assert!(!sandbox.file().exists());
}

#[test]
fn a_refused_set_changes_nothing_and_echoes_no_password() {
    let sandbox = Sandbox::new();
    assert!(sandbox.set("smtp.example.test", 587).status.success());
    let before = fs::read(sandbox.file()).unwrap();
    let base = ["mail-account", "set", "--username", USER];
    let with = |more: &[&str], input: &str| {
        let output = sandbox.run_with(&[&base[..], more].concat(), &[], input);
        assert_eq!(output.status.code(), Some(1), "{more:?}");
        assert_eq!(fs::read(sandbox.file()).unwrap(), before, "{more:?}");
        stderr(&output)
    };

    // A new host without a password option keeps nothing.
    assert!(with(&["--host", "other.example.test"], "").contains("password is required"));
    // These are refused before the keychain is touched.
    assert!(
        with(&["--host", "a", "--port", "0", "--password-stdin"], SECRET).contains("--port must")
    );
    assert!(
        with(
            &["--host", "a", "--from", "nobody", "--password-stdin"],
            SECRET
        )
        .contains("--from must")
    );
    assert!(
        with(
            &[
                "--host",
                "a",
                "--password-stdin",
                "--password-ref",
                REFERENCE
            ],
            SECRET
        )
        .contains("either")
    );
    assert!(with(&["--host", "a", "--password-ref", SECRET], "").contains("secret reference"));
    assert!(with(&["--host", "a", "--password", SECRET], "").contains("unknown flag: --password"));
}

/// One sign-in and transaction; `auth` is the answer to `AUTH PLAIN`.
fn smtp_server(auth: &'static str) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let handle = thread::spawn(move || {
        let (socket, _) = listener.accept().expect("accept");
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        let mut io = BufReader::new(socket);
        let mut seen = Vec::new();
        let _ = io.get_mut().write_all(b"220 ready\r\n");
        let mut data = false;
        loop {
            let mut line = String::new();
            if io.read_line(&mut line).unwrap_or(0) == 0 {
                return seen;
            }
            seen.push(line.clone());
            let reply = if data {
                if line != ".\r\n" {
                    continue;
                }
                data = false;
                "250 stored"
            } else {
                match line.split_whitespace().next().unwrap_or("") {
                    "EHLO" => "250-localhost\r\n250 AUTH PLAIN",
                    "AUTH" => auth,
                    "*" => "501 aborted",
                    "MAIL" | "RCPT" => "250 ok",
                    "DATA" => {
                        data = true;
                        "354 go on"
                    }
                    _ => "221 bye",
                }
            };
            let _ = io.get_mut().write_all(format!("{reply}\r\n").as_bytes());
        }
    });
    (port, handle)
}

#[test]
fn test_sends_to_the_own_address_and_explains_a_failure() {
    let sandbox = Sandbox::new();
    let (port, server) = smtp_server("235 authenticated");
    assert!(sandbox.set("127.0.0.1", port).status.success());
    sandbox.without_tls();
    let output = sandbox.run(&["mail-account", "test", "--output", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        json!({"sent": true, "to": USER, "reason": null,
               "detail": "The server accepted the test mail."})
    );
    let seen = server.join().unwrap();
    let auth = format!(
        "AUTH PLAIN {}\r\n",
        STANDARD.encode(format!("\0{USER}\0{SECRET}"))
    );
    assert!(seen.contains(&auth), "the referenced password signs in");
    assert!(seen.contains(&format!("RCPT TO:<{USER}>\r\n")));

    let (port, server) = smtp_server("535 5.7.8 rejected");
    assert!(sandbox.set("127.0.0.1", port).status.success());
    sandbox.without_tls();
    let output = sandbox.run(&["mail-account", "test", "--output", "json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["sent"], false);
    assert_eq!(report["reason"], "auth");
    let detail = report["detail"].as_str().unwrap();
    assert!(detail.contains("user name or password"), "{detail}");
    assert!(detail.contains("app password"), "{detail}");
    server.join().unwrap();

    // Nobody listens on a port that was just released.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    assert!(sandbox.set("127.0.0.1", port).status.success());
    let output = sandbox.run(&["mail-account", "test"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains(&format!("127.0.0.1 on port {port} cannot be reached")),
        "{}",
        stderr(&output)
    );
}

#[test]
fn test_without_an_account_names_both_ways() {
    let output = Sandbox::new().run(&["mail-account", "test"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(text.contains("symeraseme mail-account set"), "{text}");
    assert!(text.contains("SYMERASEME_SMTP_HOST"), "{text}");
}
