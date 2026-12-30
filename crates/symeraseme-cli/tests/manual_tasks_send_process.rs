//! `manual-tasks send` end to end (#1375): a real CLI process ticks a due
//! request, previews the reminder, refuses to send without consent and then
//! sends it through a local SMTP server, threaded to the original request.
//! `plan execute` (#1376) sends a planned request's letter the same way.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use symeraseme_core::storage::{EventType, Repository, Source, Store};
use time::OffsetDateTime;

const MASTER_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const ORIGINAL_ID: &str = "<orig-1@example.test>";
const BROKER_ADDRESS: &str = "privacy@broker.test";

struct Sandbox {
    _root: tempfile::TempDir,
    home: PathBuf,
    data: PathBuf,
    cwd: PathBuf,
}

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_symeraseme-rust"))
}

fn run(sandbox: &Sandbox, args: &[&str], smtp_port: Option<u16>) -> Output {
    let mut command = Command::new(program());
    command
        .args(args)
        .current_dir(&sandbox.cwd)
        .env_clear()
        .env("HOME", &sandbox.home)
        .env("USERPROFILE", &sandbox.home)
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .env("SYMERASEME_DATA_DIR", &sandbox.data)
        .env("SYMERASEME_IDENTITY_MASTER_KEY", MASTER_KEY);
    if let Some(port) = smtp_port {
        command
            .env("SYMERASEME_SMTP_HOST", "127.0.0.1")
            .env("SYMERASEME_SMTP_PORT", port.to_string())
            .env("SYMERASEME_SMTP_FROM", "erika@example.test")
            .env("SYMERASEME_SMTP_TLS", "0");
    }
    command.output().expect("CLI process")
}

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "command failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).expect("UTF-8 stdout")
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

/// A profile, one German email request sent 21 days ago and a non-dry tick,
/// which queues its first reminder as manual task #1.
fn sandbox() -> Sandbox {
    let root = tempfile::tempdir().expect("temp dir");
    let sandbox = Sandbox {
        home: root.path().join("home"),
        data: root.path().join("data"),
        cwd: root.path().join("cwd"),
        _root: root,
    };
    for directory in [&sandbox.home, &sandbox.data, &sandbox.cwd] {
        fs::create_dir_all(directory).expect("sandbox directory");
    }
    ok(&run(
        &sandbox,
        &[
            "init-profile",
            "--full-name",
            "Erika Example",
            "--email",
            "erika@example.test",
        ],
        None,
    ));
    let store = Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    let repository = Repository::new(&store);
    repository
        .create_campaign("reminders", "initial", "")
        .expect("campaign");
    let request = repository
        .create_removal_request(
            "broker-a",
            "email",
            "reminders",
            "DE",
            "gdpr-art17.de.md.j2",
            "",
        )
        .expect("request");
    let now = OffsetDateTime::now_utc();
    store
        .append_and_project(
            request,
            &EventType::Planned,
            &object(json!({
                "broker_name": "Broker A",
                "channel": "email",
                "endpoint": BROKER_ADDRESS,
                "template": "gdpr-art17.de.md.j2",
                "locale": "de",
                "expected_response_days": 45
            })),
            &Source::System,
            now - time::Duration::days(22),
        )
        .expect("planned");
    store
        .append_and_project(
            request,
            &EventType::Sent,
            &object(json!({
                "to": BROKER_ADDRESS,
                "template": "gdpr-art17.de.md.j2",
                "message_id": ORIGINAL_ID
            })),
            &Source::System,
            now - time::Duration::days(21),
        )
        .expect("sent");
    drop(store);
    let tick = ok(&run(&sandbox, &["tick"], None));
    assert!(
        tick.contains("send_reminder queued as manual task #1"),
        "{tick}"
    );
    sandbox
}

fn task_status(data: &Path) -> String {
    Store::open(data.join("symeraseme.db"))
        .expect("store")
        .connection()
        .query_row("SELECT status FROM manual_tasks WHERE id = 1", [], |row| {
            row.get(0)
        })
        .expect("task")
}

