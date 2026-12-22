//! CLI wiring for local monitoring: assets, settings, checks and alerts.
//!
//! All monitoring state stays in the local event store. Addresses are sent to
//! lookup providers only after an explicit enabled choice and `--confirm`, and
//! email delivery uses the configured SMTP transport with the normal outbound
//! mail consent token.

use super::*;

const MASTER_PRIVACY_NOTICE: &str = "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If you configure the optional SYMERASEME_HIBP_KEY_REF API key reference, those complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after you enable them; phone numbers, payment cards and credentials are not looked up.\nRe-run with --confirm to confirm that you have read this notice and want to send the complete email addresses to these providers.";

fn stderr(message: impl AsRef<str>) -> Outcome {
    Outcome::Stderr(format!("{}\n", message.as_ref()).into_bytes())
}

pub(super) fn profile_emails() -> Result<Vec<String>, String> {
    let paths = ProfilePaths::from_process();
    let mut keys = MasterKeyResolver::from_process();
    match load_profile(Path::new(""), &paths, &mut keys) {
        Ok(profile) => Ok(profile.email_addresses),
        Err(ProfileError::NotFound) => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn with_monitor(
    operation: impl FnOnce(&Store, &symeraseme_core::monitor::Monitor<'_>, &[String]) -> Outcome,
) -> Outcome {
    let store = match open_store() {
        Ok(store) => store,
        Err(error) => return stderr(error),
    };
    with_store_outcome(store, |store| {
        let emails = match profile_emails() {
            Ok(emails) => emails,
            Err(error) => return stderr(error),
        };
        let monitor = match symeraseme_core::monitor::Monitor::open(store, &emails) {
            Ok(monitor) => monitor,
            Err(error) => return stderr(error),
        };
        operation(store, &monitor, &emails)
    })
}

fn emit(parsed: &Parsed, value: &Value, render: impl FnOnce(&Value) -> String) -> Outcome {
    match output_format(parsed) {
        Ok("json") => match json_line(value) {
            Ok(bytes) => Outcome::Stdout(bytes),
            Err(error) => stderr(error.to_string()),
        },
        Ok(_) => Outcome::Stdout(format!("{}\n", render(value)).into_bytes()),
        Err(outcome) => outcome,
    }
}

fn target(parsed: &Parsed) -> Result<String, String> {
    parsed
        .positional
        .first()
        .cloned()
        .or_else(|| parsed.flags.get("id").cloned())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "asset or alert id is required".to_owned())
}

fn resolve_asset(
    monitor: &symeraseme_core::monitor::Monitor<'_>,
    wanted: &str,
) -> Result<Option<Value>, String> {
    let payload = monitor.assets()?;
    let assets = payload["assets"].as_array().cloned().unwrap_or_default();
    if let Some(exact) = assets.iter().find(|asset| asset["id"] == wanted) {
        return Ok(Some(exact.clone()));
    }
    let lowered = wanted.to_ascii_lowercase();
    Ok(assets.into_iter().find(|asset| {
        asset["value"]
            .as_str()
            .is_some_and(|value| value.trim().to_ascii_lowercase() == lowered)
    }))
}

fn individual_privacy_notice(asset: &Value) -> String {
    let value = asset["value"].as_str().unwrap_or_default();
    let kind = asset["kind"].as_str().unwrap_or("asset");
    let hibp = if env::var("SYMERASEME_HIBP_KEY_REF")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
    {
        "and to Have I Been Pwned using your configured API key reference"
    } else {
        "and, only if you configure the optional SYMERASEME_HIBP_KEY_REF API key reference, to Have I Been Pwned"
    };
    format!(
        "Privacy notice: enabling {kind} {value} sends the complete address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups {hibp}. No phone numbers, payment cards or credentials are looked up by this channel.\nRe-run with --confirm to send this complete address to the lookup providers."
    )
}

fn update_and_render(
    parsed: &Parsed,
    monitor: &symeraseme_core::monitor::Monitor<'_>,
    args: Value,
) -> Outcome {
    match monitor.update(&args) {
        Ok(payload) => emit(parsed, &payload, render_assets),
        Err(error) => stderr(error),
    }
}

fn render_assets(payload: &Value) -> String {
    let settings = &payload["settings"];
    let enabled = settings["enabled"].as_bool().unwrap_or(false);
    let mut text = format!(
        "monitoring: {}\n",
        if enabled { "enabled" } else { "disabled" }
    );
    text.push_str(&format!(
        "settings: email_notifications={} mac_notifications={} monthly={}\n",
        settings["email_notifications"].as_bool().unwrap_or(false),
        settings["mac_notifications"].as_bool().unwrap_or(false),
        settings["monthly"].as_bool().unwrap_or(false),
    ));
    let assets = payload["assets"].as_array().cloned().unwrap_or_default();
    text.push_str(&format!("assets: {}\n", assets.len()));
    for asset in assets {
        let id = asset["id"].as_str().unwrap_or_default();
        let kind = asset["kind"].as_str().unwrap_or_default();
        let value = asset["value"].as_str().unwrap_or_default();
        let source = asset["source"].as_str().unwrap_or("user");
        let state = if asset["enabled"].as_bool().unwrap_or(false) {
            "enabled"
        } else {
            "disabled"
        };
        let primary = if asset["primary"].as_bool().unwrap_or(false) {
            ", primary"
        } else {
            ""
        };
        text.push_str(&format!(
            "  - {value} ({kind}, {source}, {state}{primary}) id={id} unresolved={}\n",
            asset["unresolved"].as_i64().unwrap_or(0)
        ));
    }
    let notices = payload["notifications"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !notices.is_empty() {
        text.push_str(&format!("notifications: {}\n", notices.len()));
        for notice in notices {
            text.push_str(&format!(
                "  - {} ({})\n",
                notice["id"].as_str().unwrap_or_default(),
                notice["kind"].as_str().unwrap_or_default()
            ));
        }
    }
    text.trim_end_matches('\n').to_owned()
}

pub(super) fn assets_list(parsed: &Parsed) -> Outcome {
    with_monitor(|_, monitor, _| match monitor.assets() {
        Ok(payload) => emit(parsed, &payload, render_assets),
        Err(error) => stderr(error),
    })
}

pub(super) fn assets_add(parsed: &Parsed) -> Outcome {
    let value = parsed
        .positional
        .first()
        .cloned()
        .or_else(|| parsed.flags.get("value").cloned())
        .unwrap_or_default();
    let kind = string_flag_or(parsed, "kind", "email");
    with_monitor(|_, monitor, _| {
        let mut args = Map::new();
        args.insert("action".to_owned(), json!("add"));
        args.insert("kind".to_owned(), json!(kind));
        args.insert("value".to_owned(), json!(value.trim()));
        args.insert("confirm".to_owned(), json!(true));
        update_and_render(parsed, monitor, Value::Object(args))
    })
}

fn asset_id_action(parsed: &Parsed, action: &'static str) -> Outcome {
    let wanted = match target(parsed) {
        Ok(value) => value,
        Err(error) => return stderr(error),
    };
    with_monitor(|_, monitor, _| {
        let asset = match resolve_asset(monitor, &wanted) {
            Ok(Some(asset)) => asset,
            Ok(None) => return stderr("unknown asset"),
            Err(error) => return stderr(error),
        };
        if action == "enable" && !bool_flag(parsed, "confirm") {
            return stderr(individual_privacy_notice(&asset));
        }
        let mut args = Map::new();
        args.insert("action".to_owned(), json!(action));
        args.insert("id".to_owned(), asset["id"].clone());
        args.insert("confirm".to_owned(), json!(true));
        update_and_render(parsed, monitor, Value::Object(args))
    })
}

pub(super) fn assets_remove(parsed: &Parsed) -> Outcome {
    asset_id_action(parsed, "remove")
}

pub(super) fn assets_enable(parsed: &Parsed) -> Outcome {
    asset_id_action(parsed, "enable")
}

pub(super) fn assets_disable(parsed: &Parsed) -> Outcome {
    asset_id_action(parsed, "disable")
}

pub(super) fn assets_set_primary(parsed: &Parsed) -> Outcome {
    asset_id_action(parsed, "set-primary")
}

pub(super) fn settings(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    args.insert("action".to_owned(), json!("settings"));
    args.insert("confirm".to_owned(), json!(true));
    let mut supplied = false;
    for (flag, field) in [
        ("enabled", "enabled"),
        ("email-notifications", "email_notifications"),
        ("mac-notifications", "mac_notifications"),
        ("monthly", "monthly"),
    ] {
        if let Some(value) = parsed.flags.get(flag) {
            args.insert(field.to_owned(), json!(value == "true"));
            supplied = true;
        }
    }
    if !supplied {
        return stderr(
            "no monitoring setting supplied: use --enabled true|false, --email-notifications true|false, --mac-notifications true|false, or --monthly true|false",
        );
    }
    if !bool_flag(parsed, "confirm") {
        if args.get("enabled") == Some(&json!(true)) {
            return stderr(MASTER_PRIVACY_NOTICE);
        }
        return stderr("explicit confirmation required: re-run with --confirm");
    }
    with_monitor(|_, monitor, _| {
        let payload = Value::Object(args);
        update_and_render(parsed, monitor, payload)
    })
}

fn pending_email_count(store: &Store) -> Result<i64, String> {
    store
        .connection()
        .query_row(
            "SELECT count(*) FROM monitor_notifications WHERE email=1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| "monitor: notification query failed".to_owned())
}

fn notification_recipient(
    monitor: &symeraseme_core::monitor::Monitor<'_>,
    emails: &[String],
) -> Result<String, String> {
    let payload = monitor.assets()?;
    let own: Vec<String> = emails
        .iter()
        .map(|email| email.trim().to_owned())
        .filter(|email| !email.is_empty())
        .collect();
    if own.is_empty() {
        return Err("monitoring email requires a profile email address".to_owned());
    }
    let assets = payload["assets"].as_array().cloned().unwrap_or_default();
    if let Some(primary) = assets
        .iter()
        .find(|asset| asset["primary"].as_bool().unwrap_or(false))
        .and_then(|asset| asset["value"].as_str())
        .map(str::trim)
        && own.iter().any(|email| email.eq_ignore_ascii_case(primary))
    {
        return Ok(primary.to_owned());
    }
    Ok(own[0].clone())
}

/// Sends pending generic email notifications only to the user's own profile
/// address, through the configured SMTP transport and the normal `execute`
/// consent token. The email channel is controlled by the monitor settings;
/// no findings or addresses are put in the message body.
pub(super) fn deliver_pending_notifications(
    store: &Store,
    monitor: &symeraseme_core::monitor::Monitor<'_>,
    parsed: &Parsed,
    now: i64,
    emails: &[String],
) -> Result<usize, String> {
    if pending_email_count(store)? == 0 {
        return Ok(0);
    }
    let config = symeraseme_core::email::config::load_smtp_config()?
        .ok_or_else(|| "monitoring email requires configured SMTP settings".to_owned())?;
    let recipient = notification_recipient(monitor, emails)?;
    consent_gate(parsed).map_err(|error| format!("monitoring email consent required: {error}"))?;
    let from = config.from.clone();
    let transport = symeraseme_core::email::NetSmtpTransport::new(config);
    let timestamp = OffsetDateTime::from_unix_timestamp(now)
        .map_err(|error| format!("invalid notification time: {error}"))?;
    monitor.deliver_email(|kind| {
        let subject = match kind {
            "footprint" => "EraseMe footprint update",
            "alert" => "EraseMe monitoring alert",
            _ => "EraseMe monitoring notification",
        };
        let message = symeraseme_core::email::EmailMessage {
            to: recipient.clone(),
            subject: subject.to_owned(),
            body: "A new notification is waiting in EraseMe. Open the local app to review it."
                .to_owned(),
            cc: String::new(),
            bcc: String::new(),
        };
        symeraseme_core::email::send_message_at(
            &message,
            &from,
            timestamp,
            time::UtcOffset::UTC,
            "",
            &transport,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    })
}

pub(super) fn check(parsed: &Parsed) -> Outcome {
    let dry_run = bool_flag(parsed, "dry-run");
    let scheduled = bool_flag(parsed, "scheduled");
    with_monitor(|store, monitor, emails| {
        let now = now_utc().unix_timestamp();
        let mut result = match monitor.check(now, dry_run, scheduled) {
            Ok(result) => result,
            Err(error) => return stderr(error),
        };
        let sent = if dry_run {
            0
        } else {
            match deliver_pending_notifications(store, monitor, parsed, now, emails) {
                Ok(sent) => sent,
                Err(error) => return stderr(error),
            }
        };
        if let Some(object) = result.as_object_mut() {
            object.insert("notifications_sent".to_owned(), json!(sent));
        }
        emit(parsed, &result, render_check)
    })
}

pub(super) fn render_check(result: &Value) -> String {
    if !result["enabled"].as_bool().unwrap_or(false) {
        return format!(
            "monitoring disabled: {} planned check(s)",
            result["checks"].as_array().map(Vec::len).unwrap_or(0)
        );
    }
    let mut text = if result["dry_run"].as_bool().unwrap_or(false) {
        format!(
            "monitoring dry run: {} planned check(s)",
            result["checks"].as_array().map(Vec::len).unwrap_or(0)
        )
    } else {
        format!(
            "monitoring check: {} new alert(s), {} error(s)",
            result["new_alerts"].as_i64().unwrap_or(0),
            result["errors"].as_array().map(Vec::len).unwrap_or(0)
        )
    };
    if let Some(checks) = result["checks"].as_array() {
        for check in checks {
            text.push_str(&format!(
                "\n  check {} ({})",
                check["email"].as_str().unwrap_or_default(),
                check["id"].as_str().unwrap_or_default()
            ));
        }
    }
    let errors = result["errors"].as_array().cloned().unwrap_or_default();
    for error in errors {
        text.push_str(&format!(
            "\n  error {} from {}: {}",
            error["asset_id"].as_str().unwrap_or_default(),
            error["source"].as_str().unwrap_or_default(),
            error["error"].as_str().unwrap_or_default()
        ));
    }
    let sent = result["notifications_sent"].as_i64().unwrap_or(0);
    if sent > 0 {
        text.push_str(&format!("\nnotifications: {sent} email(s) sent"));
    }
    text
}

pub(super) fn alerts_list(parsed: &Parsed) -> Outcome {
    let state = string_flag(parsed, "state");
    let sort = string_flag_or(parsed, "sort", "date");
    with_monitor(|_, monitor, _| match monitor.alerts(&state, &sort) {
        Ok(payload) => emit(parsed, &payload, render_alerts),
        Err(error) => stderr(error),
    })
}

fn render_alerts(payload: &Value) -> String {
    let alerts = payload["alerts"].as_array().cloned().unwrap_or_default();
    let mut text = format!(
        "alerts: {} unresolved, {} resolved",
        payload["unresolved"].as_i64().unwrap_or(0),
        payload["resolved"].as_i64().unwrap_or(0)
    );
    for alert in alerts {
        text.push_str(&format!(
            "\n  {} {} {} {} ({} step(s))",
            alert["state"].as_str().unwrap_or_default(),
            alert["risk"].as_str().unwrap_or_default(),
            alert["address"].as_str().unwrap_or_default(),
            alert["id"].as_str().unwrap_or_default(),
            alert["steps"].as_array().map(Vec::len).unwrap_or(0)
        ));
    }
    text
}

pub(super) fn alerts_show(parsed: &Parsed) -> Outcome {
    let id = match target(parsed) {
        Ok(value) => value,
        Err(error) => return stderr(error),
    };
    with_monitor(|_, monitor, _| match monitor.show(&id) {
        Ok(alert) => emit(parsed, &alert, render_alert),
        Err(error) => stderr(error),
    })
}

fn render_alert(alert: &Value) -> String {
    let mut text = format!(
        "alert {}: {} ({}) address={} discovered_at={}",
        alert["id"].as_str().unwrap_or_default(),
        alert["state"].as_str().unwrap_or_default(),
        alert["risk"].as_str().unwrap_or_default(),
        alert["address"].as_str().unwrap_or_default(),
        alert["discovered_at"].as_i64().unwrap_or(0)
    );
    if let Some(at) = alert["resolved_at"].as_i64() {
        text.push_str(&format!(" resolved_at={at}"));
    }
    if let Some(steps) = alert["steps"].as_array() {
        for step in steps {
            text.push_str(&format!(
                "\n  [{}] {} ({})",
                if step["done"].as_bool().unwrap_or(false) {
                    "x"
                } else {
                    " "
                },
                step["text"].as_str().unwrap_or_default(),
                step["id"].as_str().unwrap_or_default()
            ));
        }
    }
    if let Some(history) = alert["history"].as_array() {
        for event in history {
            text.push_str(&format!(
                "\n  {} at {} {}",
                event["action"].as_str().unwrap_or_default(),
                event["at"].as_i64().unwrap_or(0),
                event["note"].as_str().unwrap_or_default()
            ));
        }
    }
    text
}

fn alert_state_action(parsed: &Parsed, action: &'static str) -> Outcome {
    let id = match target(parsed) {
        Ok(value) => value,
        Err(error) => return stderr(error),
    };
    with_monitor(|_, monitor, _| {
        let mut args = Map::new();
        args.insert("id".to_owned(), json!(id));
        args.insert("action".to_owned(), json!(action));
        args.insert("note".to_owned(), json!(string_flag(parsed, "note")));
        args.insert("confirm".to_owned(), json!(true));
        match monitor.update_alert(&Value::Object(args), now_utc().unix_timestamp()) {
            Ok(alert) => emit(parsed, &alert, render_alert),
            Err(error) => stderr(error),
        }
    })
}

pub(super) fn alerts_resolve(parsed: &Parsed) -> Outcome {
    alert_state_action(parsed, "resolve")
}

pub(super) fn alerts_reopen(parsed: &Parsed) -> Outcome {
    alert_state_action(parsed, "reopen")
}

pub(super) fn alerts_fix(parsed: &Parsed) -> Outcome {
    let id = match target(parsed) {
        Ok(value) => value,
        Err(error) => return stderr(error),
    };
    let create_tasks = bool_flag(parsed, "create-tasks");
    with_monitor(|_, monitor, _| {
        if !create_tasks {
            return match monitor.show(&id) {
                Ok(alert) => emit(parsed, &alert, render_alert),
                Err(error) => stderr(error),
            };
        }
        let args = json!({
            "id": id,
            "action": "create_tasks",
            "confirm": true,
        });
        match monitor.update_alert(&args, now_utc().unix_timestamp()) {
            Ok(alert) => emit(parsed, &alert, render_alert),
            Err(error) => stderr(error),
        }
    })
}
