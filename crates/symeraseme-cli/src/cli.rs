//! Clap-compatible command surface, Cobra-compatible help, and handlers.

mod footprint;
mod monitor;

use crate::command_surface::{self, CommandSpec, FlagSpec};
use crate::mcp::handler::{ContractHandler, ToolHandler};
use crate::text_render;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::io::{BufRead, IsTerminal};
use std::path::Path;

use symeraseme_core::campaign;
use symeraseme_core::config::{Config, ConfigContext, skipped_project_file};
use symeraseme_core::deadlines::{self, RunOpts, TickAction, TickOutcome};
use symeraseme_core::identity::{
    ConsentOptions, ConsentStore, MasterKeyResolver, Profile, ProfileError, ProfilePaths,
    init_profile, load_profile, profile_exists,
};
use symeraseme_core::jsonorder::go_map_order;
use symeraseme_core::llm::{self, AgentClient, CreateOptions};
use symeraseme_core::registry::{
    Broker, BrokerFilter, filter_brokers, load_embedded, load_from_dir,
};
use symeraseme_core::reporting;
use symeraseme_core::storage::Store;
use symeraseme_core::templating::{RenderContext, list_template_names, render};
use symeraseme_core::triage_service::{self, ClassifyRequest, LlmResponse, RebuttalRequest};
use symeraseme_core::version;
use symeraseme_engine::scheduler::install::{self, InstallOptions};
use symeraseme_engine::scheduler::{Config as SchedulerConfig, Platform};
use time::OffsetDateTime;

const ROOT_NAME: &str = "symeraseme";

/// A parser/handler result suitable for the process boundary.
#[derive(Debug)]
pub enum Outcome {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    /// Bytes for stdout followed by a Go `RunE` error on stderr: the process
    /// prints the action result first, then the error, and exits 1 — Go's
    /// `writeJSON` / `writeWebActionText` followed by `webActionError`.
    StdoutStderr(Vec<u8>, Vec<u8>),
    /// Run the stdio MCP server: optional stderr notice first, then the
    /// JSON-RPC loop over stdin/stdout until EOF.
    ServeStdio(Option<Vec<u8>>),
    /// Run the token-authenticated MCP HTTP server.
    ServeHttp {
        host: String,
        port: i64,
        allow_remote: bool,
        notice: Option<Vec<u8>>,
    },
}

/// What a command returns. `?` ends it with the error on stderr.
pub(crate) type Answer = Result<Outcome, Outcome>;

impl<E: std::fmt::Display> From<E> for Outcome {
    fn from(error: E) -> Self {
        Self::Stderr(format!("{error}\n").into_bytes())
    }
}

/// Build the complete native Clap surface for debug assertions and tooling.
/// Runtime compatibility rendering is intentionally kept separate because Clap
/// and Cobra format help and parse errors differently.
pub fn clap_surface() -> clap::Command {
    let specs = command_surface::all();
    debug_assert_eq!(crate::commands::all_groups().len(), 33);
    build_command(&specs, &[])
}

fn build_command(specs: &[CommandSpec], path: &[&str]) -> clap::Command {
    let spec = command_surface::find(specs, path).expect("command surface path");
    let name = if path.is_empty() {
        ROOT_NAME
    } else {
        spec.path
            .rsplit(' ')
            .next()
            .expect("non-empty command path")
    };
    let mut command = clap::Command::new(name)
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .disable_version_flag(true)
        .subcommand_precedence_over_arg(true)
        .hide(spec.hidden);
    if !spec.short.is_empty() {
        command = command.about(spec.short);
    }
    for flag in spec.flags {
        if flag.name == "output" {
            continue;
        }
        command = command.arg(clap_arg(flag, spec.path, None));
    }
    if path.is_empty() {
        command = command.arg(
            clap::Arg::new("output")
                .long("output")
                .global(true)
                .value_name("string")
                .allow_hyphen_values(true)
                .default_value("text")
                .help("output format: text or json"),
        );
    }
    command = command.arg(
        clap::Arg::new("help")
            .short('h')
            .long("help")
            .action(clap::ArgAction::SetTrue)
            .help(format!("help for {name}")),
    );
    for (index, positional) in spec.positionals.iter().enumerate() {
        command = command.arg(
            clap::Arg::new(["arg0", "arg1"][index])
                .index(index + 1)
                .value_name(*positional)
                .required(false),
        );
    }
    if spec.path == "brokers list" {
        command = command.arg(
            clap::Arg::new("trailing")
                .index(1)
                .num_args(0..)
                .value_name("ARG")
                .hide(true)
                .trailing_var_arg(true),
        );
    }
    // Cobra migration flags use the last supplied value.
    if spec.path == "migrate" {
        command = command.args_override_self(true);
    }
    for child in command_surface::children(specs, path) {
        let child_path = child.path.split_whitespace().collect::<Vec<_>>();
        command = command.subcommand(build_command(specs, &child_path));
    }
    command
}

fn clap_arg(flag: &FlagSpec, path: &str, _shorthand: Option<char>) -> clap::Arg {
    let mut arg = clap::Arg::new(flag.name)
        .long(flag.name)
        .help(flag.usage)
        // #1392: a repeatable flag keeps every occurrence; clap would
        // otherwise reject the second one.
        .action(if command_surface::is_repeatable_flag(path, flag.name) {
            clap::ArgAction::Append
        } else {
            clap::ArgAction::Set
        });
    if flag.kind == "bool" {
        arg = arg
            .value_parser(clap::value_parser!(bool))
            .default_value("false")
            .default_missing_value("true")
            .num_args(0..=1)
            .require_equals(true);
    } else if flag.kind == "true|false" {
        arg = arg.value_parser(["true", "false"]);
    } else {
        arg = arg.allow_hyphen_values(true);
    }
    if flag.name == "version" {
        arg = arg.short('v');
    }
    if flag.kind != "bool" {
        arg = arg.value_name(flag.kind);
    }
    arg
}

/// Parse, render, and dispatch one argv vector without global mutable state.
pub fn execute(args: &[String]) -> Outcome {
    let specs = command_surface::all();
    if matches!(args.first().map(String::as_str), Some("--version" | "-v")) {
        return Outcome::Stdout(
            format!("{ROOT_NAME} version {}\n", version::BUILD_VERSION).into_bytes(),
        );
    }
    let argv = std::iter::once(ROOT_NAME.to_owned()).chain(args.iter().cloned());
    let matches = match clap_surface().try_get_matches_from(argv) {
        Ok(matches) => matches,
        Err(error) => {
            if let Err(message) = parse(&specs, args) {
                return Outcome::Stderr(message.into_bytes());
            }
            return parse_error(error, args);
        }
    };
    if matches.get_one::<bool>("version").copied().unwrap_or(false) {
        return Outcome::Stdout(
            format!("{ROOT_NAME} version {}\n", version::BUILD_VERSION).into_bytes(),
        );
    }
    match parse(&specs, args) {
        Ok(parsed) if parsed.help => {
            Outcome::Stdout(render_help(&specs, &parsed.help_path).into_bytes())
        }
        Ok(parsed) => dispatch(&parsed).unwrap_or_else(|error| error),
        Err(message) => Outcome::Stderr(message.into_bytes()),
    }
}

fn parse_error(error: clap::Error, args: &[String]) -> Outcome {
    use clap::error::ErrorKind;
    match error.kind() {
        ErrorKind::UnknownArgument => {
            if args.first().is_some_and(|arg| arg == "-V") {
                return Outcome::Stderr(b"unknown shorthand flag: 'V' in -V\n".to_vec());
            }
            let flag = args
                .iter()
                .find(|arg| arg.starts_with("--"))
                .map(String::as_str)
                .unwrap_or("--unknown");
            let flag = flag.split('=').next().unwrap_or(flag);
            Outcome::Stderr(format!("unknown flag: {flag}\n").into_bytes())
        }
        ErrorKind::InvalidSubcommand => {
            let command = args
                .iter()
                .find(|arg| !arg.starts_with('-'))
                .map(String::as_str)
                .unwrap_or("");
            Outcome::Stderr(
                format!("unknown command \"{command}\" for \"{ROOT_NAME}\"\n").into_bytes(),
            )
        }
        _ => Outcome::Stderr(error.to_string().into_bytes()),
    }
}

struct Parsed {
    path: Vec<String>,
    positional: Vec<String>,
    flags: BTreeMap<String, String>,
    /// #1392: every value of the repeatable flags
    /// ([`command_surface::is_repeatable_flag`]), in the order given. `flags`
    /// still carries the last value, so a repeatable flag read as a single
    /// value behaves like the other string flags.
    repeated: BTreeMap<String, Vec<String>>,
    help: bool,
    help_path: Vec<String>,
    /// `--output` seen before any subcommand: Go binds it to the root
    /// persistent flag (the display format). `--output` after a subcommand
    /// belongs to a shadowing local file flag and never reaches the format.
    root_output: Option<String>,
    /// `--output` seen after a subcommand: the local file flag of
    /// `generate-dashboard` / `generate-report`.
    local_output: Option<String>,
}

