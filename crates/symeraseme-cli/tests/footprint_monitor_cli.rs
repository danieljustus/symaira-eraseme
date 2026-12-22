//! Focused local CLI integration coverage for monitoring, monthly tick and the
//! offline footprint inventory. No test performs a live provider lookup.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

const MASTER_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const OWNER: &str = "owner@example.test";

struct Sandbox {
    _root: tempfile::TempDir,
    home: PathBuf,
    data: PathBuf,
    cwd: PathBuf,
}

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_symeraseme-rust"))
}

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
    sandbox
}

fn run_with(
    sandbox: &Sandbox,
    args: &[&str],
    extra: &[(&str, &str)],
    smtp_port: Option<u16>,
) -> Output {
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
    if let Some(profile_path) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile_path);
    }
    for (key, value) in extra {
        command.env(key, value);
    }
    if let Some(port) = smtp_port {
        command
            .env("SYMERASEME_SMTP_HOST", "127.0.0.1")
            .env("SYMERASEME_SMTP_PORT", port.to_string())
            .env("SYMERASEME_SMTP_FROM", OWNER)
            .env("SYMERASEME_SMTP_TLS", "0");
    }
    command.output().expect("CLI process")
}

fn run(sandbox: &Sandbox, args: &[&str]) -> Output {
    run_with(sandbox, args, &[], None)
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

fn failed(output: &Output) -> String {
    assert!(!output.status.success(), "command unexpectedly succeeded");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json_ok(output: &Output) -> Value {
    serde_json::from_str(&ok(output)).expect("JSON stdout")
}

fn init_profile(sandbox: &Sandbox) {
    ok(&run(
        sandbox,
        &[
            "init-profile",
            "--full-name",
            "Owner Example",
            "--email",
            OWNER,
        ],
    ));
}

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
fn footprint_commands_work_offline_and_import_reaches_core() {
    let sandbox = sandbox();
    init_profile(&sandbox);
    let added = json_ok(&run(
        &sandbox,
        &[
            "footprint",
            "profiles",
            "add",
            "github",
            "octocat",
            "--json",
        ],
    ));
    assert_eq!(added["profile"]["platform"], "github");
    let profile_id = added["profile"]["id"]
        .as_str()
        .expect("profile id")
        .to_owned();

    let added_location = json_ok(&run(
        &sandbox,
        &[
            "footprint",
            "profiles",
            "add",
            "mastodon",
            "owner",
            "--location-json",
            r#"{"latitude":52.52,"longitude":13.405,"precision":"city","label":"Berlin"}"#,
            "--activity-json",
            r#"[{"type":"profile_update","title":"Hello","timestamp":1700000000}]"#,
            "--json",
        ],
    ));
    assert_eq!(added_location["profiles"].as_array().map(Vec::len), Some(2));

    let listed = json_ok(&run(
        &sandbox,
        &["footprint", "profiles", "list", "--detail", "--json"],
    ));
    assert_eq!(listed["profiles"].as_array().map(Vec::len), Some(2));
    let dismissed = json_ok(&run(
        &sandbox,
        &["footprint", "profiles", "dismiss", &profile_id, "--json"],
    ));
    assert_eq!(dismissed["profile"]["state"], "dismissed");
    let active = json_ok(&run(&sandbox, &["footprint", "profiles", "list", "--json"]));
    assert_eq!(active["profiles"].as_array().map(Vec::len), Some(1));

    let timeline = json_ok(&run(
        &sandbox,
        &[
            "footprint",
            "timeline",
            "--type",
            "profile_update",
            "--json",
        ],
    ));
    assert_eq!(timeline["timeline"].as_array().map(Vec::len), Some(1));
    assert_eq!(timeline["timeline"][0]["title"], "Hello");

    let score = json_ok(&run(&sandbox, &["footprint", "score", "--json"]));
    assert!(score["score"].as_i64().is_some());
    assert_eq!(score["summary_source"], "template");
    assert!(score["factors"].as_array().is_some_and(|f| !f.is_empty()));

    let plan = json_ok(&run(&sandbox, &["footprint", "plan", "--json"]));
    assert!(plan["plan"].as_array().is_some());
    assert_eq!(plan["created_tasks"], 0);

    let report_path = sandbox.cwd.join("report.html");
    fs::write(&report_path, "old report").expect("pre-existing report");
    ok(&run(
        &sandbox,
        &[
            "footprint",
            "report",
            "--redact",
            "--output",
            report_path.to_str().expect("report path"),
        ],
    ));
    let html = fs::read_to_string(&report_path).expect("report file");
    assert!(html.contains("<html"), "report must be self-contained HTML");
    assert!(
        !html.contains(OWNER),
        "redacted report must not expose the address"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&report_path)
            .expect("report metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "report must be owner-only");
    }

    #[cfg(unix)]
    {
        // A max-length target name makes the sibling temporary file exceed
        // NAME_MAX deterministically, including when tests run as root in CI.
        let preserved = sandbox.cwd.join("r".repeat(250));
        fs::write(&preserved, "sentinel").expect("preserved report");
        let failed_write = run(
            &sandbox,
            &[
                "footprint",
                "report",
                "--output",
                preserved.to_str().expect("preserved path"),
            ],
        );
        assert!(
            !failed_write.status.success(),
            "unwritable output must fail"
        );
        assert_eq!(
            fs::read_to_string(&preserved).expect("preserved report"),
            "sentinel",
            "failed write must leave the existing report untouched"
        );
    }

    let overview = json_ok(&run(&sandbox, &["footprint", "overview", "--json"]));
    assert_eq!(overview["score"], score["score"]);
    assert!(
        !overview["report_html"]
            .as_str()
            .unwrap_or_default()
            .contains(OWNER)
    );

    // The parser lives in core for #1466. Locally this proves the CLI reaches
    // footprint::execute with the action instead of stopping as a deferred or
    // unknown CLI command.
    let import = run(
        &sandbox,
        &[
            "footprint",
            "import",
            "google-takeout",
            "/nonexistent/takeout",
            "--json",
        ],
    );
    let import_error = String::from_utf8_lossy(&import.stderr).into_owned();
    assert!(!import_error.contains("deferred command"), "{import_error}");
    assert!(!import_error.contains("unknown command"), "{import_error}");
    assert!(
        !import.status.success(),
        "a missing Takeout path must not report success"
    );
    let help = ok(&run(
        &sandbox,
        &["footprint", "import", "google-takeout", "--help"],
    ));
    assert!(help.contains("google-takeout PATH"), "{help}");
}

#[test]
fn monitor_settings_and_assets_require_full_privacy_confirmation() {
    let sandbox = sandbox();
    init_profile(&sandbox);

    let settings_help = ok(&run(&sandbox, &["monitor", "settings", "--help"]));
    assert!(settings_help.contains("XposedOrNot"), "{settings_help}");
    assert!(
        settings_help.contains("Have I Been Pwned"),
        "{settings_help}"
    );
    assert!(
        settings_help.contains("--enabled true|false"),
        "{settings_help}"
    );
    assert!(
        settings_help.contains("--enabled true|false"),
        "{settings_help}"
    );

    let no_confirm = failed(&run(
        &sandbox,
        &["monitor", "settings", "--enabled", "true"],
    ));
    assert!(no_confirm.contains("Privacy notice:"), "{no_confirm}");
    assert!(no_confirm.contains("--confirm"), "{no_confirm}");
    assert!(
        no_confirm.contains("complete email addresses"),
        "{no_confirm}"
    );

    let enabled = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "settings",
            "--enabled",
            "true",
            "--confirm",
            "--json",
        ],
    ));
    assert_eq!(enabled["settings"]["enabled"], true);

    let listed_assets = json_ok(&run(&sandbox, &["monitor", "assets", "list", "--json"]));
    let owner_asset = listed_assets["assets"]
        .as_array()
        .and_then(|assets| assets.iter().find(|asset| asset["value"] == OWNER))
        .expect("profile asset");
    let owner_id = owner_asset["id"].as_str().expect("asset id").to_owned();
    let extra = json_ok(&run(
        &sandbox,
        &["monitor", "assets", "add", "other@example.test", "--json"],
    ));
    let extra_id = extra["assets"]
        .as_array()
        .and_then(|assets| {
            assets
                .iter()
                .find(|asset| asset["value"] == "other@example.test")
        })
        .and_then(|asset| asset["id"].as_str())
        .expect("extra asset")
        .to_owned();

    let denied = failed(&run(&sandbox, &["monitor", "assets", "enable", &owner_id]));
    assert!(denied.contains(OWNER), "{denied}");
    assert!(denied.contains("XposedOrNot"), "{denied}");
    assert!(denied.contains("complete address"), "{denied}");
    assert!(denied.contains("--confirm"), "{denied}");

    let enabled_asset = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "assets",
            "enable",
            &owner_id,
            "--confirm",
            "--json",
        ],
    ));
    assert_eq!(enabled_asset["monitoring"]["by_kind"]["email"], 1);
    assert_eq!(enabled_asset["settings"]["enabled"], true);
    let primary = json_ok(&run(
        &sandbox,
        &["monitor", "assets", "set-primary", &owner_id, "--json"],
    ));
    assert_eq!(primary["assets"][0]["primary"], true);
    let disabled = json_ok(&run(
        &sandbox,
        &["monitor", "assets", "disable", &owner_id, "--json"],
    ));
    assert_eq!(disabled["monitoring"]["by_kind"]["email"], 0);

    // Dry-run lists the planned asset without any provider lookup.
    let dry = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "assets",
            "enable",
            &owner_id,
            "--confirm",
            "--json",
        ],
    ));
    assert_eq!(dry["monitoring"]["by_kind"]["email"], 1);
    let planned = json_ok(&run(&sandbox, &["monitor", "check", "--dry-run", "--json"]));
    assert_eq!(planned["enabled"], true);
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["checks"].as_array().map(Vec::len), Some(1));
    assert_eq!(planned["checks"][0]["email"], OWNER);
    assert_eq!(planned["new_alerts"], 0);
    assert_eq!(planned["notifications_sent"], 0);

    ok(&run(
        &sandbox,
        &["monitor", "assets", "remove", &extra_id, "--json"],
    ));
    let removed = json_ok(&run(&sandbox, &["monitor", "assets", "list", "--json"]));
    assert!(removed["assets"].as_array().is_some_and(|assets| {
        assets
            .iter()
            .all(|asset| asset["value"] != "other@example.test")
    }));
}