/// One SMTP transaction without TLS or AUTH; returns every client line.
fn smtp_server() -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    listener.set_nonblocking(true).expect("nonblocking");
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(20);
        let socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "SMTP client did not connect");
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("accept: {error}"),
            }
        };
        socket.set_nonblocking(false).expect("blocking");
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        let mut io = BufReader::new(socket);
        let mut transcript = Vec::new();
        reply(&mut io, b"220 synthetic SMTP ready\r\n");
        loop {
            let line = read_line(&mut io);
            if line.is_empty() {
                break;
            }
            transcript.push(line.clone());
            match line.trim_end() {
                command if command.starts_with("EHLO") => {
                    reply(&mut io, b"250-localhost\r\n250 8BITMIME\r\n")
                }
                command if command.starts_with("AUTH PLAIN ") => {
                    reply(&mut io, b"235 authenticated\r\n")
                }
                command if command.starts_with("MAIL FROM") => reply(&mut io, b"250 ok\r\n"),
                command if command.starts_with("RCPT TO") => reply(&mut io, b"250 ok\r\n"),
                "DATA" => {
                    reply(&mut io, b"354 send data\r\n");
                    loop {
                        let data = read_line(&mut io);
                        assert!(!data.is_empty(), "DATA truncated");
                        if data == ".\r\n" {
                            break;
                        }
                        transcript.push(data);
                    }
                    reply(&mut io, b"250 accepted\r\n");
                }
                "QUIT" => {
                    reply(&mut io, b"221 bye\r\n");
                    break;
                }
                other => panic!("unexpected SMTP command {other:?}"),
            }
        }
        transcript
    });
    (port, handle)
}

fn reply(io: &mut BufReader<TcpStream>, text: &[u8]) {
    io.get_mut().write_all(text).expect("reply");
}

fn read_line(io: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    Read::by_ref(io)
        .take(65537)
        .read_line(&mut line)
        .expect("read line");
    line
}

#[test]
fn reminder_is_previewed_gated_and_sent_as_a_threaded_reply() {
    let sandbox = sandbox();

    let preview = ok(&run(
        &sandbox,
        &["manual-tasks", "send", "1", "--dry-run"],
        None,
    ));
    assert!(
        preview.starts_with("Reminder #1 for request #1 (broker-a), not sent (dry run)\n"),
        "{preview}"
    );
    assert!(preview.contains("To: privacy@broker.test\n"), "{preview}");
    assert!(
        preview.contains("In-Reply-To: <orig-1@example.test>\n"),
        "{preview}"
    );
    assert!(
        preview.contains("Subject: Erinnerung: Löschungsantrag gemäß Art. 17 DSGVO vom "),
        "{preview}"
    );
    assert_eq!(task_status(&sandbox.data), "pending");

    let unconfigured = run(&sandbox, &["manual-tasks", "send", "1"], None);
    assert!(!unconfigured.status.success());
    assert!(
        String::from_utf8_lossy(&unconfigured.stderr).contains("SMTP is not configured"),
        "{}",
        String::from_utf8_lossy(&unconfigured.stderr)
    );

    // A configured sender without consent must not connect: port 9 is never
    // listened on in the sandbox, so a connection attempt would surface.
    let refused = run(&sandbox, &["manual-tasks", "send", "1"], Some(9));
    assert!(!refused.status.success());
    let refused_error = String::from_utf8_lossy(&refused.stderr);
    assert!(refused_error.contains("consent"), "{refused_error}");
    assert_eq!(task_status(&sandbox.data), "pending");

    let token = symeraseme_core::identity::ConsentStore::new(&sandbox.data)
        .issue_token("execute", 600)
        .expect("consent token");
    let (port, server) = smtp_server();
    let sent = ok(&run(
        &sandbox,
        &[
            "--output",
            "json",
            "manual-tasks",
            "send",
            "1",
            "--consent",
            &token,
        ],
        Some(port),
    ));
    let result: Value = serde_json::from_str(&sent).expect("JSON result");
    assert_eq!(result["success"], true);
    assert_eq!(result["sent"], true);
    assert_eq!(result["to"], BROKER_ADDRESS);
    assert_eq!(result["in_reply_to"], ORIGINAL_ID);
    let message_id = result["message_id"]
        .as_str()
        .expect("message id")
        .to_owned();

    let transcript = server.join().expect("SMTP server");
    assert!(transcript.contains(&"MAIL FROM:<erika@example.test> BODY=8BITMIME\r\n".to_owned()));
    assert!(transcript.contains(&"RCPT TO:<privacy@broker.test>\r\n".to_owned()));
    assert!(transcript.contains(&"In-Reply-To: <orig-1@example.test>\r\n".to_owned()));
    assert!(transcript.contains(&format!("Message-ID: {message_id}\r\n")));

    assert_eq!(task_status(&sandbox.data), "completed");
    let store = Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    let reminder = Repository::new(&store)
        .get_events(1, 0)
        .expect("events")
        .into_iter()
        .rfind(|event| event.event_type == EventType::ReminderSent)
        .expect("REMINDER_SENT");
    assert_eq!(reminder.payload["message_id"], message_id);
    assert_eq!(reminder.payload["to"], BROKER_ADDRESS);
    assert_eq!(reminder.source.as_str(), "user");

    let again = run(&sandbox, &["manual-tasks", "send", "1", "--dry-run"], None);
    assert!(
        !again.status.success(),
        "a completed task is not sent twice"
    );
}