fn parse(specs: &[CommandSpec], args: &[String]) -> Result<Parsed, String> {
    let mut path: Vec<String> = Vec::new();
    let mut positional = Vec::new();
    let mut flags = BTreeMap::new();
    let mut repeated: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut help = false;
    let mut help_path = Vec::new();
    let mut root_output: Option<String> = None;
    let mut local_output: Option<String> = None;
    let mut index = 0;

    while index < args.len() {
        let raw = &args[index];
        if raw == "--help" || raw == "-h" {
            help = true;
            help_path = path.clone();
            index += 1;
            continue;
        }
        if raw == "--version" || raw == "-v" {
            if path.is_empty() {
                return Ok(Parsed {
                    path,
                    positional,
                    flags,
                    repeated,
                    help: false,
                    help_path,
                    root_output: None,
                    local_output: None,
                });
            }
            return Err("unknown flag: --version\n".to_owned());
        }
        if raw.starts_with('-') && !raw.starts_with("--") {
            let shorthand = raw.trim_start_matches('-').chars().next().unwrap_or('?');
            return Err(format!("unknown shorthand flag: '{shorthand}' in {raw}\n"));
        }
        if raw.starts_with('-') {
            let (name, inline_value) = split_flag(raw);
            let known = known_flag(specs, &path, name);
            let Some(flag) = known else {
                return Err(format!("unknown flag: --{name}\n"));
            };
            if flag.kind == "bool" {
                let value = inline_value.unwrap_or_else(|| "true".to_owned());
                if value != "true" && value != "false" {
                    return Err(format!("invalid argument '{value}' for '--{name}'\n"));
                }
                flags.insert(name.to_owned(), value);
            } else {
                let value = if let Some(value) = inline_value {
                    value
                } else {
                    index += 1;
                    args.get(index)
                        .cloned()
                        .ok_or_else(|| format!("flag needs an argument: --{name}\n"))?
                };
                if flag.kind == "true|false" && value != "true" && value != "false" {
                    return Err(format!("invalid argument '{value}' for '--{name}'\n"));
                }
                if path == ["poll-inbox"]
                    && matches!(name, "port" | "since" | "since-days")
                    && let Err(error) = value.parse::<i64>()
                {
                    let detail = if matches!(
                        error.kind(),
                        std::num::IntErrorKind::PosOverflow | std::num::IntErrorKind::NegOverflow
                    ) {
                        "value out of range"
                    } else {
                        "invalid syntax"
                    };
                    return Err(format!(
                        "invalid argument {value:?} for \"--{name}\" flag: strconv.ParseInt: parsing {value:?}: {detail}\n"
                    ));
                }
                if matches!(path.as_slice(), [command] if command == "classify-reply" || command == "generate-rebuttal")
                    && name == "request-id"
                    && let Err(kind) = parse_go_int_flag(&value)
                {
                    let detail = if matches!(
                        kind,
                        std::num::IntErrorKind::PosOverflow | std::num::IntErrorKind::NegOverflow
                    ) {
                        "value out of range"
                    } else {
                        "invalid syntax"
                    };
                    return Err(format!(
                        "invalid argument {value:?} for \"--{name}\" flag: strconv.ParseInt: parsing {value:?}: {detail}\n"
                    ));
                }
                if name == "output" {
                    if path.is_empty() {
                        root_output = Some(value.clone());
                    } else {
                        local_output = Some(value.clone());
                    }
                }
                let current_path = path.join(" ");
                if command_surface::is_repeatable_flag(&current_path, name) {
                    repeated
                        .entry(name.to_owned())
                        .or_default()
                        .push(value.clone());
                }
                if path == ["poll-inbox"] && matches!(name, "since" | "since-days") {
                    flags.insert("since".to_owned(), value.clone());
                    flags.insert("since-days".to_owned(), value);
                } else {
                    flags.insert(name.to_owned(), value);
                }
            }
            index += 1;
            continue;
        }

        let parts = path.iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(child) = command_surface::children(specs, &parts)
            .into_iter()
            .find(|child| child.path.split_whitespace().last() == Some(raw.as_str()))
        {
            path = child.path.split_whitespace().map(str::to_owned).collect();
        } else {
            let current = command_surface::find(specs, &parts)
                .ok_or_else(|| format!("unknown command \"{raw}\" for \"{ROOT_NAME}\"\n"))?;
            if current.path == "brokers list" || current.positionals.len() > positional.len() {
                positional.push(raw.clone());
            } else if current.path == "brokers show" {
                return Err(format!(
                    "accepts 1 arg(s), received {}\n",
                    positional.len() + 1
                ));
            } else {
                let parent = if path.is_empty() {
                    ROOT_NAME.to_owned()
                } else {
                    format!("{ROOT_NAME} {}", path.join(" "))
                };
                return Err(format!("unknown command \"{raw}\" for \"{parent}\"\n"));
            }
        }
        index += 1;
    }

    if path == ["help"] && !help {
        path = positional.clone();
        positional.clear();
        help_path = path.clone();
        help = true;
    }
    let parts = path.iter().map(String::as_str).collect::<Vec<_>>();
    let current = command_surface::find(specs, &parts).ok_or_else(|| {
        format!(
            "unknown command \"{}\" for \"{ROOT_NAME}\"\n",
            path.last().unwrap_or(&String::new())
        )
    })?;
    let required = if current.args_required {
        current.positionals.len()
    } else {
        0
    };
    if !help && positional.len() < required {
        return Err(format!(
            "accepts {required} arg(s), received {}\n",
            positional.len()
        ));
    }
    if help_path.is_empty() && help {
        help_path = path.clone();
    }
    Ok(Parsed {
        path,
        positional,
        flags,
        repeated,
        help,
        help_path,
        root_output,
        local_output,
    })
}

fn split_flag(raw: &str) -> (&str, Option<String>) {
    let raw = raw.strip_prefix("--").unwrap_or(raw);
    if let Some((name, value)) = raw.split_once('=') {
        (name, Some(value.to_owned()))
    } else {
        (raw, None)
    }
}

/// Parse Go's base-zero integer syntax used by `pflag.IntVar` for the reply
/// triage `--request-id` flags. Positional IDs continue to use decimal Atoi.
fn parse_go_int_flag(value: &str) -> Result<i64, std::num::IntErrorKind> {
    let (negative, unsigned) = if let Some(rest) = value.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = value.strip_prefix('+') {
        (false, rest)
    } else {
        (false, value)
    };
    let (digits, base) = if let Some(rest) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        (rest, 16)
    } else if let Some(rest) = unsigned
        .strip_prefix("0b")
        .or_else(|| unsigned.strip_prefix("0B"))
    {
        (rest, 2)
    } else if let Some(rest) = unsigned
        .strip_prefix("0o")
        .or_else(|| unsigned.strip_prefix("0O"))
    {
        (rest, 8)
    } else if unsigned.len() > 1 && unsigned.starts_with('0') {
        (unsigned, 8)
    } else {
        (unsigned, 10)
    };
    let prefixed = unsigned.starts_with("0x")
        || unsigned.starts_with("0X")
        || unsigned.starts_with("0b")
        || unsigned.starts_with("0B")
        || unsigned.starts_with("0o")
        || unsigned.starts_with("0O");
    let bytes = digits.as_bytes();
    if digits.is_empty()
        || bytes.iter().enumerate().any(|(index, byte)| {
            *byte == b'_'
                && (index + 1 == bytes.len()
                    || (index == 0 && !prefixed)
                    || (index > 0 && bytes[index - 1] == b'_')
                    || bytes[index + 1] == b'_')
        })
    {
        return Err(std::num::IntErrorKind::InvalidDigit);
    }
    let magnitude =
        u64::from_str_radix(&digits.replace('_', ""), base).map_err(|error| *error.kind())?;
    let limit = i64::MAX as u64 + u64::from(negative);
    if magnitude > limit {
        return Err(if negative {
            std::num::IntErrorKind::NegOverflow
        } else {
            std::num::IntErrorKind::PosOverflow
        });
    }
    if negative {
        Ok((-(magnitude as i128)) as i64)
    } else {
        Ok(magnitude as i64)
    }
}

fn known_flag<'a>(specs: &'a [CommandSpec], path: &[String], name: &str) -> Option<&'a FlagSpec> {
    let name = name.strip_prefix("--").unwrap_or(name);
    if name == "output" {
        let parts = path.iter().map(String::as_str).collect::<Vec<_>>();
        let current = command_surface::find(specs, &parts)?;
        if current.flags.iter().any(|flag| flag.name == "output") {
            return current.flags.iter().find(|flag| flag.name == "output");
        }
        return Some(&GLOBAL_OUTPUT);
    }
    let parts = path.iter().map(String::as_str).collect::<Vec<_>>();
    let current = command_surface::find(specs, &parts)?;
    if name == "h" {
        return Some(&HELP_FLAG);
    }
    current.flags.iter().find(|flag| flag.name == name)
}

static HELP_FLAG: FlagSpec = FlagSpec {
    name: "help",
    kind: "bool",
    default: "false",
    usage: "",
};
static GLOBAL_OUTPUT: FlagSpec = FlagSpec {
    name: "output",
    kind: "string",
    default: "text",
    usage: "output format: text or json",
};

fn dispatch(parsed: &Parsed) -> Answer {
    let path = parsed.path.join(" ");
    match path.as_str() {
        "version" if bool_flag(parsed, "json") => {
            Ok(Outcome::Stdout(version::json_line(&version::current())?))
        }
        "version" => Ok(Outcome::Stdout(
            format!("{}\n", version::text(&version::current())).into_bytes(),
        )),
        "config show" => config_show(parsed),
        "brokers list" => brokers_list(parsed),
        "brokers show" => brokers_show(parsed),
        "registry list" => registry_list(parsed),
        "registry validate" => registry_validate(parsed),
        "completion" => completion(parsed.positional.first().map(String::as_str).unwrap_or("")),
        "render-template" => render_template(parsed),
        "init-profile" => init_profile_command(parsed),
        "show-profile" => show_profile_command(parsed),
        "serve" | "mcp" => {
            // Go prints the banner of the deprecated name and then serves.
            let notice = (path == "serve").then(|| {
                b"symeraseme serve is deprecated and will be removed. Please use symeraseme mcp instead.\n"
                    .to_vec()
            });
            Ok(if bool_flag(parsed, "stdio") {
                Outcome::ServeStdio(notice)
            } else {
                Outcome::ServeHttp {
                    host: string_flag_or(parsed, "host", "127.0.0.1"),
                    port: int_flag(parsed, "port", 8000),
                    allow_remote: bool_flag(parsed, "allow-remote"),
                    notice,
                }
            })
        }
        "status" => campaign_status(parsed, &string_flag(parsed, "campaign")),
        "plan create" => plan_create(parsed),
        "plan delete" => plan_delete(parsed),
        "plan show" => plan_show(parsed),
        // #1392: record a request the person sent outside EraseMe.
        "requests record-sent" => record_sent_command(parsed),
        "plan execute" => plan_execute(parsed),
        // `plan status` declares no `--campaign` flag at all, so it always
        // reports every campaign.
        "plan status" => campaign_status(parsed, ""),
        // Go's bare `tick` and `plan tick` are `tickCommandWith` with the same
        // `--dry-run` pointer; the recorded oracle bytes for `operate-tick` and
        // `operate-plan-tick` are identical, so they share one implementation.
        "tick" | "plan tick" => plan_tick(parsed),
        "dashboard" => contract_command_text(
            "get_dashboard_data",
            json!({}),
            parsed,
            text_render::dashboard,
        ),
        "calendar" => contract_command_text(
            "get_calendar",
            calendar_arguments(parsed),
            parsed,
            text_render::calendar,
        ),
        // Go's `PreRunE`: every flag is always sent, defaults included.
        "requests list" => contract_command_text(
            "list_requests",
            json!({
                "campaign_id": string_flag(parsed, "campaign-id"),
                "status": string_flag(parsed, "status"),
                "broker_id": string_flag(parsed, "broker-id"),
                "page": int_flag(parsed, "page", 1),
                "page_size": int_flag(parsed, "page-size", 100),
            }),
            parsed,
            text_render::requests_list,
        ),
        "manual-tasks list" => contract_command_text(
            "manual_tasks_list",
            json!({
                "status": string_flag(parsed, "status"),
                "request_id": int_flag(parsed, "request-id", 0),
            }),
            parsed,
            text_render::message,
        ),
        "manual-tasks show" => contract_command_text(
            "manual_tasks_show",
            json!({"task_id": int_argument(parsed, "task-id", "task ID")?}),
            parsed,
            text_render::message,
        ),
        "manual-tasks complete" => contract_command(
            "manual_tasks_complete",
            json!({
                "task_id": int_argument(parsed, "task-id", "task ID")?,
                "notes": string_flag(parsed, "notes"),
            }),
            parsed,
        ),
        "manual-tasks send" => contract_command_text(
            "manual_tasks_send",
            json!({
                "task_id": int_argument(parsed, "task-id", "task ID")?,
                "dry_run": bool_flag(parsed, "dry-run"),
                "consent_token": string_flag(parsed, "consent"),
                "consent_file": string_flag(parsed, "consent-file"),
            }),
            parsed,
            text_render::reminder,
        ),
        "manual-tasks cleanup" => contract_command(
            "manual_tasks_cleanup",
            json!({"dry_run": bool_flag(parsed, "dry-run")}),
            parsed,
        ),
        // Go's `PreRunE`: the positional overrides `--request-id`.
        "events show" => contract_command_text(
            "get_events",
            json!({
                "request_id": int_argument(parsed, "request-id", "request ID")?,
                "after_event_id": int_flag(parsed, "after-event-id", 0),
            }),
            parsed,
            text_render::events,
        ),
        "grant" => {
            contract_command_text("grant", grant_arguments(parsed), parsed, text_render::grant)
        }
        "poll-inbox" => poll_inbox_command(parsed),
        "classify-reply" => classify_reply_command(parsed),
        "generate-rebuttal" => generate_rebuttal_command(parsed),
        "generate-dashboard" => generate_dashboard_command(parsed),
        "generate-report" => generate_report_command(parsed),
        "generate-scheduler" => generate_scheduler_command(parsed),
        "schedule install" => schedule_install(parsed),
        "schedule uninstall" => schedule_uninstall(parsed),
        "schedule status" => schedule_status(parsed),
        "review" => review_command(parsed),
        "run-web-form" => run_web_form_command(parsed),
        "auto-confirm" => auto_confirm_command(parsed),
        "migrate" => migrate_command(parsed),
        "footprint overview" => footprint::overview(parsed),
        "footprint profiles list" => footprint::profiles_list(parsed),
        "footprint profiles add" => footprint::profiles_add(parsed),
        "footprint profiles confirm" => footprint::profile_state_action(parsed, "confirm"),
        "footprint profiles dismiss" => footprint::profile_state_action(parsed, "dismiss"),
        "footprint timeline" => footprint::timeline(parsed),
        "footprint score" => footprint::score(parsed),
        "footprint plan" => footprint::plan(parsed),
        "footprint report" => footprint::report(parsed),
        "footprint scan" => footprint::scan(parsed),
        "footprint import google-takeout" => footprint::import_google_takeout(parsed),
        "monitor assets list" => monitor::assets_list(parsed),
        "monitor assets add" => monitor::assets_add(parsed),
        "monitor assets remove" => monitor::asset_id_action(parsed, "remove"),
        "monitor assets enable" => monitor::asset_id_action(parsed, "enable"),
        "monitor assets disable" => monitor::asset_id_action(parsed, "disable"),
        "monitor assets set-primary" => monitor::asset_id_action(parsed, "set-primary"),
        "monitor settings" => monitor::settings(parsed),
        "monitor check" => monitor::check(parsed),
        "monitor alerts list" => monitor::alerts_list(parsed),
        "monitor alerts show" => monitor::alerts_show(parsed),
        "monitor alerts resolve" => monitor::alert_state_action(parsed, "resolve"),
        "monitor alerts reopen" => monitor::alert_state_action(parsed, "reopen"),
        "monitor alerts fix" => monitor::alerts_fix(parsed),
        _ => group_help(&parsed.path),
    }
}