#[test]
fn alert_lifecycle_and_fix_tasks_are_local() {
    let sandbox = sandbox();
    init_profile(&sandbox);
    ok(&run(&sandbox, &["monitor", "assets", "list"]));
    let store =
        symeraseme_core::storage::Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    store
        .connection()
        .execute_batch(
            r#"INSERT INTO monitor_assets(id,kind,added,enabled) VALUES('asset-local','email','leak@example.test',1);
               INSERT INTO monitor_alerts(id,asset_id,finding,discovered) VALUES('alert-local','asset-local',
                 '{"classes":["Passwords"],"password_risk":"plaintext","service":"Example","domain":"example.test","address":"leak@example.test","breach":"Example"}',1700000001);
               INSERT INTO monitor_history VALUES('alert-local',1700000001,'discovered','');"#,
        )
        .expect("seed alert");
    drop(store);

    let list = json_ok(&run(
        &sandbox,
        &["monitor", "alerts", "list", "--sort", "risk", "--json"],
    ));
    assert_eq!(list["alerts"].as_array().map(Vec::len), Some(1));
    assert_eq!(list["alerts"][0]["risk"], "high");
    assert_eq!(list["unresolved"], 1);
    let resolved_only = json_ok(&run(
        &sandbox,
        &["monitor", "alerts", "list", "--state", "resolved", "--json"],
    ));
    assert_eq!(resolved_only["alerts"].as_array().map(Vec::len), Some(0));

    let shown = json_ok(&run(
        &sandbox,
        &["monitor", "alerts", "show", "alert-local", "--json"],
    ));
    let step_count = shown["steps"].as_array().expect("steps").len();
    assert!(step_count > 0);
    assert_eq!(shown["history"].as_array().map(Vec::len), Some(1));

    let fixed = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "alerts",
            "fix",
            "alert-local",
            "--create-tasks",
            "--json",
        ],
    ));
    assert_eq!(fixed["id"], "alert-local");
    let store =
        symeraseme_core::storage::Store::open(sandbox.data.join("symeraseme.db")).expect("store");
    let task_count: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM monitor_tasks", [], |row| row.get(0))
        .expect("task count");
    assert_eq!(task_count as usize, step_count);
    let manual_count: i64 = store
        .connection()
        .query_row(
            "SELECT count(*) FROM manual_tasks WHERE reason='privacy_review'",
            [],
            |row| row.get(0),
        )
        .expect("manual task count");
    assert_eq!(manual_count as usize, step_count);
    drop(store);

    let resolved = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "alerts",
            "resolve",
            "alert-local",
            "--note",
            "reviewed",
            "--json",
        ],
    ));
    assert_eq!(resolved["state"], "resolved");
    assert_eq!(resolved["history"].as_array().map(Vec::len), Some(2));
    let reopened = json_ok(&run(
        &sandbox,
        &["monitor", "alerts", "reopen", "alert-local", "--json"],
    ));
    assert_eq!(reopened["state"], "unresolved");
    assert_eq!(reopened["history"].as_array().map(Vec::len), Some(3));
}

