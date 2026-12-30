//! Post-cutover contract change #1302: read-only commands print their payload
//! in text mode instead of the Go CLI's bare `success`, and #1303: every
//! command lists a description in `--help`. `--output json` stays unchanged.
//! Neither is a Go behaviour, so there is no recorded oracle: the contract is
//! asserted here against seeded stores.

use serde_json::{Map, Value};
use std::path::Path;
use std::process::{Command, Output};
use symeraseme_core::storage::Store;
use symeraseme_core::storage::types::{EventType, Source};

fn run(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(args)
        .env_clear()
        .env("HOME", data_dir)
        .env("SYMERASEME_DATA_DIR", data_dir)
        .output()
        .expect("run symeraseme")
}

fn stdout(data_dir: &Path, args: &[&str]) -> String {
    let output = run(data_dir, args);
    assert!(
        output.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "{args:?} wrote to stderr");
    String::from_utf8(output.stdout).expect("UTF-8 stdout")
}

/// Two planned requests (the first one also sent) and one pending manual task.
fn seeded() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("symeraseme.db")).unwrap();
    let connection = store.connection();
    connection
        .execute(
            "INSERT INTO campaigns (id, kind, notes) VALUES ('pop', 'initial', '')",
            [],
        )
        .unwrap();
    for broker in ["acme", "beta"] {
        connection
            .execute(
                "INSERT INTO removal_requests (broker_id, campaign_id, jurisdiction, created_at)
                 VALUES (?1, 'pop', 'eu', '2026-11-10T12:00:00Z')",
                [broker],
            )
            .unwrap();
        let id = connection.last_insert_rowid();
        store
            .append_and_project(
                id,
                &EventType::Planned,
                &Map::new(),
                &Source::System,
                time::macros::datetime!(2026-11-10 12:00:00 +00:00),
            )
            .unwrap();
        if broker == "acme" {
            store
                .append_and_project(
                    id,
                    &EventType::Sent,
                    &Map::new(),
                    &Source::User,
                    time::macros::datetime!(2026-11-10 12:05:00 +00:00),
                )
                .unwrap();
        }
    }
    connection
        .execute_batch(
            "INSERT INTO manual_tasks \
             (id,request_id,broker_id,broker_name,form_url,reason,instructions,screenshot_path,\
              html_snapshot_path,form_fields_json,status,created_at,completed_at,notes) \
             VALUES (1,NULL,'acme','Acme Data','https://example.test/form','captcha','do it',\
              '','','{}','pending','2026-01-02T03:04:05Z',NULL,'');",
        )
        .unwrap();
    drop(store);
    dir
}

#[test]
fn manual_tasks_text_shows_the_tasks_and_json_is_unchanged() {
    let dir = seeded();
    assert_eq!(
        stdout(dir.path(), &["manual-tasks", "list"]),
        "Manual tasks (1):\n  #1 [pending] Acme Data (captcha) @ 2026-01-02T03:04:05Z\n"
    );
    let show = stdout(dir.path(), &["manual-tasks", "show", "1"]);
    assert!(show.starts_with("Manual task #1:\n  Broker:     Acme Data (acme)\n"));
    assert!(show.ends_with("\n\nInstructions:\ndo it\n"));

    let json: Value = serde_json::from_str(&stdout(
        dir.path(),
        &["manual-tasks", "list", "--output", "json"],
    ))
    .unwrap();
    assert_eq!(json["tasks"][0]["broker_name"], "Acme Data");
    assert_eq!(json["success"], true);
}

#[test]
fn a_failed_read_prints_its_error_instead_of_success() {
    let dir = seeded();
    let missing = stdout(dir.path(), &["manual-tasks", "show", "99"]);
    assert_eq!(
        missing,
        "Manual task #99 not found. Run 'symeraseme manual-tasks list' to see available tasks.\n"
    );
    // The JSON payload for the same failure keeps its shape and exit status.
    let json: Value = serde_json::from_str(&stdout(
        dir.path(),
        &["manual-tasks", "show", "99", "--output", "json"],
    ))
    .unwrap();
    assert_eq!(json["success"], false);
    // A transport failure still goes to stderr with a failing status.
    let invalid = run(dir.path(), &["manual-tasks", "show", "abc"]);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(invalid.stdout.is_empty());
    // A bad output format is still rejected.
    let format = run(dir.path(), &["requests", "list", "--output", "yaml"]);
    assert_eq!(format.status.code(), Some(1));
    assert!(format.stdout.is_empty());
}