/// #1376: `plan execute` previews the real German letter and a consented run
/// sends it through SMTP and records `SENT` with the Message-ID.
#[test]
fn plan_execute_renders_and_sends_the_request_letter() {
    let root = tempfile::tempdir().expect("temp dir");
    let sandbox = Sandbox {
        home: root.path().join("home"),
        data: root.path().join("data"),
        cwd: root.path().join("cwd"),
        _root: root,
    };
    for directory in [&sandbox.home, &sandbox.data, &sandbox.cwd] {
        fs::create_dir_all(directory).expect("sandbox directory");
    }
    ok(&run(
        &sandbox,
        &[
            "init-profile",
            "--full-name",
            "Erika Example",
            "--email",
            "erika@example.test",
        ],
        None,
    ));
    let store = Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    let repository = Repository::new(&store);
    repository
        .create_campaign("letters", "initial", "")
        .expect("campaign");
    let request = repository
        .create_removal_request(
            "broker-a",
            "email",
            "letters",
            "DE",
            "gdpr-art17.de.md.j2",
            "",
        )
        .expect("request");
    store
        .append_and_project(
            request,
            &EventType::Planned,
            &object(json!({
                "broker_name": "Broker A",
                "channel": "email",
                "endpoint": BROKER_ADDRESS,
                "template": "gdpr-art17.de.md.j2",
                "locale": "de",
                "expected_response_days": 30
            })),
            &Source::System,
            OffsetDateTime::now_utc(),
        )
        .expect("planned");
    drop(store);

    let preview = ok(&run(
        &sandbox,
        &[
            "--output",
            "json",
            "plan",
            "execute",
            "--campaign",
            "letters",
            "--dry-run",
        ],
        None,
    ));
    let preview: Value = serde_json::from_str(&preview).expect("preview JSON");
    let letter = &preview["results"][0];
    assert_eq!(letter["subject"], "Löschungsantrag gemäß Art. 17 DSGVO");
    assert_eq!(letter["to"], BROKER_ADDRESS);
    let body = letter["body"].as_str().expect("body");
    assert!(body.starts_with("Sehr geehrte Damen und Herren,"), "{body}");
    assert!(
        body.contains("hiermit beantrage ich, Erika Example,"),
        "{body}"
    );

    let token = symeraseme_core::identity::ConsentStore::new(&sandbox.data)
        .issue_token("execute", 600)
        .expect("consent token");
    let (port, server) = smtp_server();
    let sent = ok(&run(
        &sandbox,
        &[
            "--output",
            "json",
            "plan",
            "execute",
            "--campaign",
            "letters",
            "--consent",
            &token,
        ],
        Some(port),
    ));
    let sent: Value = serde_json::from_str(&sent).expect("execute JSON");
    let result = &sent["results"][0];
    assert_eq!(result["success"], true, "{sent}");
    let message_id = result["result"]["message_id"]
        .as_str()
        .expect("message id")
        .to_owned();

    let transcript = server.join().expect("SMTP server");
    assert!(transcript.contains(&"RCPT TO:<privacy@broker.test>\r\n".to_owned()));
    assert!(transcript.contains(&format!("Message-ID: {message_id}\r\n")));
    assert!(
        transcript.iter().any(|line| line.starts_with("Subject: ")),
        "{transcript:?}"
    );
    assert!(
        transcript
            .iter()
            .any(|line| line.contains("hiermit beantrage ich, Erika Example,")),
        "{transcript:?}"
    );

    let store = Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    let events = Repository::new(&store)
        .get_events(request, 0)
        .expect("events");
    let sent_event = events
        .iter()
        .rfind(|event| event.event_type == EventType::Sent)
        .expect("SENT");
    assert_eq!(sent_event.payload["message_id"], message_id);
    assert_eq!(sent_event.payload["to"], BROKER_ADDRESS);
}