/// A command that only groups others lists them, like Go's cobra did (#1485).
fn group_help(path: &[String]) -> Answer {
    let specs = command_surface::all();
    let names = path.iter().map(String::as_str).collect::<Vec<_>>();
    if command_surface::children(&specs, &names).is_empty() {
        let path = path.join(" ");
        return Err(format!("deferred command: {path} is not implemented in Rust").into());
    }
    Ok(Outcome::Stdout(render_help(&specs, path).into_bytes()))
}

/// Prints `value` as one JSON line or the text `render` makes of it.
fn emit<T: Serialize>(parsed: &Parsed, value: &T, render: impl FnOnce(&T) -> String) -> Answer {
    emit_as(output_format(parsed)?, value, render)
}

fn emit_as<T: Serialize>(format: &str, value: &T, render: impl FnOnce(&T) -> String) -> Answer {
    Ok(Outcome::Stdout(if format == "json" {
        json_line(value)?
    } else {
        format!("{}\n", render(value)).into_bytes()
    }))
}

/// The text of a command that has nothing else to say.
fn success<T>(_: &T) -> String {
    "success".to_owned()
}

#[derive(Serialize)]
struct BrokersListFilters {
    include_disabled: bool,
    status: String,
}

#[derive(Serialize)]
struct BrokersListEnvelope<'a> {
    brokers: Vec<&'a Broker>,
    count: usize,
    filters: BrokersListFilters,
    schema_version: u8,
}

#[derive(Serialize)]
struct BrokerShowEnvelope<'a> {
    broker: &'a Broker,
    schema_version: u8,
}

/// Go builds this envelope from a `map[string]any`, whose keys `encoding/json`
/// emits in sorted order: `brokers`, `count`, `schema_version`.
#[derive(Serialize)]
struct RegistryListEnvelope<'a> {
    brokers: Vec<&'a Broker>,
    count: usize,
    schema_version: u8,
}

#[derive(Serialize)]
struct RegistryValidateTotals {
    duplicate_ids: u64,
    failed: u64,
    valid: usize,
}

/// Sorted-key order again: `ok`, `schema_version`, `totals`, and inside `totals`
/// `duplicate_ids`, `failed`, `valid`.
#[derive(Serialize)]
struct RegistryValidateEnvelope {
    ok: bool,
    schema_version: u8,
    totals: RegistryValidateTotals,
}

/// Builds the scheduler options the way Go's `schedule_*` CLI commands do.
///
/// Go passes only `platform` (plus the tick time for `install`) and lets the
/// engine fill the rest from its defaults, so `output_dir` stays empty here and
/// the engine substitutes `./schedules`.
fn schedule_options(parsed: &Parsed) -> InstallOptions<'static> {
    let platform_name = parsed.flags.get("platform").cloned().unwrap_or_default();
    let mut config = SchedulerConfig::default();
    if parsed.path.join(" ") == "schedule install" {
        config.tick_hour = int_flag(parsed, "tick-hour", 10) as i32;
        config.tick_minute = int_flag(parsed, "tick-minute", 0) as i32;
    }
    let mut options = InstallOptions::new(config);
    options.platform_name = Some(platform_name);
    // Go threads `replace_legacy` straight into InstallOptions; it is what
    // grants consent to replace a detected legacy or foreign unit.
    options.replace_legacy = bool_flag(parsed, "replace-legacy");
    options
}

/// Go's `schedule install`: the dry run renders the files, a real install also
/// writes the wrappers and loads the native units.
fn schedule_install(parsed: &Parsed) -> Answer {
    let mut options = schedule_options(parsed);
    if bool_flag(parsed, "dry-run") {
        // Go's dry run goes through `Generate` on a config whose platform is
        // still the raw string, so the rejection message carries Generate's
        // longer hint. `Config::platform` is empty here, which auto-detects
        // exactly like Go's empty string does.
        let mut config = options.config.clone();
        config.platform = Some(match &options.platform_name {
            Some(name) if !name.is_empty() => Platform::parse(name).ok_or_else(|| {
                format!(
                    "unsupported platform: {} (choose cron, launchd, or systemd)",
                    name.to_ascii_lowercase()
                )
            })?,
            _ => symeraseme_engine::scheduler::detect_platform(),
        });
        let files = symeraseme_engine::scheduler::generate(&config)?;
        // Go writes a `map[string]any`, so the keys come out sorted.
        let payload = go_map_order(json!({
            "success": true,
            "files": files,
            "dry_run": true,
        }));
        return emit(parsed, &payload, success);
    }
    crate::store::prepare_installed_schedule(&mut options, &process_context())?;
    install::install(&options)?;
    emit(parsed, &json!({"success": true}), success)
}

/// Go's `schedule uninstall`.
fn schedule_uninstall(parsed: &Parsed) -> Answer {
    install::uninstall(&schedule_options(parsed))?;
    emit(parsed, &json!({"success": true}), success)
}

/// Go's `schedule status`. JSON is Go's payload; text mode lists one line per
/// scheduler unit instead of Go's bare `success` (#1302).
fn schedule_status(parsed: &Parsed) -> Answer {
    let result = serde_json::to_value(install::status(&schedule_options(parsed))?)?;
    emit(parsed, &result, text_render::schedule_status)
}

/// The wall clock, as Go's `time.Now().UTC()`. The `time` crate is built
/// without its `local-offset` feature here, so the instant comes from `std`.
fn now_utc() -> OffsetDateTime {
    OffsetDateTime::from(std::time::SystemTime::now())
}

/// The process environment as a [`ConfigContext`], as every command sees it.
/// Names a skipped project file on stderr, once per process.
fn process_context() -> ConfigContext {
    static NOTE: std::sync::Once = std::sync::Once::new();

    let home = env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cwd = env::current_dir().unwrap_or_default();
    let environment = env::vars().collect::<BTreeMap<_, _>>();
    let context = ConfigContext::new(home, cwd, environment);
    NOTE.call_once(|| {
        use std::io::Write as _;

        if let Some(note) = skipped_project_file(&context) {
            let _ = writeln!(std::io::stderr(), "{note}");
        }
    });
    context
}

/// Go's `dataStore()`: resolve the storage location, create the database
/// directory with mode `0700`, then open the event store.
fn open_store() -> Result<Store, String> {
    crate::store::open(&process_context())
}

/// Runs `operation` on the open event store; a failed close is reported even
/// after a successful command.
fn with_store(operation: impl FnOnce(&Store) -> Answer) -> Answer {
    let (answer, close) = crate::store::with_store(open_store()?, operation);
    let Err(close) = close else {
        return answer;
    };
    let close = format!("eventstore: close: {close}\n").into_bytes();
    Err(match answer.unwrap_or_else(|error| error) {
        Outcome::Stdout(stdout) => Outcome::StdoutStderr(stdout, close),
        Outcome::StdoutStderr(stdout, mut stderr) => {
            stderr.extend_from_slice(&close);
            Outcome::StdoutStderr(stdout, stderr)
        }
        Outcome::Stderr(mut stderr) => {
            stderr.extend_from_slice(&close);
            Outcome::Stderr(stderr)
        }
        _ => Outcome::Stderr(close),
    })
}