#[test]
fn requests_events_calendar_and_dashboard_print_their_data() {
    let dir = seeded();
    let requests = stdout(dir.path(), &["requests", "list"]);
    let lines = requests.lines().collect::<Vec<_>>();
    assert_eq!(lines[0], "Requests: 2 of 2 (page 1, 100 per page)");
    assert_eq!(lines.len(), 3, "{requests}");
    assert!(
        lines[1].starts_with("  #1 [AWAITING_ACK] acme via "),
        "{requests}"
    );
    assert!(lines[1].contains("campaign=pop created=2026-11-10T12:00:00Z"));
    assert!(
        lines[2].starts_with("  #2 [PLANNED] beta via "),
        "{requests}"
    );

    let events = stdout(dir.path(), &["events", "show", "1"]);
    let lines = events.lines().collect::<Vec<_>>();
    assert_eq!(lines[0], "Events (2):");
    assert!(
        lines[1].starts_with("  #1 2026-11-10T12:00:00") && lines[1].ends_with("PLANNED (system)")
    );
    assert!(lines[2].starts_with("  #2 2026-11-10T12:05:00") && lines[2].ends_with("SENT (user)"));
    assert_eq!(
        stdout(dir.path(), &["events", "show", "77"]),
        "No events found.\n"
    );

    let calendar = stdout(dir.path(), &["calendar"]);
    assert!(calendar.starts_with("Calendar for all: "), "{calendar}");
    assert!(calendar.contains("entries,"), "{calendar}");

    let dashboard = stdout(dir.path(), &["dashboard"]);
    assert!(
        dashboard.starts_with("Dashboard: 2 requests ("),
        "{dashboard}"
    );
    assert!(dashboard.ends_with("Campaigns: 1\n"), "{dashboard}");

    for (argv, key) in [
        (vec!["requests", "list", "--output", "json"], "requests"),
        (vec!["calendar", "--output", "json"], "weeks"),
        (vec!["dashboard", "--output", "json"], "campaigns"),
    ] {
        let json: Value = serde_json::from_str(&stdout(dir.path(), &argv)).unwrap();
        assert!(json.get(key).is_some(), "{argv:?} lost {key}");
    }
}

#[test]
fn schedule_status_text_lists_every_unit() {
    let dir = tempfile::tempdir().unwrap();
    let status = stdout(dir.path(), &["schedule", "status", "--platform", "cron"]);
    assert!(
        status.starts_with("Scheduler platform: cron\n  cron: "),
        "{status}"
    );
    assert_ne!(status, "success\n");

    let launchd = stdout(dir.path(), &["schedule", "status", "--platform", "launchd"]);
    let lines = launchd.lines().collect::<Vec<_>>();
    assert_eq!(lines[0], "Scheduler platform: launchd");
    for (line, label) in
        lines[1..]
            .iter()
            .zip(["symeraseme-tick", "symeraseme-poll", "symeraseme-rescan"])
    {
        assert!(
            line.starts_with(&format!("  {label}: not installed, inactive")),
            "{launchd}"
        );
    }
    assert_eq!(lines.len(), 4, "{launchd}");
}

#[test]
fn plan_execute_text_reports_failed_requests_instead_of_executed() {
    // No identity profile exists, so the planned request cannot be prepared.
    let dir = seeded();
    let json: Value = serde_json::from_str(&stdout(
        dir.path(),
        &[
            "plan",
            "execute",
            "--campaign",
            "pop",
            "--dry-run",
            "--output",
            "json",
        ],
    ))
    .unwrap();
    assert_eq!(json["batch_size"], 1, "{json}");
    assert_eq!(json["results"][0]["success"], false, "{json}");
    let error = json["results"][0]["error"].as_str().expect("failure error");

    assert_eq!(
        stdout(
            dir.path(),
            &["plan", "execute", "--campaign", "pop", "--dry-run"]
        ),
        format!("dry run: 0 of 1 request(s) ready to send, 1 failed\n  #2: {error}\n")
    );
}

