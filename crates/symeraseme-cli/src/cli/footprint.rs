//! CLI wiring for the local, offline digital footprint inventory.
//!
//! All state stays in the local event store. The CLI only maps flags and
//! positional arguments onto the fixed core actions; scoring summaries are
//! opt-in and Google Takeout import delegates entirely to the core parser.

use super::*;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use symeraseme_core::footprint;

fn stderr(message: impl AsRef<str>) -> Outcome {
    Outcome::Stderr(format!("{}\n", message.as_ref()).into_bytes())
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

fn run_action(
    _parsed: &Parsed,
    action: &str,
    args: Value,
    handle: impl FnOnce(&Value) -> Outcome,
) -> Outcome {
    let store = match open_store() {
        Ok(store) => store,
        Err(error) => return stderr(error),
    };
    with_store_outcome(store, |store| {
        let emails = match super::monitor::profile_emails() {
            Ok(emails) => emails,
            Err(error) => return stderr(error),
        };
        let monitor = match symeraseme_core::monitor::Monitor::open(store, &emails) {
            Ok(monitor) => monitor,
            Err(error) => return stderr(error),
        };
        let alerts = match monitor.alerts("", "date") {
            Ok(payload) => payload["alerts"].as_array().cloned().unwrap_or_default(),
            Err(error) => return stderr(error),
        };
        let result =
            match footprint::execute(store, action, &args, &alerts, now_utc().unix_timestamp()) {
                Ok(result) => result,
                Err(error) => return stderr(error),
            };
        handle(&result)
    })
}

fn provided<'a>(parsed: &'a Parsed, name: &str) -> Option<&'a String> {
    parsed.flags.get(name)
}

fn insert_string(args: &mut Map<String, Value>, key: &str, parsed: &Parsed, flag: &str) {
    if let Some(value) = provided(parsed, flag) {
        args.insert(key.to_owned(), json!(value));
    }
}

fn positional_target(parsed: &Parsed, flag: &str, label: &str) -> Result<String, String> {
    parsed
        .positional
        .first()
        .cloned()
        .or_else(|| parsed.flags.get(flag).cloned())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{label} is required"))
}

fn render_profile(profile: &Value) -> String {
    let id = profile["id"].as_str().unwrap_or_default();
    let platform = profile["platform"].as_str().unwrap_or_default();
    let category = profile["category"].as_str().unwrap_or_default();
    let state = profile["state"].as_str().unwrap_or_default();
    let username = profile["username"].as_str().unwrap_or_default();
    let url = profile["url"].as_str().unwrap_or_default();
    let mut line = format!("profile {id}: {platform} ({category}) state={state}");
    if !username.is_empty() {
        line.push_str(&format!(" username={username}"));
    }
    if !url.is_empty() {
        line.push_str(&format!(" url={url}"));
    }
    line
}

fn render_profiles(payload: &Value) -> String {
    let profiles = payload["profiles"].as_array().cloned().unwrap_or_default();
    let mut text = format!("profiles: {}", profiles.len());
    for profile in profiles {
        text.push('\n');
        text.push_str(&render_profile(&profile));
    }
    text
}

fn render_profile_change(payload: &Value) -> String {
    let profile = &payload["profile"];
    let profiles = payload["profiles"].as_array().map(Vec::len).unwrap_or(0);
    format!("{}\nactive profiles: {profiles}", render_profile(profile))
}

pub(super) fn overview(parsed: &Parsed) -> Outcome {
    run_action(parsed, "overview", json!({}), |result| {
        emit(parsed, result, |value| {
            let mut text = format!(
                "footprint score: {} ({})\nsummary: {}",
                value["score"].as_i64().unwrap_or(0),
                value["level"].as_str().unwrap_or("low"),
                value["summary"].as_str().unwrap_or_default()
            );
            let risks = value["top_risks"].as_array().cloned().unwrap_or_default();
            if !risks.is_empty() {
                text.push_str("\ntop risks:");
                for risk in risks {
                    text.push_str(&format!("\n  - {}", risk.as_str().unwrap_or_default()));
                }
            }
            text.push_str(&format!(
                "\nprofiles: {}\ntimeline events: {}\nlocations: {}\nplan steps: {}",
                value["profiles"].as_array().map(Vec::len).unwrap_or(0),
                value["timeline"].as_array().map(Vec::len).unwrap_or(0),
                value["locations"].as_array().map(Vec::len).unwrap_or(0),
                value["plan"].as_array().map(Vec::len).unwrap_or(0)
            ));
            text
        })
    })
}