/// Go's `%v` rendering of a string-keyed map: sorted keys, plain values.
fn go_value(value: &Value) -> String {
    let Some(object) = value.as_object() else {
        return value.to_string();
    };
    let entries = object
        .iter()
        .map(|(key, value)| format!("{key}:{value}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("map[{entries}]")
}

/// Go's `identityHashForPlanning`: the default profile's hash, an empty hash
/// when no profile exists, and the load failure otherwise.
///
/// `--profile` selects the file; `ProfilePaths::resolve` applies the platform
/// default for an empty path, as Go's `DefaultProfilePath` does.
fn planning_profile(parsed: &Parsed) -> Result<Option<Profile>, String> {
    let requested = string_flag(parsed, "profile");
    let paths = ProfilePaths::from_process();
    let mut keys = MasterKeyResolver::from_process();
    match load_profile(Path::new(&requested), &paths, &mut keys) {
        Ok(profile) => Ok(Some(profile)),
        Err(ProfileError::NotFound) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// `plan create` — Go's `realPlanCommand`'s `create`.
fn plan_create(parsed: &Parsed) -> Answer {
    let campaign_id = required_campaign(parsed)?;
    let identity_hash = planning_profile(parsed)?
        .as_ref()
        .map(symeraseme_core::identity::hash_profile)
        .unwrap_or_default();
    let brokers = load_brokers()?;
    with_store(|store| {
        let options = campaign::PlanOpts {
            campaign_id,
            jurisdiction: string_flag(parsed, "jurisdiction"),
            law: string_flag(parsed, "law"),
            priority: string_flag(parsed, "priority"),
            category: string_flag(parsed, "category"),
            status: string_flag_or(parsed, "status", "active"),
            include_inactive: bool_flag(parsed, "include-inactive"),
            include_disabled: false,
            max_brokers: int_flag(parsed, "max", 30),
            notes: string_flag(parsed, "notes"),
            // #1392: `--broker` (repeatable) plans exactly these brokers.
            broker_ids: repeated_flag(parsed, "broker"),
        };
        let result = campaign::plan_campaign(store, &brokers, &identity_hash, &options, now_utc())?;
        emit(parsed, &result, |result| {
            // #1360: name the brokers left out because the campaign already has
            // a request for them; a first plan prints exactly Go's line.
            let skipped = if result.skipped > 0 {
                format!(
                    ", skipped {} broker(s) already in the campaign",
                    result.skipped
                )
            } else {
                String::new()
            };
            format!(
                "planned {} request(s) for campaign {}{skipped}",
                result.planned, result.campaign_id
            )
        })
    })
}

fn required_campaign(parsed: &Parsed) -> Result<String, &'static str> {
    Some(string_flag(parsed, "campaign"))
        .filter(|campaign| !campaign.is_empty())
        .ok_or("--campaign is required")
}

/// `plan delete` — post-cutover addition (#1297), no Go counterpart.
///
/// Deletes a campaign whose requests are all still PLANNED and carry no
/// evidence; see [`symeraseme_core::storage::delete_never_sent_campaign`].
/// `--output` is validated before the store is touched.
fn plan_delete(parsed: &Parsed) -> Answer {
    let campaign_id = required_campaign(parsed)?;
    output_format(parsed)?;
    let dry_run = bool_flag(parsed, "dry-run");
    with_store(|store| {
        let result =
            symeraseme_core::storage::delete_never_sent_campaign(store, &campaign_id, dry_run)?;
        emit(parsed, &result, |result| {
            let counts = &result.counts;
            let rows = format!(
                "{} request(s), {} event(s), {} state row(s), {} campaign row(s)",
                counts.removal_requests,
                counts.request_events,
                counts.request_state,
                counts.campaigns
            );
            if result.dry_run {
                format!("dry run: would delete campaign {campaign_id}: {rows}")
            } else {
                format!("deleted campaign {campaign_id}: {rows}")
            }
        })
    })
}

/// `requests record-sent` — post-cutover addition (#1392), no Go counterpart.
///
/// Appends the `SENT` event of a request the person sent outside EraseMe, so
/// the request stops being `SEND_FAILED`, gets its deadline and rejoins the
/// reminder/escalation schedule. Output follows the sibling `plan delete`
/// shapes: one text line, or the same record as one JSON line.
fn record_sent_command(parsed: &Parsed) -> Answer {
    let argument = required_argument(parsed)?;
    let request_id = argument
        .parse::<i64>()
        .map_err(|_| format!("invalid request ID {argument:?}"))?;
    let to = string_flag(parsed, "to");
    if to.trim().is_empty() {
        return Err("--to is required".into());
    }
    // The format is validated before the store is touched, as `plan delete` does.
    output_format(parsed)?;
    let message_id = string_flag(parsed, "message-id");
    let message_id = Some(message_id.trim()).filter(|id| !id.is_empty());
    with_store(|store| {
        let recorded = campaign::record_sent(store, request_id, &to, message_id, now_utc())?;
        emit(parsed, &recorded, |recorded| {
            format!(
                "recorded SENT for request {} ({}): to={}, deadline_at={}",
                recorded.request_id, recorded.broker_id, recorded.to, recorded.deadline_at
            )
        })
    })
}

fn required_argument(parsed: &Parsed) -> Result<&String, &'static str> {
    parsed
        .positional
        .first()
        .ok_or("accepts 1 arg(s), received 0")
}

/// `plan show` — Go's `campaign.GetPlan` behind the `show` subcommand.
fn plan_show(parsed: &Parsed) -> Answer {
    with_store(|store| {
        let result = campaign::get_plan(
            store,
            &string_flag(parsed, "campaign"),
            &string_flag(parsed, "status"),
        )?;
        emit(parsed, &Value::Object(result), |result| {
            let label = result["campaign_id"].as_str().unwrap_or("all");
            let total = result["total"].as_u64().unwrap_or_default();
            format!("campaign {label}: {total} request(s)")
        })
    })
}

/// `plan execute` — Go's `realPlanCommand`'s `execute`.
///
/// Go gates a non-dry run behind a consent token, then builds a web-form
/// adapter with no `FormExecutor` and leaves the email sender nil. Since #1376
/// the letters are rendered from their templates and a live run sends them
/// through the SMTP sender configured with `SYMERASEME_SMTP_*`.
fn plan_execute(parsed: &Parsed) -> Answer {
    let campaign_id = required_campaign(parsed)?;
    with_store(|store| {
        let dry_run = bool_flag(parsed, "dry-run");
        if !dry_run {
            consent_gate(parsed)?;
        }
        let brokers = load_brokers()?;
        let profile = planning_profile(parsed);
        let now = now_utc();
        let renderer = campaign::letter_renderer(&brokers);
        // #1376: a live run sends through SMTP when SYMERASEME_SMTP_* is set;
        // without it every email request fails and names the settings (#1484).
        let smtp = if dry_run {
            None
        } else {
            symeraseme_core::email::config::load_smtp_config()?.map(|config| {
                let from = config.from.clone();
                (
                    symeraseme_core::email::smtp::NetSmtpTransport::new(config),
                    from,
                )
            })
        };
        let sender = smtp
            .as_ref()
            .map(|(transport, from)| campaign::smtp_sender(transport, from, now));
        let result = campaign::execute_campaign(
            store,
            &campaign_id,
            &campaign::ExecuteOpts {
                account: string_flag(parsed, "account"),
                dry_run,
                email_sender: sender
                    .as_ref()
                    .map(|sender| sender as &campaign::EmailSender<'_>),
                brokers: &brokers,
                renderer: Some(&renderer),
            },
            profile.as_ref().map(Option::as_ref).map_err(String::as_str),
            int_flag(parsed, "batch-size", 5),
            now,
        )?;
        emit(parsed, &Value::Object(result), |result| {
            text_render::plan_execute(result, dry_run)
        })
    })
}

/// Go's `identity.ConsentGate("execute", ...)` for the flags `execute` declares.
fn consent_gate(parsed: &Parsed) -> Result<(), String> {
    let store = ConsentStore::from_default_directory().map_err(|error| error.to_string())?;
    store
        .authorize(
            "execute",
            &ConsentOptions {
                consent_token: Some(string_flag(parsed, "consent")),
                consent_file: Some(string_flag(parsed, "consent-file")),
                consent_env_var: Some("SYMERASEME_CONSENT".to_owned()),
                consent_file_env_var: Some("SYMERASEME_CONSENT_FILE".to_owned()),
                ..ConsentOptions::default()
            },
        )
        .map_err(|error| error.to_string())
}

/// Go's `status` and `plan status` are the same body.
///
/// `realStatusCommand` and `planStatusCommand` both call
/// `reporting.GetCampaignStatus` and print either the marshalled result or
/// `Total: %v`; only the top-level `status` declares a `--campaign` flag. The
/// recorded oracle bytes are identical for both commands, which is what makes
/// this a shared function rather than two implementations.
///
/// The order is Go's and it is observable: the store is opened first, the status
/// is computed second, and only then is `--output` validated. A broken store
/// therefore wins over a bad `--output` value.
fn campaign_status(parsed: &Parsed, campaign_id: &str) -> Answer {
    with_store(|store| {
        let result = reporting::get_campaign_status(store, campaign_id, now_utc())?;
        emit(parsed, &result, |result| {
            // Post-cutover (#1295): was Go's `map[open:A requests:B resolved:C]`.
            let totals = &result["totals"];
            format!(
                "Total: {} requests, {} open, {} resolved",
                go_value(&totals["requests"]),
                go_value(&totals["open"]),
                go_value(&totals["resolved"]),
            )
        })
    })
}

/// The positional argument or its flag, without surrounding space.
fn positional_target(parsed: &Parsed, flag: &str, label: &str) -> Result<String, String> {
    let value = parsed.positional.first().or(parsed.flags.get(flag));
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{label} is required"))
}

/// One string flag as the command saw it; `""` when it was not given.
fn string_flag(parsed: &Parsed, name: &str) -> String {
    parsed.flags.get(name).cloned().unwrap_or_default()
}

/// Every value of a repeatable flag, in the order given (#1392).
fn repeated_flag(parsed: &Parsed, name: &str) -> Vec<String> {
    parsed.repeated.get(name).cloned().unwrap_or_default()
}

/// One boolean flag as the command saw it.
fn bool_flag(parsed: &Parsed, name: &str) -> bool {
    parsed.flags.get(name).is_some_and(|value| value == "true")
}

/// One string flag, falling back to Go's default when it was not given.
fn string_flag_or(parsed: &Parsed, name: &str, default: &str) -> String {
    match parsed.flags.get(name) {
        Some(value) => value.clone(),
        None => default.to_owned(),
    }
}

/// One integer flag as the command saw it, falling back to Go's default when it
/// was not given.
fn int_flag(parsed: &Parsed, name: &str, default: i64) -> i64 {
    parsed
        .flags
        .get(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Go's `mcp.ContractHandler()`: the process working directory, the resolved
/// configuration and the system clock, read on every call (#1312).
fn contract_handler() -> Result<ContractHandler, String> {
    let root = env::current_dir().map_err(|error| error.to_string())?;
    Ok(contract_handler_for(root, process_context()))
}

fn contract_handler_for(root: std::path::PathBuf, config: ConfigContext) -> ContractHandler {
    ContractHandler::new(root).with_store_and_system_clock(config)
}

/// The `mcp --stdio` / `serve --stdio` body: an optional banner on stderr,
/// then Go's `ServeStdio` loop over the process pipes. Clean EOF exits 0.
pub(crate) fn serve_stdio(notice: Option<Vec<u8>>) -> Answer {
    use std::io::Write as _;

    if let Some(bytes) = &notice {
        let _ = std::io::stderr().write_all(bytes);
    }
    let handler = contract_handler()?;
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    crate::mcp::stream::serve_stdio(&mut input, &mut output, &handler)?;
    Ok(Outcome::Stdout(Vec::new()))
}

/// Starts the production MCP HTTP server after the command surface has been
/// parsed, keeping long-running process behavior out of the parser outcome.
pub(crate) fn serve_http(
    host: String,
    port: i64,
    allow_remote: bool,
    notice: Option<Vec<u8>>,
) -> Answer {
    use std::io::Write as _;

    if let Some(bytes) = notice {
        let _ = std::io::stderr().write_all(&bytes);
    }
    crate::mcp::http::serve(host, port, allow_remote, || {
        contract_handler().map(|handler| std::sync::Arc::new(handler) as std::sync::Arc<_>)
    })?;
    Ok(Outcome::Stdout(Vec::new()))
}

/// The CLI commands that are thin wrappers over a mutating MCP tool: print its
/// result as JSON, or its message in text mode, where a command that changed
/// nothing fails (#1477). Read-only commands use [`contract_command_text`]
/// instead (#1302). Like Go's `RunE`, the tool runs before the format is
/// validated, so a tool error takes precedence over a format error.
fn contract_command(tool: &str, arguments: Value, parsed: &Parsed) -> Answer {
    let result = contract_call(tool, arguments)?;
    match text_render::failure(&result) {
        Some(error) if output_format(parsed)? != "json" => Err(error.into()),
        _ => emit(parsed, &result, text_render::message),
    }
}

/// [`contract_command`] for the read-only tools: JSON mode is unchanged, text
/// mode prints the payload through `render` instead of `success` (#1302). A
/// `success: false` payload prints its `error`.
fn contract_command_text(
    tool: &str,
    arguments: Value,
    parsed: &Parsed,
    render: fn(&Value) -> String,
) -> Answer {
    let mut result = contract_call(tool, arguments)?;
    let format = output_format(parsed)?;
    // Go marshals a struct for `get_events`, `poll_inbox` and a token list and
    // keeps its field order, so these tools return the finished JSON text.
    if let Value::String(rendered) = &result {
        if format == "json" {
            return Ok(Outcome::Stdout(format!("{rendered}\n").into_bytes()));
        }
        result = serde_json::from_str(rendered)?;
    }
    emit_as(format, &result, |result| {
        text_render::failure(result).unwrap_or_else(|| render(result))
    })
}

/// Go's `poll-inbox` CLI adapter: forward only explicitly supplied flags.
fn poll_inbox_command(parsed: &Parsed) -> Answer {
    let mut arguments = json!({});
    for (flag, key) in [
        ("host", "host"),
        ("username", "username"),
        ("oauth2-access-token", "oauth2_access_token"),
        ("oauth2-username", "oauth2_username"),
        ("campaign-id", "campaign_id"),
        ("folders", "folders"),
    ] {
        if let Some(value) = parsed.flags.get(flag) {
            arguments[key] = json!(value);
        }
    }
    // `parse` rejects anything but an integer and gives both names of the
    // window the same value.
    for (flag, key) in [("port", "port"), ("since", "since_days")] {
        if parsed.flags.contains_key(flag) {
            arguments[key] = json!(int_flag(parsed, flag, 0));
        }
    }
    if parsed.flags.contains_key("ssl") {
        arguments["ssl"] = json!(bool_flag(parsed, "ssl"));
    }
    contract_command_text("poll_inbox", arguments, parsed, text_render::message)
}

/// Build the provider client selected by Go's `llm.Create`, including CoreKit's
/// shared HTTP transport for Anthropic, OpenAI, Ollama and custom endpoints.
fn triage_agent(parsed: &Parsed) -> Result<AgentClient, String> {
    llm::create(
        &CreateOptions {
            provider: string_flag(parsed, "provider"),
            model: string_flag(parsed, "model"),
            ..CreateOptions::default()
        },
        &|name| env::var(name).ok(),
    )
    .map_err(|error| error.to_string())
}

fn triage_agent_call<'a>(
    agent: &'a AgentClient,
    raw_error: &'a std::sync::Mutex<Option<Vec<u8>>>,
) -> impl Fn(&str, &str, &str) -> Result<LlmResponse, String> + 'a {
    move |system_prompt, user_prompt, cache_key| {
        let result = agent.classify(
            system_prompt,
            user_prompt,
            &llm::ClassifyOptions {
                cache_key: cache_key.to_owned(),
                ..llm::ClassifyOptions::default()
            },
        );
        let (text, usage) = match result {
            Ok(result) => {
                *raw_error.lock().expect("triage error mutex") = None;
                result
            }
            Err(error) => {
                *raw_error.lock().expect("triage error mutex") =
                    error.raw_message_bytes().map(<[u8]>::to_vec);
                return Err(error.to_string());
            }
        };
        Ok(LlmResponse { text, usage })
    }
}

fn triage_error(raw_error: &std::sync::Mutex<Option<Vec<u8>>>, message: &str) -> Outcome {
    let mut bytes = raw_error
        .lock()
        .expect("triage error mutex")
        .take()
        .unwrap_or_else(|| message.as_bytes().to_vec());
    bytes.push(b'\n');
    Outcome::Stderr(bytes)
}

/// The identity profile (when one exists) and the registry for reply triage.
/// A profile that exists but cannot be read is an error, so a prompt is never
/// sent unredacted by accident.
fn triage_context(parsed: &Parsed) -> Result<(Option<Profile>, Vec<Broker>), String> {
    let profile = planning_profile(parsed)?;
    let brokers = load_brokers().map_err(|error| error.to_string())?;
    Ok((profile, brokers))
}

fn classify_reply_command(parsed: &Parsed) -> Answer {
    let request_id = triage_request_id(parsed)?;
    with_store(|store| {
        let agent = triage_agent(parsed)?;
        let (profile, brokers) = triage_context(parsed)?;
        let request = ClassifyRequest::for_request(store, &brokers, request_id)?;
        let redaction = profile.as_ref().map(triage_service::redaction_profile);
        let raw_error = std::sync::Mutex::new(None);
        let outcome = triage_service::Service::new(store)
            .classify_reply(
                request_id,
                &request,
                redaction.as_ref(),
                Some(&triage_agent_call(&agent, &raw_error)),
                string_flag(parsed, "save") != "false",
            )
            .map_err(|error| triage_error(&raw_error, &error))?;
        if let Some(error) = outcome.error {
            return Err(triage_error(&raw_error, &error));
        }
        emit(parsed, &outcome.result, |result| {
            text_render::classification(request_id, result)
        })
    })
}

fn generate_rebuttal_command(parsed: &Parsed) -> Answer {
    let request_id = triage_request_id(parsed)?;
    with_store(|store| {
        let agent = triage_agent(parsed)?;
        let (profile, brokers) = triage_context(parsed)?;
        let request = RebuttalRequest::for_request(store, &brokers, request_id)?;
        let raw_error = std::sync::Mutex::new(None);
        let result = triage_service::Service::new(store)
            .generate_rebuttal(
                request_id,
                &request,
                profile.as_ref(),
                Some(&triage_agent_call(&agent, &raw_error)),
                string_flag(parsed, "save") != "false",
            )
            .map_err(|error| triage_error(&raw_error, &error))?;
        let result = json!({
            "template_name": result.template_name,
            "label": result.label,
            "description": result.description,
            "jurisdiction": result.jurisdiction,
            "rejection_classification": result.rejection_classification,
            "confidence": result.confidence,
            "rebuttal_body": result.rebuttal_body,
            "needs_human_review": result.needs_human_review,
            "llm_used": result.llm_used,
            "usage": result.usage.record(),
        });
        emit(parsed, &result, text_render::letter)
    })
}

/// Runs one contract tool; `arguments` is a JSON object.
fn contract_call(tool: &str, arguments: Value) -> Result<Value, Outcome> {
    let arguments = arguments.as_object().cloned().unwrap_or_default();
    Ok(contract_handler()?.call(tool, &arguments)?)
}

/// Go's `grant` `PreRunE`: every flag is sent, the positional overrides
/// `--command`, and `--list` is a second name for `--list-tokens`.
fn grant_arguments(parsed: &Parsed) -> Value {
    let command = match parsed.positional.first() {
        Some(positional) => positional.clone(),
        None => string_flag_or(parsed, "command", "execute"),
    };
    json!({
        "command": command,
        "ttl": int_flag(parsed, "ttl", 86_400),
        "revoke": string_flag(parsed, "revoke"),
        "revoke_all": bool_flag(parsed, "revoke-all"),
        "list_tokens": bool_flag(parsed, "list-tokens") || bool_flag(parsed, "list"),
        "dry_run": bool_flag(parsed, "dry-run"),
    })
}

/// Go's `generate-dashboard` `PreRunE`: every flag is sent, `--open` and
/// `--auto-open` feed one argument, and the file flag defaults to
/// `report.html`. The format comes from the root persistent `--output`
/// because the local `--output` names the file, exactly like cobra's
/// shadowing.
fn generate_dashboard_command(parsed: &Parsed) -> Answer {
    let output = parsed.local_output.as_deref().unwrap_or("report.html");
    let arguments = json!({
        "output": output,
        "auto_open": bool_flag(parsed, "open") || bool_flag(parsed, "auto-open"),
        "auto_refresh": int_flag(parsed, "auto-refresh", 0),
    });
    let result = contract_call("generate_dashboard", arguments)?;
    emit_as(persistent_format(parsed)?, &result, success)
}

/// Go's `generate-report` `PreRunE`: every flag is sent, `--all` and
/// `--all-campaigns` feed one argument. Same `--output` shadowing as
/// `generate-dashboard`.
///
/// Post-cutover change #1366: text mode prints the report when no file was
/// named, or the written path, instead of Go's bare `success` (which dropped
/// the report). As in Go, the tool runs before the format is validated.
fn generate_report_command(parsed: &Parsed) -> Answer {
    let arguments = json!({
        "campaign_id": string_flag(parsed, "campaign-id"),
        "format": string_flag_or(parsed, "format", "html"),
        "output": parsed.local_output.clone().unwrap_or_default(),
        "all_campaigns": bool_flag(parsed, "all-campaigns") || bool_flag(parsed, "all"),
    });
    let result = contract_call("generate_report", arguments)?;
    Ok(Outcome::Stdout(match persistent_format(parsed)? {
        "json" => json_line(&result)?,
        _ => text_render::generated_report(&result).into_bytes(),
    }))
}

/// Go's `outputFormat`: the root persistent `--output`, defaulting to text.
/// A value set after the subcommand belongs to a shadowing local flag and
/// never reaches the format.
fn persistent_format(parsed: &Parsed) -> Result<&str, String> {
    known_format(parsed.root_output.as_deref().unwrap_or("text"))
}

fn known_format(value: &str) -> Result<&str, String> {
    match value {
        "text" | "json" => Ok(value),
        _ => Err(format!("invalid output format {value:?}: use text or json")),
    }
}

/// Go's `generate-scheduler` `PreRunE`: every flag is sent. This command has
/// no local `--output`, so the merged format applies directly.
fn generate_scheduler_command(parsed: &Parsed) -> Answer {
    let arguments = json!({
        "platform": string_flag(parsed, "platform"),
        "output_dir": string_flag(parsed, "output-dir"),
        "tick_hour": int_flag(parsed, "tick-hour", 10),
        "tick_minute": int_flag(parsed, "tick-minute", 0),
        "poll_hours": string_flag(parsed, "poll-hours"),
        "project_dir": string_flag(parsed, "project-dir"),
        "symeraseme_bin": string_flag(parsed, "symeraseme-bin"),
        "venv_activate": string_flag(parsed, "venv-activate"),
        "dry_run": bool_flag(parsed, "dry-run"),
    });
    contract_command("generate_scheduler", arguments, parsed)
}

/// Go's `calendar` `PreRunE`: `--campaign` and `--campaign-id` feed one key.
fn calendar_arguments(parsed: &Parsed) -> Value {
    let mut campaign = string_flag(parsed, "campaign-id");
    if campaign.is_empty() {
        campaign = string_flag(parsed, "campaign");
    }
    json!({"weeks": int_flag(parsed, "weeks", 4), "campaign_id": campaign})
}

/// Go's `intArgument`: the positional `TASK_ID` wins over `--task-id`.
fn int_argument(parsed: &Parsed, flag: &str, name: &str) -> Result<i64, String> {
    let Some(argument) = parsed.positional.first() else {
        return Ok(int_flag(parsed, flag, 0));
    };
    argument
        .parse()
        .map_err(|_| format!("invalid {name} {argument:?}"))
}

/// [`int_argument`] whose flag accepts Go's base prefixes.
fn triage_request_id(parsed: &Parsed) -> Result<i64, String> {
    match parsed.flags.get("request-id") {
        Some(value) if parsed.positional.is_empty() => parse_go_int_flag(value)
            .map_err(|_| "invalid request ID flag after successful argument parsing".to_owned()),
        _ => int_argument(parsed, "request-id", "request ID"),
    }
}

/// `review` — Go's `realRedactFileCommand`: the positional wins over `--path`,
/// an empty path fails before the tool runs, and the body is the
/// `redact_file` contract handler (text mode prints only `success`).
fn review_command(parsed: &Parsed) -> Answer {
    let path = parsed
        .positional
        .first()
        .cloned()
        .unwrap_or_else(|| string_flag(parsed, "path"));
    if path.is_empty() {
        return Err("a file path is required".into());
    }
    let result = contract_call("redact_file", json!({"path": path}))?;
    emit(parsed, &result, |result| {
        // #1384: text mode prints the redacted text that Go dropped as
        // `success`, ending in exactly one newline.
        let text = result
            .as_str()
            .map_or_else(|| result.to_string(), str::to_owned);
        text.strip_suffix('\n').map(str::to_owned).unwrap_or(text)
    })
}

/// `run-web-form` — Go's `realRunWebFormCommand`: all five arguments are sent
/// on every call (the positional overrides `--broker-id`), the tool runs
/// before the format is validated, and the answer goes through Go's web-action
/// rendering.
fn run_web_form_command(parsed: &Parsed) -> Answer {
    let broker_id = parsed
        .positional
        .first()
        .cloned()
        .unwrap_or_else(|| string_flag(parsed, "broker-id"));
    let arguments = json!({
        "broker_id": broker_id,
        "request_id": int_flag(parsed, "request-id", 0),
        "headed": bool_flag(parsed, "headed"),
        "screenshot_dir": string_flag(parsed, "screenshot-dir"),
        "dry_run": bool_flag(parsed, "dry-run"),
    });
    web_action_command("run_web_form", arguments, parsed)
}

/// Runs a web action. The tool runs before the output format is validated, so
/// a tool error wins over a format error.
fn web_action_command(tool: &str, arguments: Value, parsed: &Parsed) -> Answer {
    let result = contract_call(tool, arguments)?;
    if output_format(parsed)? != "json" {
        return Ok(web_action_text(&result));
    }
    let bytes = json_line(&result)?;
    Ok(match web_action_error_message(&result) {
        None => Outcome::Stdout(bytes),
        Some(message) => Outcome::StdoutStderr(bytes, message),
    })
}

/// Render the migration report even when a per-item operation fails.
fn migrate_command(parsed: &Parsed) -> Answer {
    let source = string_flag(parsed, "source");
    let destination = string_flag(parsed, "destination");
    if source.is_empty() || destination.is_empty() {
        return Err("migrate requires --source and --destination; use --dry-run first".into());
    }
    // Go resolves the home directory before Run when --home is empty.
    let mut home = string_flag(parsed, "home");
    if home.is_empty() {
        home = env::var("HOME")
            .ok()
            .filter(|value| !value.is_empty())
            .ok_or("resolve home directory: $HOME is not defined")?;
    }
    let options = symeraseme_engine::migration::Options {
        source_root: source,
        destination_root: destination,
        home_dir: home,
        source_config_root: string_flag(parsed, "source-config"),
        destination_config_root: string_flag(parsed, "destination-config"),
        backup_dir: string_flag(parsed, "backup"),
        platform: string_flag(parsed, "platform"),
        binary_path: string_flag(parsed, "binary"),
        project_dir: string_flag(parsed, "project-dir"),
        copy_secrets: bool_flag(parsed, "copy-secrets"),
        dry_run: bool_flag(parsed, "dry-run"),
        ..Default::default()
    };
    let (report, error) = symeraseme_engine::migration::run(&options);
    match report {
        Some(report) => migration_output(parsed, &report, error),
        None => Err(error.unwrap_or_default().into()),
    }
}

fn migration_output(
    parsed: &Parsed,
    report: &symeraseme_engine::migration::Report,
    error: Option<String>,
) -> Answer {
    let bytes = if bool_flag(parsed, "json") {
        let mut bytes = serde_json::to_vec_pretty(report)?;
        normalize_go_json(&mut bytes);
        bytes.push(b'\n');
        bytes
    } else {
        let mut text = format!("{}\n", report.detection.summary);
        if !report.backup_dir.is_empty() {
            text.push_str(&format!("Backup: {}\n", report.backup_dir));
        }
        for item in report.items.iter().flatten() {
            text.push_str(&format!("[{}] {}\n", item.status, item.artifact.id));
        }
        for warning in &report.warnings {
            text.push_str(&format!("Warning: {warning}\n"));
        }
        if report.dry_run {
            text.push_str("Dry run: no files were changed.\n");
        } else if report.complete {
            text.push_str("Migration complete; the Python source was retained.\n");
        }
        text.into_bytes()
    };
    Ok(match error {
        Some(error) => Outcome::StdoutStderr(bytes, format!("{error}\n").into_bytes()),
        None => Outcome::Stdout(bytes),
    })
}

/// `auto-confirm` — Go's `realAutoConfirmCommand`: a thin wrapper over the
/// `auto_confirm` tool (the tool runs before the format is validated); JSON
/// writes the confirmation result, then `webActionError` decides the exit,
/// text renders the struct-shaped action line.
fn auto_confirm_command(parsed: &Parsed) -> Answer {
    let arguments = json!({
        "request_id": int_argument(parsed, "request-id", "request ID")?,
        "headed": bool_flag(parsed, "headed"),
        "screenshot_dir": string_flag(parsed, "screenshot-dir"),
        "dry_run": bool_flag(parsed, "dry-run"),
    });
    web_action_command("auto_confirm", arguments, parsed)
}

/// Go's `webActionError`: `None` on success.
///
/// Two shapes reach it: the lower-case `map[string]any` tool results and the
/// capital-key `confirmation.Result` struct `auto_confirm` answers with.
fn web_action_error_message(result: &Value) -> Option<Vec<u8>> {
    if result.get("Success").is_some() {
        if result
            .get("Success")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return None;
        }
        if confirmation_requires_manual(result) {
            return Some(b"manual confirmation required\n".to_vec());
        }
        return Some(b"action not completed\n".to_vec());
    }
    // ponytail: Go's default arm formats the unreachable non-map case as
    // `unexpected web action result %T`; this handler only ever answers with a
    // JSON object, so a non-object is folded into the generic failure.
    // Upgrade path: mirror Go's `%T` text if a non-map result is ever wired.
    if result
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    if result.get("status").and_then(Value::as_str) == Some("manual_action_required") {
        return Some(b"manual action required\n".to_vec());
    }
    Some(b"action not completed\n".to_vec())
}

/// Go's `case confirmation.Result` branch condition, shared by the error and
/// the text renderer.
fn confirmation_requires_manual(result: &Value) -> bool {
    result
        .get("ManualActionRequired")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || result.get("Step").and_then(Value::as_str) == Some("manual_confirmation_required")
}

/// Go's `writeWebActionText`, for the capital-key `confirmation.Result`
/// shape `auto_confirm` returns.
fn confirmation_text(result: &Value) -> Outcome {
    if result
        .get("Success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Outcome::Stdout(b"success\n".to_vec());
    }
    if confirmation_requires_manual(result) {
        let line = format!(
            "manual_confirmation_required task_id={} url={}\n{}\n",
            go_fmt_value(result.get("TaskID")),
            go_fmt_value(result.get("ClickedURL")),
            go_fmt_value(result.get("Instructions")),
        );
        return Outcome::StdoutStderr(
            line.into_bytes(),
            b"manual confirmation required\n".to_vec(),
        );
    }
    let line = format!(
        "not_completed step={}: {}\n",
        go_fmt_value(result.get("Step")),
        go_fmt_value(result.get("Error")),
    );
    Outcome::StdoutStderr(line.into_bytes(), b"action not completed\n".to_vec())
}

/// Go's `writeWebActionText` for the `map[string]any` arm.
fn web_action_text(result: &Value) -> Outcome {
    if result.get("Success").is_some() {
        return confirmation_text(result);
    }
    if result
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Outcome::Stdout(b"success\n".to_vec());
    }
    if result.get("status").and_then(Value::as_str) == Some("manual_action_required") {
        let line = format!(
            "manual_action_required task_id={} url={}\n{}\n",
            go_fmt_value(result.get("task_id")),
            go_fmt_value(result.get("url")),
            go_fmt_value(result.get("instructions")),
        );
        return Outcome::StdoutStderr(line.into_bytes(), b"manual action required\n".to_vec());
    }
    let line = format!("not_completed: {}\n", go_fmt_value(result.get("error")));
    Outcome::StdoutStderr(line.into_bytes(), b"action not completed\n".to_vec())
}

/// Go's `fmt` `%v` for the scalars a web-action map carries. Missing keys are
/// nil and print `<nil>`.
// ponytail: the non-scalar fallback renders compact JSON rather than Go's
// `[a b]` slice spelling; only `task_id`, `url`, `instructions` and `error`
// reach this helper and all four are scalars or nil.
fn go_fmt_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "<nil>".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(other) => other.to_string(),
    }
}