/// #1477: a command that changes something says what it did, and one that
/// changed nothing fails.
#[test]
fn mutating_commands_print_their_result() {
    let dir = seeded();
    let text = |args: &[&str]| stdout(dir.path(), args);
    assert_eq!(
        text(&["manual-tasks", "cleanup", "--dry-run"]),
        "No manual tasks directory found — nothing to clean up.\n"
    );
    assert_eq!(
        text(&["manual-tasks", "complete", "1"]),
        "Manual task #1 marked as completed.\n"
    );
    let missing = run(dir.path(), &["manual-tasks", "complete", "99"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty(), "{missing:?}");
    assert!(
        missing.stderr.starts_with(b"Manual task #99 not found."),
        "{missing:?}"
    );

    // The token alone, so `--consent "$(symeraseme grant execute)"` works.
    let token = text(&["grant", "execute"]);
    let token = token.trim_end();
    assert!(
        text(&["grant", "--list"]).starts_with(&format!(
            "Consent tokens: 1\n  {token} for execute, expires "
        )),
        "{token}"
    );
    assert_eq!(
        text(&["grant", "--revoke", token]),
        "revoked 1 consent token(s)\n"
    );
    assert_eq!(text(&["grant", "--list"]), "Consent tokens: 0\n");
}

/// #1494: `mail-account` says what it did. A secret reference keeps the
/// keychain out of it.
#[test]
fn mail_account_commands_print_their_result() {
    let dir = tempfile::tempdir().unwrap();
    let text = |args: &[&str]| stdout(dir.path(), args);
    assert_eq!(
        text(&["mail-account", "show"]),
        "no mail account: run 'symeraseme mail-account set' or set SYMERASEME_SMTP_HOST\n"
    );
    assert_eq!(
        text(&[
            "mail-account",
            "set",
            "--host",
            "smtp.example.test",
            "--username",
            "me@example.test",
            "--password-ref",
            "env://MAIL_SECRET",
        ]),
        format!(
            "mail account saved at {}\n",
            dir.path().join("mail-account.toml").display()
        )
    );
    assert_eq!(text(&["mail-account", "remove"]), "mail account removed\n");
    assert_eq!(
        text(&["mail-account", "remove"]),
        "no mail account stored\n"
    );
}

/// The `Available Commands:` rows of one `--help` output as (name, description).
fn command_rows(help: &str) -> Vec<(String, String)> {
    help.split("Available Commands:\n")
        .nth(1)
        .map(|rest| rest.split("\n\n").next().unwrap_or_default())
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let line = line.trim_start();
            let (name, description) = line.split_once(' ').unwrap_or((line, ""));
            (name.to_owned(), description.trim().to_owned())
        })
        .collect()
}

/// #1366: text-mode `generate-report` prints the report when no file is named
/// and names the file otherwise; the root `--output json` keeps the payload.
#[test]
fn generate_report_prints_the_report_or_names_the_written_file() {
    let dir = seeded();
    let report = ["generate-report", "--campaign-id", "pop", "--format", "csv"];
    let csv = stdout(dir.path(), &report);
    assert!(csv.contains("acme") && csv.contains("beta"), "{csv}");
    assert!(csv.ends_with('\n') && !csv.ends_with("\n\n"), "{csv:?}");

    let target = dir.path().join("reports").join("r.csv");
    let target_text = target.to_str().unwrap();
    let named = stdout(
        dir.path(),
        &[&report[..], &["--output", target_text]].concat(),
    );
    assert_eq!(named, format!("wrote {target_text} (csv)\n"));
    let written = std::fs::read_to_string(&target).expect("report file");
    assert!(
        written.contains("acme") && written.contains("beta"),
        "{written}"
    );

    let json: Value = serde_json::from_str(&stdout(
        dir.path(),
        &[&["--output", "json"][..], &report[..]].concat(),
    ))
    .unwrap();
    assert_eq!(json["success"], true);
    assert_eq!(json["format"], "csv");
    assert!(json["report"].as_str().unwrap().contains("acme"));
}

/// #1360: a repeated `plan create` skips brokers already in the campaign and
/// says so; the first plan prints Go's line and JSON without `skipped`.
#[test]
fn repeated_plan_create_skips_brokers_already_in_the_campaign() {
    let dir = tempfile::tempdir().unwrap();
    let plan = [
        "plan",
        "create",
        "--campaign",
        "again",
        "--jurisdiction",
        "DE",
        "--max",
        "2",
    ];
    assert_eq!(
        stdout(dir.path(), &plan),
        "planned 2 request(s) for campaign again\n"
    );
    assert_eq!(
        stdout(dir.path(), &plan),
        "planned 0 request(s) for campaign again, skipped 2 broker(s) already in the campaign\n"
    );
    let widened: Value = serde_json::from_str(&stdout(
        dir.path(),
        &[&["--output", "json"][..], &plan[..6], &["--max", "3"]].concat(),
    ))
    .unwrap();
    assert_eq!(widened["planned"], 1);
    assert_eq!(widened["skipped"], 2);
    let listed = stdout(dir.path(), &["requests", "list"]);
    assert!(listed.starts_with("Requests: 3 of 3 "), "{listed}");
}

