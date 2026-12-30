//! Frozen, reviewable command surface for the Rust CLI.

#![allow(clippy::too_many_lines)]

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlagSpec {
    pub name: &'static str,
    pub kind: &'static str,
    pub default: &'static str,
    pub usage: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandSpec {
    pub path: &'static str,
    pub use_line: &'static str,
    pub short: &'static str,
    pub long: &'static str,
    pub hidden: bool,
    pub args_required: bool,
    pub positionals: &'static [&'static str],
    pub flags: &'static [FlagSpec],
}

/// Whether a flag may be repeated, accumulating every value instead of keeping
/// the last one.
///
/// #1392: `plan create --broker` names several brokers in one call, the only
/// repeated flag on the surface. A `FlagSpec` field would have to be written
/// into every literal for one flag, so the exception is spelled out here and
/// both parsers consult it: the clap surface (for `ArgAction::Append`) and the
/// hand parser that produces [`crate::cli::Outcome`].
pub fn is_repeatable_flag(path: &str, name: &str) -> bool {
    path == "plan create" && name == "broker"
}

pub fn all() -> Vec<CommandSpec> {
    let mut specs = vec![
        CommandSpec {
            path: "",
            use_line: "symeraseme",
            short: "Automated data broker removal tool",
            long: "symeraseme is the command-line interface of Symaira EraseMe, which plans, sends and tracks data broker removal requests. Run `symeraseme registry validate` and `symeraseme config show` to check the broker registry and your configuration; `symeraseme <command> --help` describes every command.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "version",
                kind: "bool",
                default: "false",
                usage: "version for symeraseme",
            }],
        },
        CommandSpec {
            path: "auto-confirm",
            use_line: "auto-confirm REQUEST_ID",
            short: "Create a manual confirmation task for a broker reply",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["REQUEST_ID"],
            flags: &[
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "Preview without clicking",
                },
                FlagSpec {
                    name: "headed",
                    kind: "bool",
                    default: "false",
                    usage: "Run browser in headed mode",
                },
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Removal request ID",
                },
                FlagSpec {
                    name: "screenshot-dir",
                    kind: "string",
                    default: "",
                    usage: "Directory for screenshots",
                },
            ],
        },
        CommandSpec {
            path: "brokers",
            use_line: "brokers",
            short: "brokers commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "brokers list",
            use_line: "list",
            short: "List brokers",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "include-disabled",
                    kind: "bool",
                    default: "false",
                    usage: "include disabled brokers",
                },
                FlagSpec {
                    name: "include-inactive",
                    kind: "bool",
                    default: "false",
                    usage: "include inactive brokers",
                },
                FlagSpec {
                    name: "jurisdiction",
                    kind: "string",
                    default: "",
                    usage: "jurisdiction filter",
                },
                FlagSpec {
                    name: "law",
                    kind: "string",
                    default: "",
                    usage: "law filter",
                },
                FlagSpec {
                    name: "priority",
                    kind: "string",
                    default: "",
                    usage: "priority filter",
                },
                FlagSpec {
                    name: "status",
                    kind: "string",
                    default: "active",
                    usage: "status filter",
                },
            ],
        },
        CommandSpec {
            path: "brokers show",
            use_line: "show BROKER_ID",
            short: "Show one broker",
            long: "",
            hidden: false,
            args_required: true,
            positionals: &["BROKER_ID"],
            flags: &[],
        },
        CommandSpec {
            path: "calendar",
            use_line: "calendar",
            short: "Show upcoming deadlines and next actions by week",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "campaign",
                    kind: "string",
                    default: "",
                    usage: "Filter by campaign identifier",
                },
                FlagSpec {
                    name: "campaign-id",
                    kind: "string",
                    default: "",
                    usage: "Filter by campaign identifier",
                },
                FlagSpec {
                    name: "weeks",
                    kind: "int",
                    default: "4",
                    usage: "Number of weeks to look ahead",
                },
            ],
        },
        CommandSpec {
            path: "classify-reply",
            use_line: "classify-reply REQUEST_ID",
            short: "Classify a broker reply via LLM",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["REQUEST_ID"],
            flags: &[
                FlagSpec {
                    name: "model",
                    kind: "string",
                    default: "",
                    usage: "LLM model override",
                },
                FlagSpec {
                    name: "provider",
                    kind: "string",
                    default: "",
                    usage: "LLM provider override",
                },
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Removal request ID",
                },
                FlagSpec {
                    name: "save",
                    kind: "bool",
                    default: "true",
                    usage: "Save classification to database",
                },
            ],
        },
        CommandSpec {
            path: "completion",
            use_line: "completion [bash|zsh|fish|powershell]",
            short: "Generate shell completion scripts",
            long: "",
            hidden: false,
            args_required: true,
            positionals: &["[bash|zsh|fish|powershell]"],
            flags: &[],
        },
        CommandSpec {
            path: "config",
            use_line: "config",
            short: "config commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "config show",
            use_line: "show",
            short: "Show effective configuration",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "output",
                kind: "string",
                default: "text",
                usage: "output format: text or json",
            }],
        },
        CommandSpec {
            path: "dashboard",
            use_line: "dashboard",
            short: "Show aggregated campaign and request status",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "events",
            use_line: "events",
            short: "events commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "events show",
            use_line: "show REQUEST_ID",
            short: "Show the event history of a request",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["REQUEST_ID"],
            flags: &[
                FlagSpec {
                    name: "after-event-id",
                    kind: "int",
                    default: "0",
                    usage: "Only return events with ID greater than this",
                },
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Removal request ID",
                },
            ],
        },
        CommandSpec {
            path: "generate-dashboard",
            use_line: "generate-dashboard",
            short: "Generate an HTML dashboard file",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "auto-open",
                    kind: "bool",
                    default: "false",
                    usage: "Open dashboard in browser after generation",
                },
                FlagSpec {
                    name: "auto-refresh",
                    kind: "int",
                    default: "0",
                    usage: "Auto-refresh interval in seconds (0 = disabled)",
                },
                FlagSpec {
                    name: "open",
                    kind: "bool",
                    default: "false",
                    usage: "Open dashboard in browser after generation",
                },
                FlagSpec {
                    name: "output",
                    kind: "string",
                    default: "report.html",
                    usage: "Output file path",
                },
            ],
        },
        CommandSpec {
            path: "generate-rebuttal",
            use_line: "generate-rebuttal REQUEST_ID",
            short: "Generate a rebuttal for a rejection",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["REQUEST_ID"],
            flags: &[
                FlagSpec {
                    name: "model",
                    kind: "string",
                    default: "",
                    usage: "LLM model override",
                },
                FlagSpec {
                    name: "provider",
                    kind: "string",
                    default: "",
                    usage: "LLM provider override",
                },
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Removal request ID",
                },
                FlagSpec {
                    name: "save",
                    kind: "bool",
                    default: "true",
                    usage: "Save rebuttal to database",
                },
            ],
        },
        CommandSpec {
            path: "generate-report",
            use_line: "generate-report",
            short: "Generate a campaign report file",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "all",
                    kind: "bool",
                    default: "false",
                    usage: "Include all campaigns",
                },
                FlagSpec {
                    name: "all-campaigns",
                    kind: "bool",
                    default: "false",
                    usage: "Include all campaigns",
                },
                FlagSpec {
                    name: "campaign-id",
                    kind: "string",
                    default: "",
                    usage: "Campaign identifier",
                },
                FlagSpec {
                    name: "format",
                    kind: "string",
                    default: "html",
                    usage: "Report format",
                },
                FlagSpec {
                    name: "output",
                    kind: "string",
                    default: "",
                    usage: "Output file path",
                },
            ],
        },
        CommandSpec {
            path: "generate-scheduler",
            use_line: "generate-scheduler",
            short: "Generate scheduler files for periodic runs",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "Preview without writing files",
                },
                FlagSpec {
                    name: "output-dir",
                    kind: "string",
                    default: "",
                    usage: "Output directory for config files",
                },
                FlagSpec {
                    name: "platform",
                    kind: "string",
                    default: "",
                    usage: "Target platform (auto-detected if omitted)",
                },
                FlagSpec {
                    name: "poll-hours",
                    kind: "string",
                    default: "",
                    usage: "Comma-separated hours for inbox polling",
                },
                FlagSpec {
                    name: "project-dir",
                    kind: "string",
                    default: "",
                    usage: "Project directory path",
                },
                FlagSpec {
                    name: "symeraseme-bin",
                    kind: "string",
                    default: "",
                    usage: "Path to symeraseme binary",
                },
                FlagSpec {
                    name: "tick-hour",
                    kind: "int",
                    default: "10",
                    usage: "Hour to run tick engine",
                },
                FlagSpec {
                    name: "tick-minute",
                    kind: "int",
                    default: "0",
                    usage: "Minute to run tick engine",
                },
                FlagSpec {
                    name: "venv-activate",
                    kind: "string",
                    default: "",
                    usage: "Virtualenv activate script path",
                },
            ],
        },
        CommandSpec {
            path: "grant",
            use_line: "grant [COMMAND]",
            short: "Issue or revoke consent tokens for non-dry execution",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["[COMMAND]"],
            flags: &[
                FlagSpec {
                    name: "command",
                    kind: "string",
                    default: "execute",
                    usage: "Command to grant consent for",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "Preview without issuing or revoking",
                },
                FlagSpec {
                    name: "list",
                    kind: "bool",
                    default: "false",
                    usage: "List all active tokens",
                },
                FlagSpec {
                    name: "list-tokens",
                    kind: "bool",
                    default: "false",
                    usage: "List all active tokens",
                },
                FlagSpec {
                    name: "revoke",
                    kind: "string",
                    default: "",
                    usage: "Token value to revoke",
                },
                FlagSpec {
                    name: "revoke-all",
                    kind: "bool",
                    default: "false",
                    usage: "Revoke all active tokens",
                },
                FlagSpec {
                    name: "ttl",
                    kind: "int",
                    default: "86400",
                    usage: "Token time-to-live in seconds",
                },
            ],
        },
        CommandSpec {
            path: "help",
            use_line: "help [command]",
            short: "Help about any command",
            long: "Help provides help for any command in the application.\nSimply type symeraseme help [path to command] for full details.",
            hidden: false,
            args_required: false,
            positionals: &["[command]"],
            flags: &[],
        },
        CommandSpec {
            path: "init-profile",
            use_line: "init-profile",
            short: "Create or update the encrypted identity profile",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "email",
                    kind: "string",
                    default: "",
                    usage: "Email address",
                },
                FlagSpec {
                    name: "full-name",
                    kind: "string",
                    default: "",
                    usage: "Full name",
                },
                FlagSpec {
                    name: "profile",
                    kind: "string",
                    default: "",
                    usage: "Identity profile path",
                },
            ],
        },
        // Post-cutover addition (#1494): not part of the frozen Go surface.
        CommandSpec {
            path: "mail-account",
            use_line: "mail-account",
            short: "Manage the mail account that sends requests",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        // Post-cutover addition (#1494): not part of the frozen Go surface.
        CommandSpec {
            path: "mail-account remove",
            use_line: "remove",
            short: "Remove the stored mail account",
            long: "Remove mail-account.toml and the password it keeps in the OS keyring. Nothing stored is not an error.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        // Post-cutover addition (#1494): not part of the frozen Go surface.
        CommandSpec {
            path: "mail-account set",
            use_line: "set",
            short: "Store the mail account",
            long: "Store the mail account that sends requests in mail-account.toml in the data directory. The password never goes into the file: --password-stdin reads one line into the OS keyring, --password-ref stores a secret reference (symvault://, vault://, env://, keychain://). Without either flag the stored password is kept, which needs an unchanged server and user name. Port 465 uses TLS from the first byte, every other port STARTTLS. While SYMERASEME_SMTP_HOST is set, the SYMERASEME_SMTP_* variables take precedence over this account.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "from",
                    kind: "string",
                    default: "",
                    usage: "sender address (default: the user name)",
                },
                FlagSpec {
                    name: "host",
                    kind: "string",
                    default: "",
                    usage: "SMTP server name",
                },
                FlagSpec {
                    name: "password-ref",
                    kind: "string",
                    default: "",
                    usage: "secret reference that holds the password",
                },
                FlagSpec {
                    name: "password-stdin",
                    kind: "bool",
                    default: "false",
                    usage: "read the password from one line of standard input",
                },
                FlagSpec {
                    name: "port",
                    kind: "int",
                    default: "587",
                    usage: "SMTP server port",
                },
                FlagSpec {
                    name: "username",
                    kind: "string",
                    default: "",
                    usage: "user name for the server",
                },
            ],
        },
        // Post-cutover addition (#1494): not part of the frozen Go surface.
        CommandSpec {
            path: "mail-account show",
            use_line: "show",
            short: "Show the mail account in use",
            long: "Show the settings that sending uses and where the password is kept: the SYMERASEME_SMTP_* variables or the stored account. Reads and prints no password.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        // Post-cutover addition (#1494): not part of the frozen Go surface.
        CommandSpec {
            path: "mail-account test",
            use_line: "test",
            short: "Send a test mail to yourself",
            long: "Send one short mail to your own sender address with the account that sending uses, and report the answer of the server.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "manual-tasks",
            use_line: "manual-tasks",
            short: "manual-tasks commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "manual-tasks cleanup",
            use_line: "cleanup",
            short: "Remove leftover manual task artifacts",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "dry-run",
                kind: "bool",
                default: "false",
                usage: "Preview without deleting",
            }],
        },
        CommandSpec {
            path: "manual-tasks complete",
            use_line: "complete TASK_ID",
            short: "Mark a manual task as done",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["TASK_ID"],
            flags: &[
                FlagSpec {
                    name: "notes",
                    kind: "string",
                    default: "",
                    usage: "Completion notes",
                },
                FlagSpec {
                    name: "task-id",
                    kind: "int",
                    default: "0",
                    usage: "Manual task ID",
                },
            ],
        },
        CommandSpec {
            path: "manual-tasks list",
            use_line: "list",
            short: "List manual fallback tasks",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Filter by request ID",
                },
                FlagSpec {
                    name: "status",
                    kind: "string",
                    default: "",
                    usage: "Filter by task status",
                },
            ],
        },
        // Post-cutover addition (#1375): not part of the frozen Go surface.
        CommandSpec {
            path: "manual-tasks send",
            use_line: "send TASK_ID",
            short: "Send the reminder of a reminder_due task",
            long: "Send the reminder email of a pending reminder_due task as a reply to the original request, then mark the task completed, which records REMINDER_SENT. Needs a mail account (`symeraseme mail-account set`) or SYMERASEME_SMTP_HOST, SYMERASEME_SMTP_USER and SYMERASEME_SMTP_PASSWORD (a symvault:// reference works), and a consent token from `symeraseme grant execute`. Use --dry-run to print the reminder without sending.",
            hidden: false,
            args_required: false,
            positionals: &["TASK_ID"],
            flags: &[
                FlagSpec {
                    name: "consent",
                    kind: "string",
                    default: "",
                    usage: "consent token for sending",
                },
                FlagSpec {
                    name: "consent-file",
                    kind: "string",
                    default: "",
                    usage: "path to consent token file",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "print the reminder without sending",
                },
                FlagSpec {
                    name: "task-id",
                    kind: "int",
                    default: "0",
                    usage: "Manual task ID",
                },
            ],
        },
        CommandSpec {
            path: "manual-tasks show",
            use_line: "show TASK_ID",
            short: "Show manual task details",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["TASK_ID"],
            flags: &[FlagSpec {
                name: "task-id",
                kind: "int",
                default: "0",
                usage: "Manual task ID",
            }],
        },
        CommandSpec {
            path: "mcp",
            use_line: "mcp",
            short: "Run the MCP JSON-RPC interface",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "allow-remote",
                    kind: "bool",
                    default: "false",
                    usage: "allow non-loopback HTTP binds",
                },
                FlagSpec {
                    name: "host",
                    kind: "string",
                    default: "127.0.0.1",
                    usage: "MCP HTTP bind host",
                },
                FlagSpec {
                    name: "port",
                    kind: "int",
                    default: "8000",
                    usage: "MCP HTTP bind port",
                },
                FlagSpec {
                    name: "stdio",
                    kind: "bool",
                    default: "false",
                    usage: "use newline-delimited JSON-RPC on stdin/stdout",
                },
            ],
        },
        CommandSpec {
            path: "migrate",
            use_line: "migrate",
            short: "Migrate a Python-era installation to the current layout",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "backup",
                    kind: "string",
                    default: "",
                    usage: "backup directory (default: <destination>.migration-backup)",
                },
                FlagSpec {
                    name: "binary",
                    kind: "string",
                    default: "",
                    usage: "absolute symeraseme binary path for generated schedules",
                },
                FlagSpec {
                    name: "copy-secrets",
                    kind: "bool",
                    default: "false",
                    usage: "copy secrets through an injected SecretStore (never enabled by default)",
                },
                FlagSpec {
                    name: "destination",
                    kind: "string",
                    default: "",
                    usage: "separate Go destination directory (required)",
                },
                FlagSpec {
                    name: "destination-config",
                    kind: "string",
                    default: "",
                    usage: "optional separate Go config/profile directory",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "report detected items without creating backups or changing files",
                },
                FlagSpec {
                    name: "home",
                    kind: "string",
                    default: "",
                    usage: "synthetic or operator-selected home for native scheduler units",
                },
                FlagSpec {
                    name: "json",
                    kind: "bool",
                    default: "false",
                    usage: "write the migration report as JSON",
                },
                FlagSpec {
                    name: "platform",
                    kind: "string",
                    default: "",
                    usage: "scheduler platform: cron, launchd, or systemd",
                },
                FlagSpec {
                    name: "project-dir",
                    kind: "string",
                    default: "",
                    usage: "project directory for generated schedule wrappers",
                },
                FlagSpec {
                    name: "source",
                    kind: "string",
                    default: "",
                    usage: "Python-era installation data/config directory (required)",
                },
                FlagSpec {
                    name: "source-config",
                    kind: "string",
                    default: "",
                    usage: "optional separate Python config/profile directory",
                },
            ],
        },
        CommandSpec {
            path: "plan",
            use_line: "plan",
            short: "plan commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "plan create",
            use_line: "create",
            short: "Create a removal campaign plan",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "campaign",
                    kind: "string",
                    default: "",
                    usage: "campaign identifier",
                },
                FlagSpec {
                    name: "category",
                    kind: "string",
                    default: "",
                    usage: "category filter",
                },
                // #1392: repeatable; plans exactly the named brokers.
                FlagSpec {
                    name: "broker",
                    kind: "string",
                    default: "",
                    usage: "plan exactly this broker id (repeatable)",
                },
                FlagSpec {
                    name: "include-inactive",
                    kind: "bool",
                    default: "false",
                    usage: "include inactive brokers",
                },
                FlagSpec {
                    name: "jurisdiction",
                    kind: "string",
                    default: "",
                    usage: "jurisdiction filter",
                },
                FlagSpec {
                    name: "law",
                    kind: "string",
                    default: "",
                    usage: "law filter",
                },
                FlagSpec {
                    name: "max",
                    kind: "int",
                    default: "30",
                    usage: "maximum brokers",
                },
                FlagSpec {
                    name: "notes",
                    kind: "string",
                    default: "",
                    usage: "campaign notes",
                },
                FlagSpec {
                    name: "priority",
                    kind: "string",
                    default: "",
                    usage: "priority filter",
                },
                FlagSpec {
                    name: "profile",
                    kind: "string",
                    default: "",
                    usage: "identity profile path",
                },
                FlagSpec {
                    name: "status",
                    kind: "string",
                    default: "active",
                    usage: "broker status filter",
                },
            ],
        },
        // Post-cutover addition (#1297): not part of the frozen Go surface.
        CommandSpec {
            path: "plan delete",
            use_line: "delete",
            short: "Delete a never-sent campaign",
            long: "Delete a campaign whose requests are all still PLANNED, together with its requests and events. Refuses when any request was sent or has replies, drafts, manual tasks or other evidence. Use --dry-run to count the rows without deleting.",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "campaign",
                    kind: "string",
                    default: "",
                    usage: "campaign identifier",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "count the rows without deleting",
                },
            ],
        },
        CommandSpec {
            path: "plan execute",
            use_line: "execute",
            short: "Execute planned requests",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "account",
                    kind: "string",
                    default: "",
                    usage: "email account name",
                },
                FlagSpec {
                    name: "batch-size",
                    kind: "int",
                    default: "5",
                    usage: "maximum requests to execute",
                },
                FlagSpec {
                    name: "campaign",
                    kind: "string",
                    default: "",
                    usage: "campaign identifier",
                },
                FlagSpec {
                    name: "consent",
                    kind: "string",
                    default: "",
                    usage: "consent token for destructive execution",
                },
                FlagSpec {
                    name: "consent-file",
                    kind: "string",
                    default: "",
                    usage: "path to consent token file",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "preview without sending",
                },
            ],
        },
        CommandSpec {
            path: "plan show",
            use_line: "show",
            short: "Show planned requests",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "campaign",
                    kind: "string",
                    default: "",
                    usage: "campaign identifier",
                },
                FlagSpec {
                    name: "status",
                    kind: "string",
                    default: "",
                    usage: "request status filter",
                },
            ],
        },
        CommandSpec {
            path: "plan status",
            use_line: "status",
            short: "Show campaign status",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "plan tick",
            use_line: "tick",
            short: "Run the deadline tick engine",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "dry-run",
                kind: "bool",
                default: "false",
                usage: "do not mutate requests",
            }],
        },
        CommandSpec {
            path: "poll-inbox",
            use_line: "poll-inbox",
            short: "Fetch and match inbox replies",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "campaign-id",
                    kind: "string",
                    default: "",
                    usage: "Filter by campaign",
                },
                FlagSpec {
                    name: "folders",
                    kind: "string",
                    default: "",
                    usage: "IMAP folders to poll (default: ['INBOX']). Deduplicates by Message-ID across folders.",
                },
                FlagSpec {
                    name: "host",
                    kind: "string",
                    default: "imap.gmail.com",
                    usage: "IMAP server hostname",
                },
                FlagSpec {
                    name: "oauth2-access-token",
                    kind: "string",
                    default: "",
                    usage: "IMAP OAuth2 access token or secret reference (never printed)",
                },
                FlagSpec {
                    name: "oauth2-username",
                    kind: "string",
                    default: "",
                    usage: "IMAP OAuth2 username (defaults to --username)",
                },
                FlagSpec {
                    name: "port",
                    kind: "int",
                    default: "993",
                    usage: "IMAP server port",
                },
                FlagSpec {
                    name: "since",
                    kind: "int",
                    default: "14",
                    usage: "Fetch messages from the last N days",
                },
                FlagSpec {
                    name: "since-days",
                    kind: "int",
                    default: "14",
                    usage: "Fetch messages from the last N days",
                },
                FlagSpec {
                    name: "ssl",
                    kind: "bool",
                    default: "true",
                    usage: "Use SSL/TLS connection",
                },
                FlagSpec {
                    name: "username",
                    kind: "string",
                    default: "",
                    usage: "IMAP username (email address)",
                },
            ],
        },
        CommandSpec {
            path: "registry",
            use_line: "registry",
            short: "registry commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "registry list",
            use_line: "list",
            short: "List registry brokers",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "registry validate",
            use_line: "validate",
            short: "Validate the broker registry",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "render-template",
            use_line: "render-template TEMPLATE",
            short: "Render a legal template",
            long: "",
            hidden: false,
            args_required: true,
            positionals: &["TEMPLATE"],
            flags: &[
                FlagSpec {
                    name: "broker-name",
                    kind: "string",
                    default: "",
                    usage: "Name of the data broker",
                },
                FlagSpec {
                    name: "broker-website",
                    kind: "string",
                    default: "",
                    usage: "Broker website URL",
                },
            ],
        },
        CommandSpec {
            path: "requests",
            use_line: "requests",
            short: "requests commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "requests list",
            use_line: "list",
            short: "List removal requests",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "broker-id",
                    kind: "string",
                    default: "",
                    usage: "Filter by broker identifier",
                },
                FlagSpec {
                    name: "campaign-id",
                    kind: "string",
                    default: "",
                    usage: "Filter by campaign identifier",
                },
                FlagSpec {
                    name: "page",
                    kind: "int",
                    default: "1",
                    usage: "1-indexed page number",
                },
                FlagSpec {
                    name: "page-size",
                    kind: "int",
                    default: "100",
                    usage: "Maximum items per page",
                },
                FlagSpec {
                    name: "status",
                    kind: "string",
                    default: "",
                    usage: "Filter by request status",
                },
            ],
        },
        // Post-cutover addition (#1392): not part of the frozen Go surface.
        CommandSpec {
            path: "requests record-sent",
            use_line: "record-sent REQUEST_ID",
            short: "Record a request sent outside EraseMe",
            long: "Append a SENT event to a planned or failed request that was sent by hand, for example from a normal mail client. The request leaves SEND_FAILED, gets the same deadline an EraseMe send records and rejoins the reminder and escalation schedule. Only PLANNED and SEND_FAILED requests are accepted.",
            hidden: false,
            args_required: true,
            positionals: &["REQUEST_ID"],
            flags: &[
                FlagSpec {
                    name: "message-id",
                    kind: "string",
                    default: "",
                    usage: "Message-ID of the sent message",
                },
                FlagSpec {
                    name: "to",
                    kind: "string",
                    default: "",
                    usage: "recipient address the request was sent to",
                },
            ],
        },
        CommandSpec {
            path: "review",
            use_line: "review FILE",
            short: "Redact personal data in a file",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["FILE"],
            flags: &[FlagSpec {
                name: "path",
                kind: "string",
                default: "",
                usage: "The path to the file to redact",
            }],
        },
        CommandSpec {
            path: "run-web-form",
            use_line: "run-web-form BROKER_ID",
            short: "Preview or queue a broker's manual form opt-out",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &["BROKER_ID"],
            flags: &[
                FlagSpec {
                    name: "broker-id",
                    kind: "string",
                    default: "",
                    usage: "Broker identifier",
                },
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "Preview without running",
                },
                FlagSpec {
                    name: "headed",
                    kind: "bool",
                    default: "false",
                    usage: "Run browser in headed mode (visible)",
                },
                FlagSpec {
                    name: "request-id",
                    kind: "int",
                    default: "0",
                    usage: "Optional removal request ID for manual task linking",
                },
                FlagSpec {
                    name: "screenshot-dir",
                    kind: "string",
                    default: "",
                    usage: "Directory for screenshots",
                },
            ],
        },
        CommandSpec {
            path: "schedule",
            use_line: "schedule",
            short: "schedule commands",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "schedule install",
            use_line: "install",
            short: "Install the scheduler units",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "dry-run",
                    kind: "bool",
                    default: "false",
                    usage: "Preview without installing",
                },
                FlagSpec {
                    name: "replace-legacy",
                    kind: "bool",
                    default: "false",
                    usage: "Replace detected legacy scheduler units instead of refusing",
                },
                FlagSpec {
                    name: "platform",
                    kind: "string",
                    default: "",
                    usage: "Target platform (auto-detected if omitted)",
                },
                FlagSpec {
                    name: "tick-hour",
                    kind: "int",
                    default: "10",
                    usage: "Hour to run tick engine",
                },
                FlagSpec {
                    name: "tick-minute",
                    kind: "int",
                    default: "0",
                    usage: "Minute to run tick engine",
                },
            ],
        },
        CommandSpec {
            path: "schedule status",
            use_line: "status",
            short: "Show scheduler installation status",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "platform",
                kind: "string",
                default: "",
                usage: "Target platform (auto-detected if omitted)",
            }],
        },
        CommandSpec {
            path: "schedule uninstall",
            use_line: "uninstall",
            short: "Remove the scheduler units",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "platform",
                kind: "string",
                default: "",
                usage: "Target platform (auto-detected if omitted)",
            }],
        },
        CommandSpec {
            path: "serve",
            use_line: "serve",
            short: "Run the MCP JSON-RPC interface",
            long: "",
            hidden: true,
            args_required: false,
            positionals: &[],
            flags: &[
                FlagSpec {
                    name: "allow-remote",
                    kind: "bool",
                    default: "false",
                    usage: "allow non-loopback HTTP binds",
                },
                FlagSpec {
                    name: "host",
                    kind: "string",
                    default: "127.0.0.1",
                    usage: "MCP HTTP bind host",
                },
                FlagSpec {
                    name: "port",
                    kind: "int",
                    default: "8000",
                    usage: "MCP HTTP bind port",
                },
                FlagSpec {
                    name: "stdio",
                    kind: "bool",
                    default: "false",
                    usage: "use newline-delimited JSON-RPC on stdin/stdout",
                },
            ],
        },
        CommandSpec {
            path: "show-profile",
            use_line: "show-profile",
            short: "Show the encrypted identity profile",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[],
        },
        CommandSpec {
            path: "status",
            use_line: "status",
            short: "Show campaign status",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "campaign",
                kind: "string",
                default: "",
                usage: "Campaign identifier",
            }],
        },
        CommandSpec {
            path: "tick",
            use_line: "tick",
            short: "Run the deadline tick engine",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "dry-run",
                kind: "bool",
                default: "false",
                usage: "do not mutate requests",
            }],
        },
        CommandSpec {
            path: "version",
            use_line: "version",
            short: "Show the installed Symaira EraseMe version",
            long: "",
            hidden: false,
            args_required: false,
            positionals: &[],
            flags: &[FlagSpec {
                name: "json",
                kind: "bool",
                default: "false",
                usage: "print the versionkit handshake payload (JSON)",
            }],
        },
    ];
    specs.extend(extra_specs());
    specs.sort_by_key(|spec| spec.path);
    specs
}