/// `plan tick` — Go's `tickCommandWith`, batch limit disabled (`batch_size: 0`).
///
/// Post-cutover contract change #1362: Go never applied a non-dry tick. Now
/// [`deadlines::apply_tick`] records the state transitions and queues due
/// reminders and DPA complaints as manual tasks; `applied` in JSON and one text
/// line per action report it. Without actions, and with `--dry-run`, the
/// output stays Go's.
fn plan_tick(parsed: &Parsed) -> Answer {
    with_store(|store| {
        let dry_run = bool_flag(parsed, "dry-run");
        let format = output_format(parsed)?;
        let now = now_utc();
        let actions = deadlines::run_tick(
            store,
            &RunOpts {
                dry_run,
                batch_size: 0,
            },
            now,
        )?;
        let applied = if dry_run {
            Vec::new()
        } else {
            deadlines::apply_tick(store, &actions, now)
        };
        let mut payload = tick_actions_value(&actions, dry_run, &applied);
        let mut text = format!("tick complete: {} action(s)", actions.len());
        for outcome in &applied {
            text.push_str(&tick_outcome_line(outcome));
        }
        if symeraseme_core::monitor::configured(store)? {
            tick_monitoring(parsed, store, now.unix_timestamp(), &mut payload, &mut text)?;
        }
        emit_as(format, &payload, |_| text)
    })
}