pub(super) fn profiles_list(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    insert_string(&mut args, "state", parsed, "state");
    if provided(parsed, "include-dismissed").is_some() {
        args.insert(
            "include_dismissed".to_owned(),
            json!(bool_flag(parsed, "include-dismissed")),
        );
    }
    if provided(parsed, "detail").is_some() {
        args.insert("detail".to_owned(), json!(bool_flag(parsed, "detail")));
    }
    run_action(parsed, "list", Value::Object(args), |result| {
        emit(parsed, result, render_profiles)
    })
}

pub(super) fn profiles_add(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    let platform = provided(parsed, "platform")
        .cloned()
        .or_else(|| parsed.positional.first().cloned())
        .unwrap_or_default();
    let username = provided(parsed, "username")
        .cloned()
        .or_else(|| parsed.positional.get(1).cloned())
        .unwrap_or_default();
    args.insert("platform".to_owned(), json!(platform));
    if !username.is_empty() || provided(parsed, "username").is_some() {
        args.insert("username".to_owned(), json!(username));
    }
    insert_string(&mut args, "category", parsed, "category");
    insert_string(&mut args, "url", parsed, "url");
    insert_string(&mut args, "source", parsed, "source");
    insert_string(&mut args, "state", parsed, "state");
    insert_string(&mut args, "id", parsed, "id");
    insert_string(&mut args, "public_name", parsed, "public-name");
    insert_string(&mut args, "public_photo_url", parsed, "public-photo-url");
    insert_string(&mut args, "display_name", parsed, "display-name");
    insert_string(
        &mut args,
        "public_profile_url",
        parsed,
        "public-profile-url",
    );
    if let Some(raw) = provided(parsed, "latitude") {
        match raw.parse::<f64>() {
            Ok(value) => {
                args.insert("latitude".to_owned(), json!(value));
            }
            Err(_) => return stderr(format!("invalid --latitude value: {raw}")),
        }
    }
    if let Some(raw) = provided(parsed, "longitude") {
        match raw.parse::<f64>() {
            Ok(value) => {
                args.insert("longitude".to_owned(), json!(value));
            }
            Err(_) => return stderr(format!("invalid --longitude value: {raw}")),
        }
    }
    insert_string(&mut args, "precision", parsed, "precision");
    insert_string(&mut args, "label", parsed, "label");
    if let Some(raw) = provided(parsed, "location-json") {
        match serde_json::from_str::<Value>(raw) {
            Ok(value) => {
                args.insert("location".to_owned(), value);
            }
            Err(error) => return stderr(format!("invalid --location-json: {error}")),
        }
    }
    if let Some(raw) = provided(parsed, "activity-json") {
        match serde_json::from_str::<Value>(raw) {
            Ok(value) => {
                args.insert("activity".to_owned(), value);
            }
            Err(error) => return stderr(format!("invalid --activity-json: {error}")),
        }
    }
    run_action(parsed, "add", Value::Object(args), |result| {
        emit(parsed, result, render_profile_change)
    })
}

fn profile_state_action(parsed: &Parsed, action: &'static str) -> Outcome {
    let id = match positional_target(parsed, "id", "profile id") {
        Ok(value) => value,
        Err(error) => return stderr(error),
    };
    run_action(parsed, action, json!({"id": id}), |result| {
        emit(parsed, result, render_profile_change)
    })
}

pub(super) fn profiles_confirm(parsed: &Parsed) -> Outcome {
    profile_state_action(parsed, "confirm")
}

