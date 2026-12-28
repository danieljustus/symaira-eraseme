//! CLI wiring for the local, offline digital footprint inventory.
//!
//! All state stays in the local event store. The CLI only maps flags and
//! positional arguments onto the fixed core actions; scoring summaries are
//! opt-in and Google Takeout import delegates entirely to the core parser.

use super::*;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use symeraseme_core::footprint;

fn run_action(action: &str, args: Value, handle: impl FnOnce(&Value) -> Answer) -> Answer {
    super::monitor::with_monitor(|store, monitor, _| {
        let alerts = super::monitor::all_alerts(monitor)?;
        let now = now_utc().unix_timestamp();
        handle(&footprint::execute(store, action, &args, &alerts, now)?)
    })
}

/// Passes the given flags on under their core names.
fn insert_strings(args: &mut Value, parsed: &Parsed, flags: &[&str]) {
    for flag in flags {
        if let Some(value) = parsed.flags.get(*flag) {
            args[flag.replace('-', "_")] = json!(value);
        }
    }
}

fn insert_bools(args: &mut Value, parsed: &Parsed, flags: &[&str]) {
    for flag in flags {
        if parsed.flags.contains_key(*flag) {
            args[flag.replace('-', "_")] = json!(bool_flag(parsed, flag));
        }
    }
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

pub(super) fn overview(parsed: &Parsed) -> Answer {
    run_action("overview", json!({}), |result| {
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

pub(super) fn profiles_list(parsed: &Parsed) -> Answer {
    let mut args = json!({});
    insert_strings(&mut args, parsed, &["state"]);
    insert_bools(&mut args, parsed, &["include-dismissed", "detail"]);
    run_action("list", args, |result| emit(parsed, result, render_profiles))
}

pub(super) fn profiles_add(parsed: &Parsed) -> Answer {
    let given = |flag: &str, position: usize| {
        let value = parsed.flags.get(flag);
        value.or_else(|| parsed.positional.get(position)).cloned()
    };
    let mut args = json!({"platform": given("platform", 0).unwrap_or_default()});
    if let Some(username) = given("username", 1)
        && (!username.is_empty() || parsed.flags.contains_key("username"))
    {
        args["username"] = json!(username);
    }
    insert_strings(
        &mut args,
        parsed,
        &[
            "category",
            "url",
            "source",
            "state",
            "id",
            "public-name",
            "public-photo-url",
            "display-name",
            "public-profile-url",
            "precision",
            "label",
        ],
    );
    for key in ["latitude", "longitude"] {
        if let Some(raw) = parsed.flags.get(key) {
            let value = raw.parse::<f64>();
            args[key] = json!(value.map_err(|_| format!("invalid --{key} value: {raw}"))?);
        }
    }
    for (flag, key) in [("location-json", "location"), ("activity-json", "activity")] {
        if let Some(raw) = parsed.flags.get(flag) {
            args[key] =
                serde_json::from_str(raw).map_err(|error| format!("invalid --{flag}: {error}"))?;
        }
    }
    run_action("add", args, |result| {
        emit(parsed, result, render_profile_change)
    })
}

pub(super) fn profile_state_action(parsed: &Parsed, action: &'static str) -> Answer {
    let id = positional_target(parsed, "id", "profile id")?;
    run_action(action, json!({"id": id}), |result| {
        emit(parsed, result, render_profile_change)
    })
}

pub(super) fn timeline(parsed: &Parsed) -> Answer {
    let mut args = json!({});
    insert_strings(&mut args, parsed, &["type"]);
    run_action("timeline", args, |result| {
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

pub(super) fn score(parsed: &Parsed) -> Answer {
    let mut args = json!({});
    insert_bools(&mut args, parsed, &["summary"]);
    run_action("score", args, |result| {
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

pub(super) fn plan(parsed: &Parsed) -> Answer {
    run_action(
        "plan",
        json!({"create_tasks": bool_flag(parsed, "create-tasks")}),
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

pub(super) fn report(parsed: &Parsed) -> Answer {
    let mut args = json!({"redact": bool_flag(parsed, "redact")});
    insert_bools(&mut args, parsed, &["summary"]);
    let format = if bool_flag(parsed, "json") {
        Ok("json")
    } else {
        persistent_format(parsed)
    };
    let file = parsed.local_output.clone().unwrap_or_default();
    run_action("report", args, |result| {
        let html = result["report_html"].as_str().unwrap_or_default();
        if !file.is_empty() {
            write_private_report(Path::new(&file), html.as_bytes())
                .map_err(|error| format!("cannot write report {file}: {error}"))?;
        }
        emit_as(format?, result, |_| {
            if file.is_empty() {
                html.strip_suffix('\n').unwrap_or(html).to_owned()
            } else {
                format!("wrote report to {file}")
            }
        })
    })
}

fn write_private_report(path: &Path, content: &[u8]) -> io::Result<()> {
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "report path has no file name")
    })?;
    let mut name = OsString::from(".");
    name.push(file_name);
    name.push(format!(".{:016x}.tmp", rand::random::<u64>()));
    let temp = path.with_file_name(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = file
        .write_all(content)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(super) fn scan(parsed: &Parsed) -> Answer {
    let usernames = string_flag(parsed, "usernames");
    match (
        usernames.trim().is_empty(),
        bool_flag(parsed, "registrations"),
    ) {
        (false, true) => {
            return Err(
                "--usernames and --registrations are separate checks; use one per run".into(),
            );
        }
        (true, true) => return scan_registrations(parsed),
        (false, false) => {}
        (true, false) => return Err("--usernames or --registrations is required".into()),
    }
    let mut clean = Vec::new();
    for username in usernames.split(',') {
        clean.push(footprint::validate_username(username.trim())?);
    }
    let sites = footprint::site_names()?;
    if bool_flag(parsed, "dry-run") {
        let payload = json!({
            "dry_run": true,
            "usernames": clean,
            "sites": sites,
            "requests": 0,
        });
        return emit(parsed, &payload, |_| {
            format!(
                "dry run: {} username(s), {} site(s), no network requests and no writes",
                clean.len(),
                sites.len()
            )
        });
    }
    if !bool_flag(parsed, "confirm") {
        return Err("explicit confirmation required for live public HTTPS lookups".into());
    }
    let outcome = footprint::scan_with_transport(&clean, &footprint::LiveScanTransport)?;
    with_store(|store| {
        let profiles = footprint::record_hits(store, &outcome.hits, now_utc().unix_timestamp())?;
        let mut payload = serde_json::to_value(&outcome)?;
        payload["recorded"] = json!(profiles.len());
        payload["profiles"] = summaries(&profiles);
        emit(parsed, &payload, render_scan)
    })
}

fn summaries(profiles: &[footprint::Profile]) -> Value {
    profiles
        .iter()
        .map(footprint::Profile::summary_value)
        .collect()
}

/// Checks the enabled monitored email addresses at the curated services.
fn scan_registrations(parsed: &Parsed) -> Answer {
    let services = footprint::registrations::services()?;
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
        return Err(format!(
            "Privacy notice: this check sends every enabled monitored email address in full to {}.\nexplicit confirmation required: re-run with --confirm to contact these services",
            names.join(", ")
        )
        .into());
    }
    super::monitor::with_monitor(|store, monitor, _| {
        let assets = monitor.assets()?;
        let addresses: Vec<String> = assets["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|asset| asset["kind"] == "email" && asset["enabled"] == true)
            .filter_map(|asset| asset["value"].as_str().map(str::to_owned))
            .collect();
        if addresses.is_empty() {
            return Err(
                "no enabled monitored email address; enable one with `symeraseme monitor assets enable`".into(),
            );
        }
        let results = footprint::registrations::check_with_transport(
            &addresses,
            &footprint::LiveRegistrationTransport,
        )?;
        let profiles =
            footprint::record_registrations(store, &results, now_utc().unix_timestamp())?;
        let payload = json!({
            "services": names,
            "results": results,
            "recorded": profiles.len(),
            "profiles": summaries(&profiles),
        });
        emit(parsed, &payload, render_registrations)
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

pub(super) fn import_google_takeout(parsed: &Parsed) -> Answer {
    let path = positional_target(parsed, "path", "Google Takeout path")?;
    run_action("import_google_takeout", json!({"path": path}), |result| {
        emit(parsed, result, |value| {
            format!(
                "imported {} profile(s), skipped {} item(s)",
                value["imported"].as_i64().unwrap_or(0),
                value["skipped"].as_i64().unwrap_or(0)
            )
        })
    })
}