/// The monitoring and monthly footprint checks of a tick, added to its result.
fn tick_monitoring(
    parsed: &Parsed,
    store: &Store,
    now: i64,
    payload: &mut Value,
    text: &mut String,
) -> Result<(), String> {
    let dry_run = bool_flag(parsed, "dry-run");
    let emails = monitor::profile_emails()?;
    let monitor = symeraseme_core::monitor::Monitor::open(store, &emails)?;
    let settings = monitor.settings()?;
    let mut check = monitor.check(now, dry_run, true)?;
    let mut monthly = None;
    if settings.monthly && !dry_run {
        let alerts = monitor::all_alerts(&monitor)?;
        let result =
            symeraseme_core::footprint::execute(store, "monthly", &json!({}), &alerts, now)?;
        if result["changed"].as_bool().unwrap_or(false) {
            monitor.notify(&format!("footprint:{now}"), "footprint")?;
        }
        monthly = Some(result);
    }
    let sent = if dry_run {
        0
    } else {
        monitor::deliver_pending_notifications(store, &monitor, parsed, now, &emails)?
    };
    check["notifications_sent"] = json!(sent);
    text.push('\n');
    text.push_str(&monitor::render_check(&check));
    payload["monitoring"] = check;
    if let Some(monthly) = monthly {
        if monthly["baseline"].as_bool().unwrap_or(false) {
            text.push_str("\nfootprint monthly: baseline captured");
        } else if monthly["changed"].as_bool().unwrap_or(false) {
            text.push_str(&format!(
                "\nfootprint monthly: {} new profile(s), score change {:+}",
                monthly["new_profiles"].as_array().map_or(0, Vec::len),
                monthly["score_change"].as_i64().unwrap_or(0)
            ));
        } else if monthly["skipped"].as_bool().unwrap_or(false) {
            text.push_str("\nfootprint monthly: interval not elapsed");
        } else {
            text.push_str("\nfootprint monthly: no changes");
        }
        payload["footprint"] = monthly;
    }
    Ok(())
}

fn tick_outcome_line(outcome: &TickOutcome) -> String {
    let request = outcome.request_id;
    let action = &outcome.action;
    if !outcome.error.is_empty() {
        return format!("\n  request #{request}: {action} failed: {}", outcome.error);
    }
    match outcome.manual_task_id {
        Some(task) if outcome.event_type.is_empty() => {
            format!("\n  request #{request}: {action} already queued as manual task #{task}")
        }
        Some(task) => format!("\n  request #{request}: {action} queued as manual task #{task}"),
        None => format!("\n  request #{request}: recorded {}", outcome.event_type),
    }
}