pub(super) fn profiles_dismiss(parsed: &Parsed) -> Outcome {
    profile_state_action(parsed, "dismiss")
}

pub(super) fn timeline(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    insert_string(&mut args, "type", parsed, "type");
    run_action(parsed, "timeline", Value::Object(args), |result| {
        emit(parsed, result, |value| {
            let events = value["timeline"].as_array().cloned().unwrap_or_default();
            let mut text = format!("timeline: {}", events.len());
            for event in events {
                text.push_str(&format!(
                    "\n  {} {} {} ({})",
                    event["timestamp"].as_i64().unwrap_or(0),
                    event["type"].as_str().unwrap_or_default(),
                    event["title"].as_str().unwrap_or_default(),
                    event["id"].as_str().unwrap_or_default()
                ));
            }
            text
        })
    })
}

pub(super) fn score(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    if provided(parsed, "summary").is_some() {
        args.insert("summary".to_owned(), json!(bool_flag(parsed, "summary")));
    }
    run_action(parsed, "score", Value::Object(args), |result| {
        emit(parsed, result, |value| {
            let mut text = format!(
                "score: {} ({})\nsummary: {}",
                value["score"].as_i64().unwrap_or(0),
                value["level"].as_str().unwrap_or("low"),
                value["summary"].as_str().unwrap_or_default()
            );
            text.push_str(&format!(
                "\nsummary_source: {}",
                value["summary_source"].as_str().unwrap_or("template")
            ));
            let risks = value["top_risks"].as_array().cloned().unwrap_or_default();
            if !risks.is_empty() {
                text.push_str("\ntop_risks:");
                for risk in risks {
                    text.push_str(&format!("\n  - {}", risk.as_str().unwrap_or_default()));
                }
            }
            let factors = value["factors"].as_array().cloned().unwrap_or_default();
            text.push_str(&format!("\nfactors: {}", factors.len()));
            for factor in factors {
                text.push_str(&format!(
                    "\n  - {} ({}) points={} count={} weight={}",
                    factor["label"].as_str().unwrap_or_default(),
                    factor["id"].as_str().unwrap_or_default(),
                    factor["points"].as_i64().unwrap_or(0),
                    factor["count"].as_i64().unwrap_or(0),
                    factor["weight"].as_i64().unwrap_or(0)
                ));
            }
            text
        })
    })
}

pub(super) fn plan(parsed: &Parsed) -> Outcome {
    let create_tasks = bool_flag(parsed, "create-tasks");
    run_action(
        parsed,
        "plan",
        json!({"create_tasks": create_tasks}),
        |result| {
            emit(parsed, result, |value| {
                let steps = value["plan"].as_array().cloned().unwrap_or_default();
                let mut text = format!(
                    "plan: {} step(s), {} task(s) created",
                    steps.len(),
                    value["created_tasks"].as_i64().unwrap_or(0)
                );
                for step in steps {
                    let links = step["links"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|link| link.as_str().map(str::to_owned))
                        .collect::<Vec<_>>()
                        .join(", ");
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
                    if !links.is_empty() {
                        text.push_str(&format!(" links: {links}"));
                    }
                }
                text
            })
        },
    )
}

pub(super) fn report(parsed: &Parsed) -> Outcome {
    let mut args = Map::new();
    args.insert("redact".to_owned(), json!(bool_flag(parsed, "redact")));
    if provided(parsed, "summary").is_some() {
        args.insert("summary".to_owned(), json!(bool_flag(parsed, "summary")));
    }
    let format = if bool_flag(parsed, "json") {
        Ok("json")
    } else {
        persistent_format(parsed)
    };
    let file = parsed.local_output.clone().unwrap_or_default();
    run_action(parsed, "report", Value::Object(args), |result| {
        let html = result["report_html"].as_str().unwrap_or_default();
        if !file.is_empty()
            && let Err(error) = write_private_report(Path::new(&file), html.as_bytes())
        {
            return stderr(format!("cannot write report {file}: {error}"));
        }
        match format {
            Err(outcome) => outcome,
            Ok("json") => match json_line(result) {
                Ok(bytes) => Outcome::Stdout(bytes),
                Err(error) => stderr(error.to_string()),
            },
            Ok(_) if !file.is_empty() => {
                Outcome::Stdout(format!("wrote report to {file}\n").into_bytes())
            }
            Ok(_) => {
                let mut text = html.to_owned();
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                Outcome::Stdout(text.into_bytes())
            }
        }
    })
}