/// #1494: a server started before `mail-account set` sends afterwards, with the
/// stored account and without a restart.
#[test]
fn a_running_server_sends_with_an_account_stored_after_its_start() {
    let sandbox = sandbox();
    let token = symeraseme_core::identity::ConsentStore::new(&sandbox.data)
        .issue_token("execute", 600)
        .expect("consent token");
    let mut server = Command::new(program())
        .args(["mcp", "--stdio"])
        .current_dir(&sandbox.cwd)
        .env_clear()
        .env("HOME", &sandbox.home)
        .env("USERPROFILE", &sandbox.home)
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .env("SYMERASEME_DATA_DIR", &sandbox.data)
        .env("SYMERASEME_IDENTITY_MASTER_KEY", MASTER_KEY)
        .env("TEST_MAIL_SECRET", "dummy-mail-password")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("server process");
    let mut input = server.stdin.take().expect("stdin");
    let mut answers = BufReader::new(server.stdout.take().expect("stdout"));
    let mut send = |id: u64| {
        let call = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "manual_tasks_send",
            "arguments": {"task_id": 1, "consent_token": token}
        }});
        writeln!(input, "{call}").expect("request");
        let mut answer = String::new();
        answers.read_line(&mut answer).expect("answer");
        answer
    };

    let before = send(1);
    assert!(before.contains("SMTP is not configured"), "{before}");

    let (port, smtp) = smtp_server();
    ok(&run(
        &sandbox,
        &[
            "mail-account",
            "set",
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--username",
            "erika@example.test",
            "--password-ref",
            "env://TEST_MAIL_SECRET",
        ],
        None,
    ));
    let account = sandbox.data.join("mail-account.toml");
    let mut stored = fs::read_to_string(&account).expect("account file");
    stored.push_str("tls = false\n");
    fs::write(&account, stored).expect("local server without TLS");

    let after = send(2);
    assert!(after.contains("message_id"), "{after}");
    assert!(!after.contains("dummy-mail-password"));
    let transcript = smtp.join().expect("SMTP server");
    assert!(
        transcript
            .iter()
            .any(|line| line.starts_with("AUTH PLAIN ")),
        "the account signs in"
    );
    assert!(transcript.contains(&"RCPT TO:<privacy@broker.test>\r\n".to_owned()));
    assert_eq!(task_status(&sandbox.data), "completed");
    drop(input);
    server.wait().expect("server exit");
}