fn tick_actions_value(actions: &[TickAction], dry_run: bool, applied: &[TickOutcome]) -> Value {
    // Go's outer map sorts keys, while Action is a struct and retains its
    // declared capitalized field order. Its Payload is a sorted Go map.
    let actions = if actions.is_empty() {
        Value::Null
    } else {
        Value::Array(
            actions
                .iter()
                .map(|action| {
                    json!({
                        "RequestID": action.request_id,
                        "BrokerID": action.broker_id,
                        "CampaignID": action.campaign_id,
                        "CurrentStatus": action.current_status,
                        "ActionType": action.action_type,
                        "EventType": action.event_type,
                        "Description": action.description,
                        "Payload": go_map_order(Value::Object(action.payload.clone())),
                        "DryRun": action.dry_run,
                    })
                })
                .collect(),
        )
    };
    if applied.is_empty() {
        return json!({"actions": actions, "dry_run": dry_run, "success": true});
    }
    json!({
        "actions": actions,
        "applied": applied,
        "dry_run": dry_run,
        "success": true,
    })
}

fn output_format(parsed: &Parsed) -> Result<&str, String> {
    if bool_flag(parsed, "json") {
        return Ok("json");
    }
    known_format(parsed.flags.get("output").map_or("text", String::as_str))
}

fn json_line<T: Serialize>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = serde_json::to_vec(value)?;
    normalize_go_json(&mut bytes);
    bytes.push(b'\n');
    Ok(bytes)
}

fn normalize_go_json(bytes: &mut Vec<u8>) {
    let mut normalized = Vec::with_capacity(bytes.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            let html_escape = match byte {
                b'&' => Some(b"\\u0026".as_slice()),
                b'<' => Some(b"\\u003c".as_slice()),
                b'>' => Some(b"\\u003e".as_slice()),
                _ => None,
            };
            if let Some(escape) = html_escape {
                normalized.extend_from_slice(escape);
                index += 1;
                continue;
            }
            if bytes[index..].starts_with(b"\xE2\x80\xA8") {
                normalized.extend_from_slice(b"\\u2028");
                index += 3;
                continue;
            }
            if bytes[index..].starts_with(b"\xE2\x80\xA9") {
                normalized.extend_from_slice(b"\\u2029");
                index += 3;
                continue;
            }
            normalized.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            normalized.push(byte);
            index += 1;
            continue;
        }
        if byte == b'-' || byte.is_ascii_digit() {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_digit()
                    || matches!(bytes[index], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                index += 1;
            }
            let token = &bytes[start..index];
            if token.ends_with(b".0") && !token.iter().any(|byte| matches!(byte, b'e' | b'E')) {
                normalized.extend_from_slice(&token[..token.len() - 2]);
            } else {
                normalized.extend_from_slice(token);
            }
            continue;
        }
        normalized.push(byte);
        index += 1;
    }
    *bytes = normalized;
}

fn load_brokers() -> Result<Vec<Broker>, symeraseme_core::registry::RegistryError> {
    match env::var_os("SYMERASEME_RESOURCES") {
        Some(resources) if !resources.is_empty() => load_from_dir(Path::new(&resources)),
        _ => load_embedded(),
    }
}

fn brokers_list(parsed: &Parsed) -> Answer {
    let brokers = load_brokers()?;
    let include_disabled = bool_flag(parsed, "include-disabled");
    let status = string_flag_or(parsed, "status", "active");
    let filtered = filter_brokers(
        &brokers,
        &BrokerFilter {
            jurisdiction: parsed.flags.get("jurisdiction").cloned(),
            law: parsed.flags.get("law").cloned(),
            priority: parsed.flags.get("priority").cloned(),
            category: None,
            include_disabled,
            status: Some(status.clone()),
            include_inactive: bool_flag(parsed, "include-inactive"),
        },
    );
    let envelope = BrokersListEnvelope {
        count: filtered.len(),
        brokers: filtered,
        filters: BrokersListFilters {
            include_disabled,
            status,
        },
        schema_version: 1,
    };
    emit(parsed, &envelope, |list| {
        format!("{} broker(s)", list.count)
    })
}

fn brokers_show(parsed: &Parsed) -> Answer {
    let broker_id = required_argument(parsed)?;
    let brokers = load_brokers()?;
    let broker = brokers
        .iter()
        .find(|broker| broker.id == *broker_id)
        .ok_or_else(|| format!("broker {broker_id:?} not found"))?;
    let envelope = BrokerShowEnvelope {
        broker,
        schema_version: 1,
    };
    emit(parsed, &envelope, |_| {
        format!("{} ({})", broker.name, broker.id)
    })
}

/// Go's `registry list`: the whole embedded registry, unfiltered.
///
/// Unlike `brokers list` this applies no status filter and emits no `filters`
/// object, because `realRegistryCommand` calls `loadRegistry` and marshals the
/// slice directly. The two commands therefore disagree on both the count
/// (1,277 here against 1,273 active) and the envelope shape, and that
/// disagreement is the contract.
fn registry_list(parsed: &Parsed) -> Answer {
    let brokers = load_brokers()?;
    let envelope = RegistryListEnvelope {
        count: brokers.len(),
        brokers: brokers.iter().collect(),
        schema_version: 1,
    };
    emit(parsed, &envelope, |list| {
        format!("{} broker(s)", list.count)
    })
}

/// Go's `registry validate`: it re-loads the registry and reports the count.
///
/// The totals are load-bearing: a load that cannot complete returns the error
/// rather than a partial report, so `failed` and `duplicate_ids` are always
/// zero here. Reporting them as measured zeros would overstate the check, so
/// they are reported exactly as Go does — structurally present, always zero —
/// and the real per-file validation evidence lives with the loader
/// (`load_reporting_from_dir`), not in this envelope.
fn registry_validate(parsed: &Parsed) -> Answer {
    let envelope = RegistryValidateEnvelope {
        ok: true,
        schema_version: 1,
        totals: RegistryValidateTotals {
            duplicate_ids: 0,
            failed: 0,
            valid: load_brokers()?.len(),
        },
    };
    emit(parsed, &envelope, |report| {
        format!("OK: {} broker(s)", report.totals.valid)
    })
}

fn render_template(parsed: &Parsed) -> Answer {
    let template_name = required_argument(parsed)?;
    let paths = ProfilePaths::from_process();
    let profile = if profile_exists(Path::new(""), &paths) {
        let mut keys = MasterKeyResolver::from_process();
        Some(load_profile(Path::new(""), &paths, &mut keys)?)
    } else {
        None
    };
    let context = render_context(
        profile.as_ref(),
        string_flag(parsed, "broker-name"),
        string_flag(parsed, "broker-website"),
    );

    let lookup_name = normalize_template_name(template_name);
    let unknown = || format!("templating: unknown template {lookup_name:?}");
    if !list_template_names().contains(&lookup_name) {
        return Err(unknown().into());
    }
    let content =
        render(lookup_name, &context).map_err(|error| match error.to_string().as_str() {
            "unknown template" | "invalid template name" => unknown(),
            message => format!("templating: {message}"),
        })?;
    Ok(Outcome::Stdout(content.into_bytes()))
}

fn init_profile_command(parsed: &Parsed) -> Answer {
    let mut full_name = string_flag(parsed, "full-name").trim().to_owned();
    let mut email = string_flag(parsed, "email").trim().to_owned();
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        full_name = ask("Full name", full_name, &mut stdin.lock())?;
        email = ask("Email address", email, &mut stdin.lock())?;
    }
    if full_name.is_empty() || email.is_empty() {
        return Err("--full-name and --email are required".into());
    }
    if !is_plain_address(&email) {
        return Err("invalid email address".into());
    }
    let location = string_flag(parsed, "profile");
    let location = Path::new(&location);
    let paths = ProfilePaths::from_process();
    let mut keys = MasterKeyResolver::from_process();
    // Go replaced an existing profile without a word: its other details were
    // gone, and so was one that only needed its own key back.
    let mut profile = match load_profile(location, &paths, &mut keys) {
        Ok(profile) => profile,
        Err(ProfileError::NotFound) => Profile::default(),
        // Without its key or folder a new profile could not be saved either.
        Err(error @ (ProfileError::Key(_) | ProfileError::Stat)) => return Err(error.into()),
        Err(error) => {
            let kept = paths.resolve(location);
            return Err(format!(
                "{error}\n{} was not changed; move it away to start a new profile",
                kept.display()
            )
            .into());
        }
    };
    profile.full_name = full_name;
    // The first address is the main one, the others stay.
    profile.email_addresses.retain(|known| *known != email);
    match profile.email_addresses.first_mut() {
        Some(first) => *first = email,
        None => profile.email_addresses.push(email),
    }
    let target = init_profile(&profile, location, &paths, &mut keys)?;
    let payload = json!({
        "profile_path": target.to_string_lossy(),
        "success": true,
    });
    emit(parsed, &payload, |_| {
        format!("identity profile saved at {}", target.display())
    })
}

/// Asks for a value that was not given as a flag (#1485). Typed here, it stays
/// out of the shell history.
fn ask(label: &str, given: String, input: &mut impl BufRead) -> std::io::Result<String> {
    if !given.is_empty() {
        return Ok(given);
    }
    eprint!("{label}: ");
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

fn show_profile_command(parsed: &Parsed) -> Answer {
    let profile = load_profile(
        Path::new(""),
        &ProfilePaths::from_process(),
        &mut MasterKeyResolver::from_process(),
    )?;
    emit(parsed, &profile, |profile| {
        let mut output = format!("Name: {}", profile.full_name);
        for value in &profile.email_addresses {
            output.push_str(&format!("\nEmail: {value}"));
        }
        for value in &profile.jurisdictions {
            output.push_str(&format!("\nJurisdiction: {value}"));
        }
        output
    })
}

/// Go accepts the address only when `mail.ParseAddress` round-trips it
/// unchanged: a bare dot-atom local part, `@`, and a dot-atom or bracketed
/// domain literal. Display names and quoted local parts never round-trip.
fn is_plain_address(email: &str) -> bool {
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    if !is_dot_atom(local) {
        return false;
    }
    if let Some(literal) = domain.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return !literal.is_empty()
            && literal
                .chars()
                .all(|c| c > ' ' && c != '[' && c != ']' && c != '\\' && c != '\u{7f}');
    }
    is_dot_atom(domain)
}

fn is_dot_atom(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|atom| {
            !atom.is_empty()
                && atom.chars().all(|c| {
                    c.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(c) || !c.is_ascii()
                })
        })
}

fn normalize_template_name(input: &str) -> &str {
    let name = input.strip_prefix("laws/").unwrap_or(input);
    name.strip_prefix("templates/").unwrap_or(name)
}

fn render_context(
    profile: Option<&Profile>,
    broker_name: String,
    broker_website: String,
) -> RenderContext {
    let mut context = profile.map_or_else(RenderContext::without_profile, RenderContext::from);
    if profile.is_some() {
        context.date_of_birth.get_or_insert_default();
    }
    context.broker_name = broker_name;
    context.broker_website = broker_website;
    context
}

#[derive(Serialize)]
struct ConfigEnvelope<'a> {
    config: &'a Config,
    success: bool,
}