fn write_private_report(path: &Path, content: &[u8]) -> io::Result<()> {
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "report path has no file name")
    })?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut temp = None;
    let mut file = None;
    for attempt in 0..16u32 {
        let mut name = OsString::from(".");
        name.push(file_name);
        name.push(format!(".{}.{nanos}.{attempt}.tmp", std::process::id()));
        let candidate = parent.join(name);
        match options.open(&candidate) {
            Ok(opened) => {
                temp = Some(candidate);
                file = Some(opened);
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let (temp, mut file) = match (temp, file) {
        (Some(temp), Some(file)) => (temp, file),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not create a private temporary report file",
            ));
        }
    };
    let result = (|| -> io::Result<()> {
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(super) fn scan(parsed: &Parsed) -> Outcome {
    let usernames = provided(parsed, "usernames").filter(|value| !value.trim().is_empty());
    let raw = match (usernames, bool_flag(parsed, "registrations")) {
        (Some(_), true) => {
            return stderr("--usernames and --registrations are separate checks; use one per run");
        }
        (None, true) => return scan_registrations(parsed),
        (Some(value), false) => value.clone(),
        (None, false) => return stderr("--usernames or --registrations is required"),
    };
    let usernames: Vec<String> = raw.split(',').map(str::trim).map(str::to_owned).collect();
    let mut clean = Vec::new();
    for username in &usernames {
        match footprint::validate_username(username) {
            Ok(username) => clean.push(username),
            Err(error) => return stderr(error),
        }
    }
    let dry_run = bool_flag(parsed, "dry-run");
    let sites = match footprint::site_names() {
        Ok(sites) => sites,
        Err(error) => return stderr(error),
    };
    if dry_run {
        let payload = json!({
            "dry_run": true,
            "usernames": clean,
            "sites": sites,
            "requests": 0,
        });
        return emit(parsed, &payload, |value| {
            format!(
                "dry run: {} username(s), {} site(s), no network requests and no writes",
                value["usernames"].as_array().map(Vec::len).unwrap_or(0),
                value["sites"].as_array().map(Vec::len).unwrap_or(0)
            )
        });
    }
    if !bool_flag(parsed, "confirm") {
        return stderr("explicit confirmation required for live public HTTPS lookups");
    }
    let outcome = match footprint::scan_with_transport(&clean, &footprint::LiveScanTransport) {
        Ok(outcome) => outcome,
        Err(error) => return stderr(error),
    };
    let store = match open_store() {
        Ok(store) => store,
        Err(error) => return stderr(error),
    };
    with_store_outcome(store, |store| {
        let profiles =
            match footprint::record_hits(store, &outcome.hits, now_utc().unix_timestamp()) {
                Ok(profiles) => profiles,
                Err(error) => return stderr(error),
            };
        let mut payload = match serde_json::to_value(&outcome) {
            Ok(value) => value,
            Err(error) => return stderr(error.to_string()),
        };
        let profiles: Vec<Value> = profiles
            .iter()
            .map(footprint::Profile::summary_value)
            .collect();
        if let Some(object) = payload.as_object_mut() {
            object.insert("recorded".to_owned(), json!(profiles.len()));
            object.insert("profiles".to_owned(), json!(profiles));
        }
        emit(parsed, &payload, render_scan)
    })
}

/// Checks the enabled monitored email addresses at the curated services.
fn scan_registrations(parsed: &Parsed) -> Outcome {
    let services = match footprint::registrations::services() {
        Ok(services) => services,
        Err(error) => return stderr(error),
    };
    let names: Vec<&str> = services
        .iter()
        .map(|service| service.name.as_str())
        .collect();
    if bool_flag(parsed, "dry-run") {
        let payload = json!({
            "dry_run": true,
            "addresses": "enabled monitored email addresses",
            "services": names,
            "requests": 0,
        });
        return emit(parsed, &payload, |_| {
            format!(
                "dry run: every enabled monitored email address would be sent to {}; no network requests and no writes",
                names.join(", ")
            )
        });
    }
    if !bool_flag(parsed, "confirm") {
        return stderr(format!(
            "Privacy notice: this check sends every enabled monitored email address in full to {}.\nexplicit confirmation required: re-run with --confirm to contact these services",
            names.join(", ")
        ));
    }
    super::monitor::with_monitor(|store, monitor, _| {
        let assets = match monitor.assets() {
            Ok(payload) => payload,
            Err(error) => return stderr(error),
        };
        let addresses: Vec<String> = assets["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|asset| asset["kind"] == "email" && asset["enabled"] == true)
            .filter_map(|asset| asset["value"].as_str().map(str::to_owned))
            .collect();
        if addresses.is_empty() {
            return stderr(
                "no enabled monitored email address; enable one with `symeraseme monitor assets enable`",
            );
        }
        let recorded = footprint::registrations::check_with_transport(
            &addresses,
            &footprint::LiveRegistrationTransport,
        )
        .and_then(|results| {
            let now = now_utc().unix_timestamp();
            footprint::record_registrations(store, &results, now)
                .map(|profiles| (results, profiles))
        });
        match recorded {
            Ok((results, profiles)) => {
                let profiles: Vec<Value> = profiles
                    .iter()
                    .map(footprint::Profile::summary_value)
                    .collect();
                let payload = json!({
                    "services": names,
                    "results": results,
                    "recorded": profiles.len(),
                    "profiles": profiles,
                });
                emit(parsed, &payload, render_registrations)
            }
            Err(error) => stderr(error),
        }
    })
}

fn render_registrations(payload: &Value) -> String {
    let results = payload["results"].as_array().cloned().unwrap_or_default();
    let mut text = format!(
        "registration check: {} answer(s), {} registered, {} recorded",
        results.len(),
        results
            .iter()
            .filter(|result| result["status"] == "registered")
            .count(),
        payload["recorded"].as_u64().unwrap_or(0)
    );
    for result in results {
        text.push_str(&format!(
            "\n{}: {} {}",
            result["status"].as_str().unwrap_or("unknown"),
            result["name"].as_str().unwrap_or_default(),
            result["address"].as_str().unwrap_or_default()
        ));
    }
    text
}

fn render_scan(payload: &Value) -> String {
    let results = payload["results"].as_array().cloned().unwrap_or_default();
    let mut text = format!(
        "public username scan: {} site check(s), {} hit(s), {} recorded",
        results.len(),
        payload["hits"].as_array().map(Vec::len).unwrap_or(0),
        payload["recorded"].as_u64().unwrap_or(0)
    );
    for result in results {
        text.push_str(&format!(
            "\n{}: {} {} ({})",
            result["status"].as_str().unwrap_or("unknown"),
            result["site"].as_str().unwrap_or_default(),
            result["username"].as_str().unwrap_or_default(),
            result["url"].as_str().unwrap_or_default()
        ));
    }
    text
}

pub(super) fn import_google_takeout(parsed: &Parsed) -> Outcome {
    let path = match positional_target(parsed, "path", "Google Takeout path") {
        Ok(path) => path,
        Err(error) => return stderr(error),
    };
    run_action(
        parsed,
        "import_google_takeout",
        json!({"path": path}),
        |result| {
            emit(parsed, result, |value| {
                format!(
                    "imported {} profile(s), skipped {} item(s)",
                    value["imported"].as_i64().unwrap_or(0),
                    value["skipped"].as_i64().unwrap_or(0)
                )
            })
        },
    )
}
