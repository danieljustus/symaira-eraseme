//! CLI wiring for local monitoring: assets, settings, checks and alerts.
//!
//! All monitoring state stays in the local event store. Addresses are sent to
//! lookup providers only after an explicit enabled choice and `--confirm`, and
//! email delivery uses the configured SMTP transport with the normal outbound
//! mail consent token.

use super::*;

const MASTER_PRIVACY_NOTICE: &str = "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If you configure the optional SYMERASEME_HIBP_KEY_REF API key reference, those complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after you enable them; phone numbers, payment cards and credentials are not looked up.\nRe-run with --confirm to confirm that you have read this notice and want to send the complete email addresses to these providers.";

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
    operation: impl FnOnce(&Store, &symeraseme_core::monitor::Monitor<'_>, &[String]) -> Answer,
) -> Answer {
    with_store(|store| {
        let emails = profile_emails()?;
        let monitor = symeraseme_core::monitor::Monitor::open(store, &emails)?;
        operation(store, &monitor, &emails)
    })
}

pub(super) fn all_alerts(
    monitor: &symeraseme_core::monitor::Monitor<'_>,
) -> Result<Vec<Value>, String> {
    let payload = monitor.alerts("", "date")?;
    Ok(payload["alerts"].as_array().cloned().unwrap_or_default())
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

pub(super) fn assets_list(parsed: &Parsed) -> Answer {
    with_monitor(|_, monitor, _| emit(parsed, &monitor.assets()?, render_assets))
}

pub(super) fn assets_add(parsed: &Parsed) -> Answer {
    let value = parsed
        .positional
        .first()
        .cloned()
        .unwrap_or_else(|| string_flag(parsed, "value"));
    with_monitor(|_, monitor, _| {
        let args = json!({
            "action": "add",
            "kind": string_flag_or(parsed, "kind", "email"),
            "value": value.trim(),
            "confirm": true,
        });
        emit(parsed, &monitor.update(&args)?, render_assets)
    })
}

pub(super) fn asset_id_action(parsed: &Parsed, action: &'static str) -> Answer {
    let wanted = positional_target(parsed, "id", "asset or alert id")?;
    with_monitor(|_, monitor, _| {
        let asset = resolve_asset(monitor, &wanted)?.ok_or("unknown asset")?;
        if action == "enable" && !bool_flag(parsed, "confirm") {
            return Err(individual_privacy_notice(&asset).into());
        }
        let args = json!({"action": action, "id": asset["id"], "confirm": true});
        emit(parsed, &monitor.update(&args)?, render_assets)
    })
}

pub(super) fn settings(parsed: &Parsed) -> Answer {
    let mut args = json!({"action": "settings", "confirm": true});
    let mut supplied = false;
    for (flag, field) in [
        ("enabled", "enabled"),
        ("email-notifications", "email_notifications"),
        ("mac-notifications", "mac_notifications"),
        ("monthly", "monthly"),
    ] {
        if parsed.flags.contains_key(flag) {
            args[field] = json!(bool_flag(parsed, flag));
            supplied = true;
        }
    }
    if !supplied {
        return Err(
            "no monitoring setting supplied: use --enabled true|false, --email-notifications true|false, --mac-notifications true|false, or --monthly true|false".into(),
        );
    }
    if !bool_flag(parsed, "confirm") {
        return Err(if bool_flag(parsed, "enabled") {
            MASTER_PRIVACY_NOTICE.into()
        } else {
            "explicit confirmation required: re-run with --confirm".into()
        });
    }
    with_monitor(|_, monitor, _| emit(parsed, &monitor.update(&args)?, render_assets))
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

pub(super) fn check(parsed: &Parsed) -> Answer {
    let dry_run = bool_flag(parsed, "dry-run");
    let scheduled = bool_flag(parsed, "scheduled");
    with_monitor(|store, monitor, emails| {
        let now = now_utc().unix_timestamp();
        let mut result = monitor.check(now, dry_run, scheduled)?;
        let sent = if dry_run {
            0
        } else {
            deliver_pending_notifications(store, monitor, parsed, now, emails)?
        };
        result["notifications_sent"] = json!(sent);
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

pub(super) fn alerts_list(parsed: &Parsed) -> Answer {
    let state = string_flag(parsed, "state");
    let sort = string_flag_or(parsed, "sort", "date");
    with_monitor(|_, monitor, _| emit(parsed, &monitor.alerts(&state, &sort)?, render_alerts))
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

pub(super) fn alerts_show(parsed: &Parsed) -> Answer {
    let id = positional_target(parsed, "id", "asset or alert id")?;
    with_monitor(|_, monitor, _| emit(parsed, &monitor.show(&id)?, render_alert))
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

pub(super) fn alert_state_action(parsed: &Parsed, action: &'static str) -> Answer {
    let id = positional_target(parsed, "id", "asset or alert id")?;
    with_monitor(|_, monitor, _| {
        let args = json!({
            "id": id,
            "action": action,
            "note": string_flag(parsed, "note"),
            "confirm": true,
        });
        let alert = monitor.update_alert(&args, now_utc().unix_timestamp())?;
        emit(parsed, &alert, render_alert)
    })
}

pub(super) fn alerts_fix(parsed: &Parsed) -> Answer {
    if !bool_flag(parsed, "create-tasks") {
        return alerts_show(parsed);
    }
    let id = positional_target(parsed, "id", "asset or alert id")?;
    with_monitor(|_, monitor, _| {
        let args = json!({"id": id, "action": "create_tasks", "confirm": true});
        let alert = monitor.update_alert(&args, now_utc().unix_timestamp())?;
        emit(parsed, &alert, render_alert)
    })
}