fn config_show(parsed: &Parsed) -> Answer {
    let config = Config::load(&process_context())?;
    if string_flag(parsed, "output") == "json" {
        let mut bytes = serde_json::to_vec(&ConfigEnvelope {
            config: &config,
            success: true,
        })?;
        bytes.push(b'\n');
        return Ok(Outcome::Stdout(bytes));
    }
    Ok(Outcome::Stdout(
        format!("data_dir={}\nport={}\n", config.data_dir, config.port).into_bytes(),
    ))
}

fn completion(shell: &str) -> Answer {
    let body = match shell {
        "bash" => include_str!("commands/completion/bash.txt"),
        "zsh" => include_str!("commands/completion/zsh.txt"),
        "fish" => include_str!("commands/completion/fish.txt"),
        "powershell" => include_str!("commands/completion/powershell.txt"),
        _ => return Err(format!("unsupported completion shell: {shell}").into()),
    };
    Ok(Outcome::Stdout(body.as_bytes().to_vec()))
}

fn render_help(specs: &[CommandSpec], path: &[String]) -> String {
    let path_refs = path.iter().map(String::as_str).collect::<Vec<_>>();
    let spec = command_surface::find(specs, &path_refs)
        .or_else(|| command_surface::find(specs, &[]))
        .expect("root command");
    let children = command_surface::children(specs, &path_refs)
        .into_iter()
        .filter(|child| !child.hidden)
        .collect::<Vec<_>>();
    let mut out = String::new();
    let heading = if spec.long.is_empty() {
        spec.short
    } else {
        spec.long
    };
    if !heading.is_empty() {
        out.push_str(heading);
        out.push_str("\n\n");
    }
    out.push_str("Usage:\n  ");
    if path.is_empty() {
        out.push_str(ROOT_NAME);
        out.push_str(" [command]");
    } else {
        out.push_str(ROOT_NAME);
        out.push(' ');
        if path.len() > 1 {
            out.push_str(&path[..path.len() - 1].join(" "));
            out.push(' ');
        }
        out.push_str(spec.use_line);
        if !spec.use_line.contains("[flags]") {
            if children.is_empty() {
                out.push_str(" [flags]");
            } else {
                out.push_str(" [command]");
            }
        }
    }
    out.push_str("\n\n");
    if !children.is_empty() {
        out.push_str("Available Commands:\n");
        let max_len = children
            .iter()
            .map(|child| child.path.rsplit(' ').next().unwrap_or("").len())
            .max()
            .unwrap_or(0);
        let command_column = (max_len + 3).max(14);
        for child in &children {
            let name = child.path.rsplit(' ').next().unwrap_or("");
            let desc = child.short;
            out.push_str("  ");
            out.push_str(name);
            let padding = command_column.saturating_sub(2 + name.len());
            out.extend(std::iter::repeat_n(' ', padding));
            out.push_str(desc);
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str("Flags:\n");
    let local = local_flags(spec);
    out.push_str(&render_flags(
        &local,
        path.last().map(String::as_str).unwrap_or(ROOT_NAME),
    ));
    if has_global_output(spec, path) {
        out.push_str("\nGlobal Flags:\n");
        out.push_str(&render_flags(
            &[FlagDisplay {
                flag: &GLOBAL_OUTPUT,
                shorthand: false,
            }],
            path.last().map(String::as_str).unwrap_or(ROOT_NAME),
        ));
    }
    if !children.is_empty() {
        let use_text = if path.is_empty() {
            "[command]".to_owned()
        } else {
            format!("{} [command]", path.join(" "))
        };
        out.push_str(&format!(
            "\nUse \"{ROOT_NAME} {use_text} --help\" for more information about a command.\n"
        ));
    }
    out
}

fn local_flags(spec: &CommandSpec) -> Vec<FlagDisplay<'_>> {
    let mut flags = spec
        .flags
        .iter()
        .map(|flag| FlagDisplay {
            flag,
            shorthand: flag.name == "version",
        })
        .collect::<Vec<_>>();
    flags.push(FlagDisplay {
        flag: &HELP_FLAG_FOR_RENDER,
        shorthand: true,
    });
    if spec.path.is_empty() {
        flags.push(FlagDisplay {
            flag: &GLOBAL_OUTPUT,
            shorthand: false,
        });
    }
    flags.sort_by(|a, b| a.flag.name.cmp(b.flag.name));
    flags
}
static HELP_FLAG_FOR_RENDER: FlagSpec = FlagSpec {
    name: "help",
    kind: "bool",
    default: "false",
    usage: "",
};

fn has_global_output(spec: &CommandSpec, path: &[String]) -> bool {
    !(path.is_empty() || spec.flags.iter().any(|flag| flag.name == "output"))
}

struct FlagDisplay<'a> {
    flag: &'a FlagSpec,
    shorthand: bool,
}
fn render_flags(flags: &[FlagDisplay<'_>], command_name: &str) -> String {
    let mut labels = flags
        .iter()
        .map(|item| flag_label(item))
        .collect::<Vec<_>>();
    let max = labels.iter().map(String::len).max().unwrap_or(0);
    let mut out = String::new();
    for (index, item) in flags.iter().enumerate() {
        let label = std::mem::take(&mut labels[index]);
        out.push_str(&label);
        out.extend(std::iter::repeat_n(' ', max + 3 - label.len()));
        let usage = if item.flag.name == "help" {
            "help for".to_owned()
        } else {
            item.flag.usage.to_owned()
        };
        let usage = if item.flag.name == "help" {
            format!("help for {command_name}")
        } else {
            usage
        };
        // The caller patches the command-specific help wording through the
        // stable flag usage field below; this branch only handles formatting.
        out.push_str(&usage);
        let default = default_suffix(item.flag);
        if !default.is_empty() {
            out.push_str(&default);
        }
        out.push('\n');
    }
    out
}
fn flag_label(item: &FlagDisplay<'_>) -> String {
    let prefix = if item.shorthand {
        if item.flag.name == "version" {
            "  -v, --"
        } else {
            "  -h, --"
        }
    } else {
        "      --"
    };
    let mut label = format!("{}{}", prefix, item.flag.name);
    if item.flag.kind != "bool" {
        label.push(' ');
        label.push_str(item.flag.kind);
    }
    label
}
fn default_suffix(flag: &FlagSpec) -> String {
    match (flag.kind, flag.default) {
        ("bool", "true") => " (default true)".to_owned(),
        ("int", value) if value != "0" => format!(" (default {value})"),
        ("string", value) if !value.is_empty() => format!(" (default \"{value}\")"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{TickAction, ask, clap_surface, json_line, tick_actions_value};
    use serde_json::json;

    #[test]
    fn a_missing_value_is_asked_for_and_a_given_one_is_not() {
        let mut typed = "  Jane Doe \n\n".as_bytes();
        let mut answer = |given: &str| ask("Full name", given.to_owned(), &mut typed).unwrap();
        assert_eq!(answer("Alice"), "Alice");
        assert_eq!(answer(""), "Jane Doe");
        assert_eq!(answer(""), "");
    }

    /// The MCP servers keep one handler for their whole lifetime, so the
    /// production handler must record the time of each call, not the time it
    /// was built (#1312).
    #[test]
    fn contract_handler_records_the_time_of_each_call() {
        use crate::mcp::handler::ToolHandler;
        let temp = tempfile::tempdir().expect("temporary workspace");
        let data_dir = temp.path().join("data");
        std::fs::create_dir_all(&data_dir).expect("data dir");
        let environment = std::collections::BTreeMap::from([(
            "SYMERASEME_DATA_DIR".to_owned(),
            data_dir.to_string_lossy().into_owned(),
        )]);
        let root = temp.path().to_path_buf();
        let handler = super::contract_handler_for(
            root.clone(),
            super::ConfigContext::new(root.clone(), root, environment),
        );
        let as_of = |handler: &dyn ToolHandler| {
            handler
                .call("get_calendar", &serde_json::Map::new())
                .expect("calendar")["as_of"]
                .as_str()
                .expect("as_of string")
                .to_owned()
        };
        let first = as_of(&handler);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let second = as_of(&handler);
        assert_ne!(
            first, second,
            "a later call must not reuse the first instant"
        );
    }

    fn count_commands(command: &clap::Command) -> usize {
        1 + command.get_subcommands().map(count_commands).sum::<usize>()
    }

    #[test]
    fn actual_clap_tree_matches_frozen_inventory() {
        let command = clap_surface();
        // 51 frozen Go nodes plus the post-cutover `plan delete` (#1297),
        // `manual-tasks send` (#1375), `requests record-sent` (#1392) and the
        // opt-in `footprint scan` (#1460).
        assert_eq!(count_commands(&command), 51 + 4 + 29);
        assert_eq!(command.get_subcommands().count(), 33);
        let serve = command
            .get_subcommands()
            .find(|child| child.get_name() == "serve")
            .expect("hidden serve compatibility command");
        assert!(serve.is_hide_set());
    }

    #[test]
    fn positive_tick_action_uses_go_struct_json_bytes() {
        let action = TickAction {
            request_id: 7,
            broker_id: "broker-a".to_owned(),
            campaign_id: "c".to_owned(),
            current_status: "OVERDUE".to_owned(),
            action_type: "draft_dpa_complaint".to_owned(),
            event_type: "DPA_COMPLAINT_DRAFTED".to_owned(),
            description: "Act <now>".to_owned(),
            payload: json!({"z": 2, "a": 1}).as_object().unwrap().clone(),
            dry_run: true,
        };
        assert_eq!(
            json_line(&tick_actions_value(&[action], true, &[])).unwrap(),
            b"{\"actions\":[{\"RequestID\":7,\"BrokerID\":\"broker-a\",\"CampaignID\":\"c\",\"CurrentStatus\":\"OVERDUE\",\"ActionType\":\"draft_dpa_complaint\",\"EventType\":\"DPA_COMPLAINT_DRAFTED\",\"Description\":\"Act \\u003cnow\\u003e\",\"Payload\":{\"a\":1,\"z\":2},\"DryRun\":true}],\"dry_run\":true,\"success\":true}\n"
        );
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "migration-cli-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn migration_failed_secret_copy_emits_report_and_error() {
        let root = Scratch::new();
        let source = root.path().join("source");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("identity.enc"), b"synthetic encrypted fixture").unwrap();
        let destination = root.path().join("destination");
        let args = vec![
            "migrate".into(),
            "--source".into(),
            source.to_string_lossy().into_owned(),
            "--destination".into(),
            destination.to_string_lossy().into_owned(),
            "--home".into(),
            root.path().to_string_lossy().into_owned(),
            "--platform".into(),
            "cron".into(),
            "--copy-secrets".into(),
            "--json".into(),
        ];
        let Outcome::StdoutStderr(stdout, stderr) = execute(&args) else {
            panic!("expected report and error")
        };
        let report: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(report["items"][0]["status"], "planned");
        assert_eq!(
            stderr,
            b"secret store was detected but no migratable SecretStore was injected\n"
        );
        assert!(!destination.exists());
    }
    #[test]
    fn migration_repeated_platform_uses_last_value() {
        let root = Scratch::new();
        let source = root.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let args = vec![
            "migrate".into(),
            "--source".into(),
            source.to_string_lossy().into_owned(),
            "--destination".into(),
            root.path()
                .join("destination")
                .to_string_lossy()
                .into_owned(),
            "--home".into(),
            root.path().to_string_lossy().into_owned(),
            "--platform".into(),
            "cron".into(),
            "--platform".into(),
            "unsupported".into(),
            "--dry-run".into(),
        ];
        let Outcome::Stderr(stderr) = execute(&args) else {
            panic!("expected invalid platform")
        };
        assert_eq!(
            stderr,
            b"unsupported platform: unsupported (choose cron, launchd, or systemd)\n"
        );
    }
}