/// #1362: a non-dry `tick` records the deadline transition, queues the due
/// reminder as a manual task instead of claiming it was sent, and completing
/// the task records the reminder. A second tick has nothing left to do.
#[test]
fn tick_applies_transitions_and_queues_the_reminder_as_a_task() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("symeraseme.db")).unwrap();
    let now = time::OffsetDateTime::now_utc();
    let sent = |broker: &str, days_ago: i64| {
        store
            .connection()
            .execute(
                "INSERT INTO removal_requests (broker_id, campaign_id, jurisdiction)
                 VALUES (?1, 'pop', 'GDPR')",
                [broker],
            )
            .unwrap();
        let id = store.connection().last_insert_rowid();
        let mut payload = Map::new();
        payload.insert("expected_response_days".into(), 30.into());
        store
            .append_and_project(
                id,
                &EventType::Sent,
                &payload,
                &Source::User,
                now - time::Duration::days(days_ago),
            )
            .unwrap();
        id
    };
    // 21 days without acknowledgement: the first reminder is due.
    let waiting = sent("acme", 21);
    // Verified 38 days ago, deadline passed 10 days ago: it becomes overdue.
    let verified = sent("beta", 40);
    store
        .append_and_project(
            verified,
            &EventType::VerificationProvided,
            &Map::new(),
            &Source::User,
            now - time::Duration::days(38),
        )
        .unwrap();
    drop(store);

    let json: Value =
        serde_json::from_str(&stdout(dir.path(), &["tick", "--output", "json"])).unwrap();
    assert_eq!(json["dry_run"], false);
    let mut applied: Vec<(i64, String, String, bool)> = json["applied"]
        .as_array()
        .expect("applied outcomes")
        .iter()
        .map(|outcome| {
            (
                outcome["request_id"].as_i64().unwrap(),
                outcome["action"].as_str().unwrap().to_owned(),
                outcome["event_type"].as_str().unwrap().to_owned(),
                outcome["manual_task_id"].is_i64(),
            )
        })
        .collect();
    applied.sort();
    assert_eq!(
        applied,
        [
            (
                waiting,
                "send_reminder".into(),
                "HUMAN_ACTION_REQUIRED".into(),
                true
            ),
            (
                verified,
                "mark_overdue".into(),
                "DEADLINE_REACHED".into(),
                false
            ),
        ]
    );
    assert_eq!(
        stdout(dir.path(), &["tick"]),
        "tick complete: 0 action(s)\n"
    );

    let store = Store::open(dir.path().join("symeraseme.db")).unwrap();
    let events = |id: i64| -> Vec<(String, String)> {
        let connection = store.connection();
        let mut statement = connection
            .prepare(
                "SELECT event_type, source FROM request_events WHERE request_id = ? ORDER BY id",
            )
            .unwrap();
        statement
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let pair = |event: &str, source: &str| (event.to_owned(), source.to_owned());
    assert_eq!(
        events(waiting),
        [
            pair("SENT", "user"),
            pair("HUMAN_ACTION_REQUIRED", "system")
        ]
    );
    assert_eq!(
        events(verified).last(),
        Some(&pair("DEADLINE_REACHED", "scheduler"))
    );

    let task = json["applied"]
        .as_array()
        .unwrap()
        .iter()
        .find(|outcome| outcome["request_id"] == waiting)
        .unwrap()["manual_task_id"]
        .as_i64()
        .unwrap()
        .to_string();
    stdout(
        dir.path(),
        &["manual-tasks", "complete", &task, "--notes", "sent"],
    );
    assert_eq!(
        events(waiting)[2..],
        [pair("NOTE_ADDED", "user"), pair("REMINDER_SENT", "user")]
    );
    let status: String = store
        .connection()
        .query_row(
            "SELECT current_status FROM request_state WHERE request_id = ?",
            [waiting],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "AWAITING_ACK");
}

#[test]
fn help_lists_a_description_for_every_command() {
    let dir = tempfile::tempdir().unwrap();
    let root = stdout(dir.path(), &["--help"]);
    let top = command_rows(&root);
    assert!(top.len() >= 30, "root lists {} commands", top.len());
    // #1485: what only groups other commands shows its help, not an error.
    assert_eq!(stdout(dir.path(), &[]), root);
    let mut groups = 0;
    let mut assert_group = |path: &[&str], help: &str| {
        if help.contains("\nAvailable Commands:\n") {
            assert_eq!(stdout(dir.path(), path), help, "{path:?}");
            groups += 1;
        }
    };
    let mut checked = 0;
    for (name, description) in &top {
        assert!(
            !description.is_empty(),
            "root row {name} has no description"
        );
        let help = stdout(dir.path(), &[name, "--help"]);
        // A leaf names itself above `Usage:`; a group lists described rows.
        assert!(
            !help.starts_with("Usage:"),
            "`{name} --help` has no description heading"
        );
        assert_group(&[name], &help);
        for (child, description) in command_rows(&help) {
            assert!(
                !description.is_empty(),
                "`{name}` row {child} has no description"
            );
            let leaf = stdout(dir.path(), &[name, &child, "--help"]);
            assert!(
                !leaf.starts_with("Usage:"),
                "`{name} {child} --help` has no description heading"
            );
            assert_group(&[name, &child], &leaf);
            checked += 1;
        }
        checked += 1;
    }
    assert!(checked >= 50, "only {checked} commands were checked");
    assert!(groups >= 13, "only {groups} command groups were checked");
}