#[test]
fn tick_runs_monthly_only_on_opt_in_and_delivers_generic_mail_with_consent() {
    let sandbox = sandbox();
    init_profile(&sandbox);
    let settings = json_ok(&run(
        &sandbox,
        &[
            "monitor",
            "settings",
            "--monthly",
            "true",
            "--email-notifications",
            "true",
            "--confirm",
            "--json",
        ],
    ));
    assert_eq!(settings["settings"]["monthly"], true);
    assert_eq!(settings["settings"]["email_notifications"], true);
    assert_eq!(settings["settings"]["enabled"], false);

    let baseline_path = sandbox.cwd.join("baseline.html");
    ok(&run(
        &sandbox,
        &[
            "footprint",
            "report",
            "--output",
            baseline_path.to_str().expect("baseline path"),
        ],
    ));
    ok(&run(
        &sandbox,
        &["footprint", "profiles", "add", "github", "octocat"],
    ));

    // First tick: changed footprint queues one email, but missing consent fails
    // closed before connecting to SMTP. The pending notification stays local.
    let denied = run_with(&sandbox, &["tick"], &[], Some(9));
    let denied_error = String::from_utf8_lossy(&denied.stderr).into_owned();
    assert!(!denied.status.success(), "tick without consent must fail");
    assert!(
        denied_error.contains("monitoring email consent required"),
        "{denied_error}"
    );
    let pending: i64 = {
        let store = symeraseme_core::storage::Store::open(sandbox.data.join("symeraseme.db"))
            .expect("store");
        let count = store
            .connection()
            .query_row(
                "SELECT count(*) FROM monitor_notifications WHERE email=1",
                [],
                |row| row.get(0),
            )
            .expect("pending count");
        drop(store);
        count
    };
    assert_eq!(
        pending, 1,
        "failed delivery must keep the notification pending"
    );

    // Second tick: consented delivery uses the configured fake SMTP and only
    // the profile owner's address. The message is generic.
    let token = symeraseme_core::identity::ConsentStore::new(&sandbox.data)
        .issue_token("execute", 600)
        .expect("consent token");
    let (port, server) = smtp_server();
    let delivered = json_ok(&run_with(
        &sandbox,
        &["--output", "json", "tick"],
        &[("SYMERASEME_CONSENT", &token)],
        Some(port),
    ));
    assert_eq!(delivered["monitoring"]["notifications_sent"], 1);
    assert_eq!(delivered["footprint"]["changed"], false);
    assert_eq!(delivered["footprint"]["skipped"], true);
    let transcript = server.join().expect("SMTP server");
    assert!(
        transcript.contains(&format!("RCPT TO:<{OWNER}>\r\n")),
        "{transcript:?}"
    );
    assert!(
        transcript
            .iter()
            .all(|line| !line.contains("leak@example.test")),
        "{transcript:?}"
    );
    let body_start = transcript
        .iter()
        .position(|line| line == "Subject: EraseMe footprint update\r\n")
        .expect("generic footprint subject");
    assert!(
        transcript[body_start..]
            .iter()
            .any(|line| line.contains("A new notification is waiting in EraseMe.")),
        "{transcript:?}"
    );
}

