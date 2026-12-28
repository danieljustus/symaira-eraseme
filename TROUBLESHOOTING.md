# Troubleshooting Symaira EraseMe

## Binary not found

Install the static CLI from the Symaira Homebrew tap or download the archive
for the current operating system and architecture from the GitHub release:

```bash
brew tap danieljustus/tap
brew install symeraseme
symeraseme version
```

For a source build of the current Rust-only candidate, run `make build` from
the repository root. It copies the Rust binary to `./symeraseme`, including
when `CARGO_TARGET_DIR` selects an external build directory. Published
Rust-only binaries are available in the
[`v0.14.0` canary prerelease](https://github.com/danieljustus/symaira-eraseme/releases/tag/v0.14.0);
check [GitHub releases](https://github.com/danieljustus/symaira-eraseme/releases)
for published versions and channels rather than inferring them from source changes.

## MCP server cannot start

The supported server command is `symeraseme mcp`. It binds to loopback on port
8000 by default and writes its authentication token below the configured data
directory.

```bash
symeraseme mcp --host 127.0.0.1 --port 8000
symeraseme mcp --stdio
```

Non-loopback HTTP binds require an explicit `--allow-remote`. A `401` response
means the client did not send the token; a connection refusal means the server
is not listening. Keep the token file private and never paste it into logs or
issue reports.

## Identity and data directory

Initialize the encrypted profile before planning a campaign:

```bash
symeraseme init-profile
symeraseme show-profile --output json
```

The Rust source-tree candidate defaults to
`~/.local/share/symeraseme/symeraseme.db`. `SYMERASEME_DATA_DIR` is optional and
overrides the base data directory when you need an isolated or non-default
location. Database encryption is configurable with `SYMERASEME_ENCRYPT_DB`;
credentials should be referenced through the canonical `symvault://` form or a
platform secure store.

## Identity master key and the OS keyring

On macOS, the CLI/MCP stores and reads the identity master key in the Keychain
under service `symeraseme` and account `identity-master-key`. Items written by
older Go-era installations at the same coordinates are decoded automatically;
macOS may ask once to allow the CLI to access that existing item.

Release builds of the macOS CLI are signed with the Developer ID and the
identifier `symeraseme`, the same identity as the backend inside the app.
Choose **Always Allow** once when macOS asks after the first signed release;
later upgrades keep that permission. Releases up to 0.20.0 were ad-hoc signed,
so each upgrade asked again (#1381).

A run that cannot answer the prompt sets `SYMERASEME_HEADLESS=1` (the scheduler
wrappers do). It then waits at most 10 seconds for the Keychain and fails with
`identity: keychain access was not granted` instead of hanging. Run any command
that reads the profile once interactively, or set
`SYMERASEME_IDENTITY_MASTER_KEY` for that run.

The same message appears when you refuse the prompt or the Keychain is locked.
Your key is still there: run the command again and allow the access. Do not
initialize a new profile, because its new key cannot open an encrypted database.

On Linux, the keyring uses the Secret Service. Without a running Secret Service,
set `SYMERASEME_IDENTITY_MASTER_KEY` (a hex master key) or
`SYMVAULT_PASSPHRASE` before initializing a profile. Explicit initialization
fails closed rather than creating a profile whose key cannot be persisted.

## Migrating an older installation

The migration command is explicit and dry-run first:

```bash
symeraseme migrate \
  --source /path/to/old-state \
  --destination /path/to/rust-state \
  --source-config /path/to/old-config \
  --destination-config /path/to/rust-config \
  --dry-run
```

The source is never deleted. A complete backup is created before writes, and
`.migration-state.json` allows an interrupted migration to resume. Keep the
backup until the new CLI has been exercised successfully.

## Web forms and manual tasks

The current Rust CLI/MCP path has no browser executor. `run-web-form` with
`--dry-run` previews the registry form; a non-dry run without an injected
executor creates a durable `manual_tasks` entry with `reason=dynamic_form`. It
does not open a browser, submit the form, or report success. `auto-confirm`
also creates a linked manual task when no executor is injected; no confirmation
link is clicked.

```bash
symeraseme run-web-form <broker-id> --dry-run
symeraseme run-web-form <broker-id>
symeraseme manual-tasks list
symeraseme manual-tasks show <task-id>
symeraseme manual-tasks complete <task-id> --notes "Completed manually"
```

Mark a task complete only after the user has performed and confirmed the manual
action. Do not submit a real opt-out while debugging unless the user explicitly
asked for that action and the target data is appropriate for the operation.

## Email and triage

Inbox polling requires an IMAP account and a platform-appropriate credential.
Use a dry-run or isolated account while configuring it:

```bash
symeraseme poll-inbox --host imap.example.com --port 993 --username <address>
symeraseme classify-reply <request-id>
symeraseme generate-rebuttal <request-id>
```

LLM-backed classification and rebuttal use the Rust provider layer. Configure a
provider only when using those features: `anthropic` requires
`ANTHROPIC_API_KEY`, `openai` requires `OPENAI_API_KEY`, Ollama can use
`OLLAMA_HOST`, and `openai-compatible` requires `SYMERASEME_LLM_BASE_URL`. The
`agent` provider uses its configured local agent backend. These are not global
CLI prerequisites; keep provider credentials out of issues and logs.

## Scheduler

Generate files first, inspect them, then install only after review:

```bash
symeraseme generate-scheduler --platform launchd --output-dir ./schedules
symeraseme schedule install --platform launchd
symeraseme schedule status --platform launchd
```

`schedule install` installs only the daily `tick`, with its wrapper under
`<data_dir>/schedules`, and removes `poll`/`rescan` units of earlier releases
(#1374). See `skills/daily-tick.md` for adding a polling job.

On macOS the job writes `com.symeraseme.tick.log` and `com.symeraseme.tick.err`
into the same directory, readable only for you. Units installed by v0.27.0 or
earlier keep logging to `/tmp`, readable for every local account, until you run
`symeraseme schedule install` again (units of the Python version also need
`--replace-legacy`). Delete `/tmp/com.symeraseme.tick.*` after that.

The scheduler supports cron, launchd, and systemd. Activation can affect future
outbound actions; use `--dry-run` wherever available and preserve generated
files for diagnosis.

## macOS GUI and DMG

The GUI requires a full Xcode installation, not Command Line Tools alone. For a
local DMG from the current source-tree candidate, the package version in
`Cargo.toml` is `0.28.0`. A Rust-only canary DMG is published in the
[`v0.14.0` prerelease](https://github.com/danieljustus/symaira-eraseme/releases/tag/v0.14.0).
To produce a local build instead, run from the repository root with full Xcode:

```bash
./app/SymairaEraseMe/build.sh
VERSION=0.28.0 ./scripts/package-dmg.sh
```

The current candidate app bundle contains `Symaira EraseMe.app/Contents/MacOS/symeraseme`.
A local build may be ad-hoc signed. The published `v0.14.0` canary DMG completed
Developer ID signing, notarization, stapling and attestation in the release
workflow; an ad-hoc local DMG is not Gatekeeper-ready. Canary publication does
not complete stable or Go-retirement technical acceptance. The maintainer
authorized source retirement and waived only the seven-day post-stable
observation period on 2026-10-12.

## Windows

Windows is not a supported target (see [#1274](https://github.com/danieljustus/symaira-eraseme/issues/1274)).
The Windows-only source branches were removed in
[#1276](https://github.com/danieljustus/symaira-eraseme/issues/1276); the source
tree builds and is tested on macOS arm64 and Linux only. Frozen Go observations
retain their source-provenance checks, and normal builds and tests need no Go.

## Reporting a problem

Include the command, operating system, CLI version, and a redacted error. Do
not include profile files, token files, API keys, email contents, or personal
identity data. Security vulnerabilities belong in the repository's private
security reporting channel.