const FOOTPRINT_HELP: &str = "Build a local digital footprint inventory from profiles, breach alerts, locations and activities. Public username and registration checks are opt-in and use curated HTTPS definitions; no language model is called unless a local summary is explicitly requested.";

macro_rules! flag {
    ($name:literal, $kind:literal, $default:literal, $usage:literal) => {
        FlagSpec {
            name: $name,
            kind: $kind,
            default: $default,
            usage: $usage,
        }
    };
}

macro_rules! json_flag {
    () => {
        flag!("json", "bool", "false", "print JSON output")
    };
}

macro_rules! command {
    ($path:literal, $use_line:literal, $short:literal, $long:expr, $positionals:expr, $flags:expr) => {
        CommandSpec {
            path: $path,
            use_line: $use_line,
            short: $short,
            long: $long,
            hidden: false,
            args_required: false,
            positionals: $positionals,
            flags: $flags,
        }
    };
}

fn extra_specs() -> Vec<CommandSpec> {
    vec![
        command!(
            "footprint",
            "footprint",
            "Local digital footprint commands",
            FOOTPRINT_HELP,
            &[],
            &[]
        ),
        command!(
            "footprint overview",
            "overview",
            "Show the redacted footprint overview",
            "Return the local footprint score, summary, top risks, profiles, timeline, locations and plan. The overview is always redacted and never calls a language model.",
            &[],
            &[json_flag!()]
        ),
        command!(
            "footprint profiles",
            "profiles",
            "footprint profile commands",
            "Manage explicitly recorded footprint profiles. Profiles are local review results, not automatic online discovery.",
            &[],
            &[]
        ),
        command!(
            "footprint profiles list",
            "list",
            "List footprint profiles",
            "",
            &[],
            &[
                flag!("state", "string", "", "filter by profile state"),
                flag!(
                    "include-dismissed",
                    "bool",
                    "false",
                    "include dismissed profiles"
                ),
                flag!("detail", "bool", "false", "include full profile detail"),
                json_flag!(),
            ]
        ),
        command!(
            "footprint profiles add",
            "add [PLATFORM] [USERNAME]",
            "Add a footprint profile",
            "Record a profile explicitly entered or confirmed by the user. Optional flags include --category, --source, --state, --url, --id, --public-name, --public-photo-url, --display-name, --public-profile-url, location coordinates, and JSON activity entries.",
            &["PLATFORM", "USERNAME"],
            &[
                flag!("platform", "string", "", "profile platform"),
                flag!("category", "string", "", "profile category"),
                flag!("username", "string", "", "profile username"),
                flag!("url", "string", "", "profile URL"),
                flag!("source", "string", "user", "profile source"),
                flag!("state", "string", "likely_account", "profile state"),
                flag!("id", "string", "", "stable profile id"),
                flag!("public-name", "string", "", "public display name"),
                flag!("public-photo-url", "string", "", "public photo URL"),
                flag!("display-name", "string", "", "display name"),
                flag!("public-profile-url", "string", "", "public profile URL"),
                flag!("latitude", "string", "", "location latitude"),
                flag!("longitude", "string", "", "location longitude"),
                flag!("precision", "string", "city", "location precision"),
                flag!("label", "string", "", "location label"),
                flag!("location-json", "string", "", "location JSON object"),
                flag!(
                    "activity-json",
                    "string",
                    "",
                    "JSON array of profile activities"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "footprint profiles confirm",
            "confirm PROFILE_ID",
            "Confirm a footprint profile",
            "",
            &["PROFILE_ID"],
            &[flag!("id", "string", "", "profile id"), json_flag!()]
        ),
        command!(
            "footprint profiles dismiss",
            "dismiss PROFILE_ID",
            "Dismiss a footprint profile",
            "",
            &["PROFILE_ID"],
            &[flag!("id", "string", "", "profile id"), json_flag!()]
        ),
        command!(
            "footprint timeline",
            "timeline",
            "List footprint timeline events",
            "",
            &[],
            &[
                flag!("type", "string", "", "filter by timeline event type"),
                json_flag!(),
            ]
        ),
        command!(
            "footprint score",
            "score",
            "Score the local footprint inventory",
            "Score local profiles and monitoring alerts. The summary is deterministic by default; --summary enables the optional local-only summary model and still falls back to the template on failure.",
            &[],
            &[
                flag!(
                    "summary",
                    "bool",
                    "false",
                    "allow the opt-in local summary model"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "footprint plan",
            "plan",
            "Build the local footprint action plan",
            "",
            &[],
            &[
                flag!(
                    "create-tasks",
                    "bool",
                    "false",
                    "create local manual plan tasks"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "footprint report",
            "report",
            "Generate the offline footprint report",
            "Generate the self-contained HTML report with every section and no secret values. --redact masks email addresses and usernames. --output writes the HTML to a local file.",
            &[],
            &[
                flag!(
                    "output",
                    "string",
                    "",
                    "write the HTML report to a local file"
                ),
                flag!(
                    "redact",
                    "bool",
                    "false",
                    "mask email addresses and usernames"
                ),
                flag!(
                    "summary",
                    "bool",
                    "false",
                    "allow the opt-in local summary model"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "footprint scan",
            "footprint scan (--usernames <names> | --registrations)",
            "Discover public profiles or registered accounts",
            "Explicitly check the supplied usernames against the curated public HTTPS site definitions, or with --registrations check whether your enabled monitored email addresses are registered at a few curated services. Requires --confirm for every live scan; --dry-run performs no requests and writes nothing. Hits enter the local inventory as unconfirmed public_check or registration_check profiles.",
            &[],
            &[
                flag!(
                    "usernames",
                    "string",
                    "",
                    "comma-separated public usernames to check"
                ),
                flag!(
                    "registrations",
                    "bool",
                    "false",
                    "send your enabled monitored email addresses to the curated services and record registered accounts"
                ),
                flag!(
                    "confirm",
                    "bool",
                    "false",
                    "confirm the live public HTTPS lookups"
                ),
                flag!(
                    "dry-run",
                    "bool",
                    "false",
                    "list checks without any network request or write"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "footprint import",
            "import",
            "footprint import commands",
            "Import footprint data through the core importer.",
            &[],
            &[]
        ),
        command!(
            "footprint import google-takeout",
            "google-takeout PATH",
            "Import profiles from a Google Takeout export",
            "Import a Google Takeout export from the given local path. The path is passed to the core import action without parsing in the CLI.",
            &["PATH"],
            &[
                flag!("path", "string", "", "Google Takeout export path"),
                json_flag!()
            ]
        ),
        command!(
            "monitor",
            "monitor",
            "Local monitoring commands",
            "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If the optional SYMERASEME_HIBP_KEY_REF API key reference is configured, the complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after they are enabled. Phone numbers, payment cards and credentials are not looked up by this channel.\n\nMonitoring is off by default. Enabling requires a separate --confirm acknowledgement.",
            &[],
            &[]
        ),
        command!(
            "monitor assets",
            "assets",
            "monitor asset commands",
            "",
            &[],
            &[]
        ),
        command!(
            "monitor assets list",
            "list",
            "List monitored email addresses and usernames",
            "",
            &[],
            &[json_flag!()]
        ),
        command!(
            "monitor assets add",
            "add [EMAIL_OR_USERNAME]",
            "Add a monitored email address or username",
            "",
            &["EMAIL_OR_USERNAME"],
            &[
                flag!("value", "string", "", "email address or username"),
                flag!("kind", "string", "email", "asset kind: email or username"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor assets remove",
            "remove ASSET_ID",
            "Remove a monitored asset",
            "",
            &["ASSET_ID"],
            &[
                flag!("id", "string", "", "asset id"),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor assets enable",
            "enable ASSET_ID",
            "Enable breach lookups for one asset",
            "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If the optional SYMERASEME_HIBP_KEY_REF API key reference is configured, the complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after they are enabled. Phone numbers, payment cards and credentials are not looked up by this channel.\n\nEnabling one asset sends only that complete address after an explicit --confirm acknowledgement.",
            &["ASSET_ID"],
            &[
                flag!("id", "string", "", "asset id or address"),
                flag!(
                    "confirm",
                    "bool",
                    "false",
                    "confirm the privacy notice for this address"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "monitor assets disable",
            "disable ASSET_ID",
            "Disable breach lookups for one asset",
            "",
            &["ASSET_ID"],
            &[
                flag!("id", "string", "", "asset id or address"),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor assets set-primary",
            "set-primary ASSET_ID",
            "Set the primary email asset",
            "",
            &["ASSET_ID"],
            &[
                flag!("id", "string", "", "asset id or address"),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor settings",
            "settings",
            "Update monitoring channel and schedule settings",
            "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If the optional SYMERASEME_HIBP_KEY_REF API key reference is configured, the complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after they are enabled. Phone numbers, payment cards and credentials are not looked up by this channel.\n\nEvery update requires --confirm. Use --enabled true|false for breach lookups, and --email-notifications, --mac-notifications or --monthly to toggle local notification channels and the monthly footprint re-scan.",
            &[],
            &[
                flag!(
                    "enabled",
                    "true|false",
                    "false",
                    "enable or disable monitoring lookups"
                ),
                flag!(
                    "email-notifications",
                    "true|false",
                    "false",
                    "enable email notifications"
                ),
                flag!(
                    "mac-notifications",
                    "true|false",
                    "false",
                    "enable local macOS notifications"
                ),
                flag!(
                    "monthly",
                    "true|false",
                    "false",
                    "enable the monthly footprint re-scan"
                ),
                flag!(
                    "confirm",
                    "bool",
                    "false",
                    "confirm the settings and privacy notice"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "monitor check",
            "check",
            "Run planned breach lookups or a dry run",
            "Privacy notice: enabling monitoring sends each enabled email address to XposedOrNot (https://xposedornot.com/api_doc) for breach lookups. If the optional SYMERASEME_HIBP_KEY_REF API key reference is configured, the complete addresses are also sent to Have I Been Pwned. Individual addresses are only sent after they are enabled. Phone numbers, payment cards and credentials are not looked up by this channel.\n\n--dry-run lists the planned checks without any lookup or notification delivery. A live check needs the execute consent token when an email notification is pending.",
            &[],
            &[
                flag!(
                    "dry-run",
                    "bool",
                    "false",
                    "list planned checks without lookups"
                ),
                flag!(
                    "scheduled",
                    "bool",
                    "false",
                    "apply the daily scheduled interval"
                ),
                flag!("consent", "string", "", "execute consent token"),
                flag!(
                    "consent-file",
                    "string",
                    "",
                    "file containing an execute consent token"
                ),
                json_flag!(),
            ]
        ),
        command!(
            "monitor alerts",
            "alerts",
            "monitor alert commands",
            "",
            &[],
            &[]
        ),
        command!(
            "monitor alerts list",
            "list",
            "List monitoring alerts",
            "",
            &[],
            &[
                flag!(
                    "state",
                    "string",
                    "",
                    "filter by state: unresolved or resolved"
                ),
                flag!("sort", "string", "date", "sort order: date or risk"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor alerts show",
            "show ALERT_ID",
            "Show one monitoring alert with steps and history",
            "",
            &["ALERT_ID"],
            &[flag!("id", "string", "", "alert id"), json_flag!()]
        ),
        command!(
            "monitor alerts resolve",
            "resolve ALERT_ID",
            "Resolve a monitoring alert",
            "",
            &["ALERT_ID"],
            &[
                flag!("id", "string", "", "alert id"),
                flag!("note", "string", "", "resolution note"),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor alerts reopen",
            "reopen ALERT_ID",
            "Reopen a resolved monitoring alert",
            "",
            &["ALERT_ID"],
            &[
                flag!("id", "string", "", "alert id"),
                flag!("note", "string", "", "reopen note"),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
        command!(
            "monitor alerts fix",
            "fix ALERT_ID",
            "Show alert guidance or create local fix tasks",
            "Without --create-tasks the alert guidance is shown without writing tasks. With --create-tasks the guidance steps become local privacy-review manual tasks.",
            &["ALERT_ID"],
            &[
                flag!("id", "string", "", "alert id"),
                flag!(
                    "create-tasks",
                    "bool",
                    "false",
                    "create local manual tasks from the steps"
                ),
                flag!("confirm", "bool", "false", "explicitly confirm the change"),
                json_flag!(),
            ]
        ),
    ]
}

pub fn find<'a>(specs: &'a [CommandSpec], path: &[&str]) -> Option<&'a CommandSpec> {
    let key = path.join(" ");
    specs.iter().find(|spec| spec.path == key)
}

pub fn children<'a>(specs: &'a [CommandSpec], path: &[&str]) -> Vec<&'a CommandSpec> {
    let prefix = path.join(" ");
    let depth = path.len() + 1;
    specs
        .iter()
        .filter(|spec| {
            let parts: Vec<&str> = spec.path.split_whitespace().collect();
            parts.len() == depth
                && (prefix.is_empty() || spec.path.starts_with(&(prefix.clone() + " ")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::all;

    /// #1303: every command and subcommand of the surface has a one-line
    /// description, so `--help` never lists a bare command name.
    #[test]
    fn every_command_has_a_description() {
        let missing = all()
            .iter()
            .filter(|spec| spec.short.trim().is_empty())
            .map(|spec| spec.path)
            .collect::<Vec<_>>();
        assert!(
            missing.is_empty(),
            "commands without a description: {missing:?}"
        );
        for spec in all() {
            assert!(
                !spec.short.contains('\n') && !spec.short.ends_with('.'),
                "{:?}: the description is one line without a trailing period",
                spec.path
            );
        }
    }
}