#[test]
fn footprint_scan_requires_opt_in_and_dry_run_stays_offline() {
    let sandbox = sandbox();
    let denied = run(
        &sandbox,
        &["footprint", "scan", "--usernames", "blue", "--json"],
    );
    assert!(
        failed(&denied).contains("confirmation"),
        "live scan must require --confirm"
    );
    assert!(
        !sandbox.data.join("symeraseme.db").exists(),
        "denied live scan opened the store"
    );

    let dry = json_ok(&run(
        &sandbox,
        &[
            "footprint",
            "scan",
            "--usernames",
            "blue,octocat",
            "--dry-run",
            "--json",
        ],
    ));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["requests"], 0);
    assert_eq!(dry["usernames"].as_array().map(Vec::len), Some(2));
    assert_eq!(dry["sites"].as_array().map(Vec::len), Some(8));
    assert!(
        !sandbox.data.join("symeraseme.db").exists(),
        "dry run opened the store"
    );

    let invalid = run(
        &sandbox,
        &[
            "footprint",
            "scan",
            "--usernames",
            "bad/name",
            "--confirm",
            "--json",
        ],
    );
    assert!(failed(&invalid).contains("username"));
    assert!(!sandbox.data.join("symeraseme.db").exists());
}

#[test]
fn registration_check_names_services_and_needs_consent_and_enabled_addresses() {
    let sandbox = sandbox();
    let services = ["Mozilla account", "WordPress.com", "Spotify", "X"];
    let denied = failed(&run(&sandbox, &["footprint", "scan", "--registrations"]));
    assert!(denied.contains("confirmation"), "{denied}");
    for service in services {
        assert!(denied.contains(service), "{denied}");
    }
    let dry = json_ok(&run(
        &sandbox,
        &[
            "footprint",
            "scan",
            "--registrations",
            "--dry-run",
            "--json",
        ],
    ));
    assert_eq!(dry["requests"], 0);
    assert_eq!(dry["services"], serde_json::json!(services));
    let both = run(
        &sandbox,
        &[
            "footprint",
            "scan",
            "--registrations",
            "--usernames",
            "blue",
            "--confirm",
        ],
    );
    assert!(failed(&both).contains("one per run"));
    assert!(
        !sandbox.data.join("symeraseme.db").exists(),
        "no refused or dry run may open the store"
    );

    ok(&run(&sandbox, &["monitor", "assets", "add", OWNER]));
    let disabled = run(
        &sandbox,
        &["footprint", "scan", "--registrations", "--confirm"],
    );
    assert!(failed(&disabled).contains("no enabled monitored email address"));
}
