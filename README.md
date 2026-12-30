# Symaira EraseMe

> **Accepted product direction — implementation pending:** EraseMe remains an independent privacy product. Browse/Operate becoming optional Brain modules and credential UI moving to Brain must not introduce a mandatory Brain dependency into privacy workflows. See [PB-2026-09-09](docs/product-boundaries.md).

[![CI](https://img.shields.io/github/actions/workflow/status/danieljustus/symaira-eraseme/ci.yml?branch=main&label=CI&logo=github)](https://github.com/danieljustus/symaira-eraseme/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/danieljustus/symaira-eraseme?label=Release&logo=github)](https://github.com/danieljustus/symaira-eraseme/releases)
[![License](https://img.shields.io/github/license/danieljustus/symaira-eraseme?label=License)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.101.0-orange)](https://www.rust-lang.org)
[![Swift](https://img.shields.io/badge/swift-6.4%2B-F05138)](https://swift.org)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/danieljustus/symaira-eraseme/badge)](https://scorecard.dev/viewer/?uri=github.com/danieljustus/symaira-eraseme)
[![Downloads](https://img.shields.io/github/downloads/danieljustus/symaira-eraseme/total)](https://github.com/danieljustus/symaira-eraseme/releases)
[![Dependency status](https://deps.rs/repo/github/danieljustus/symaira-eraseme/status.svg)](https://deps.rs/repo/github/danieljustus/symaira-eraseme)
[![codecov](https://codecov.io/gh/danieljustus/symaira-eraseme/graph/badge.svg)](https://codecov.io/gh/danieljustus/symaira-eraseme)

![Symaira EraseMe social preview](docs/assets/social-preview.png)

Symaira EraseMe helps you exercise your GDPR/CCPA right to erasure against
data brokers. It is a local-first Rust CLI with a native SwiftUI macOS app and
an authenticated MCP JSON-RPC interface.

**Current source tree:** Rust-only CLI and native SwiftUI macOS app, version 0.28.0.
The 0.15 line is the first without Go sources and supports macOS on Apple Silicon
and Linux (amd64/arm64) only; 0.15.1 patched the bundled SQLite
(RUSTSEC-2026-0459), 0.16.0 added `plan delete` and a compact
`get_dashboard_data` default, 0.17.0 improved read-only CLI output, command
help and secret-provider timeout cleanup, 0.17.1 patched dependency
advisories and macOS app server shutdown, 0.18.0 stored the identity master
key in the real platform keyring, paged `list_brokers` and showed failed sends
on the dashboard, 0.19.0 runs Claude Code without tools, retires the Hermes
and Copilot agent backends and no longer re-plans brokers already in a
campaign, 0.19.1 makes the daily `tick` apply its deadline transitions and
queue due reminders and DPA complaints as manual tasks, 0.20.0 sends due
reminders by email with `manual-tasks send`, 0.21.0 sends the request
letter itself from `plan execute` and turns bounced requests into manual
tasks, 0.22.0 escalates requests a broker never acknowledges, and 0.23.0
plans named brokers and records requests sent by hand. The
Rust-only package
layout
was introduced in the
[`v0.14.0` canary prerelease](https://github.com/danieljustus/symaira-eraseme/releases/tag/v0.14.0).
The historical `v0.13.0` prerelease remains dual-backend, and `v0.12.1` is the
last Go-only stable release. Check [GitHub releases](https://github.com/danieljustus/symaira-eraseme/releases)
for published versions and channels. The maintainer waived the seven-day
post-stable observation period and authorized Go-source retirement on 2026-10-12.
The Go implementation and module files are removed from this source tree;
frozen Go observations and their immutable source history remain for conformance.
CUT-004/CUT-005 technical acceptance and release gates are not waived.

**Status:** Beta. Core planning, event tracking, deadline handling, registry
validation, inbox triage, reports, and the MCP/CLI contracts are implemented.
Some broker-specific web flows still require manual review.

## Features

- Curated registry of more than 1,200 data brokers with jurisdiction and law metadata.
- Event-sourced SQLite storage with projections and an audit trail.
- CLI commands for profile setup, planning, execution, inbox polling, triage,
  rebuttals, scheduling, reports, and manual fallback tasks.
- Explicit web-form previews and durable manual fallback tasks; browser execution
  is an injected boundary and is not a compile-time dependency.
- Shared Rust LLM provider layer for reply classification and rebuttal generation.
- Local MCP HTTP JSON-RPC server with 35 catalogued tools and Bearer-token auth.
- Due reminders sent by email over SMTP (`manual-tasks send`), threaded to the
  original request and gated by a consent token.
- Opt-in breach monitoring (`monitor assets`, `monitor settings`, `monitor check`,
  `monitor alerts`): enabled profile or added addresses are checked through
  XposedOrNot and optional user-keyed HIBP, with alerts, remediation tasks and
  persisted notification settings. MCP tools never perform a lookup or write
  without explicit confirmation.
- Offline digital footprint (`footprint overview|profiles|timeline|score|plan|report`)
  with deterministic scoring, an action plan, a redacted HTML report, monthly
  re-check settings and local import of published Google Maps reviews from a
  Takeout export. An opt-in public username scan (`footprint scan --usernames
  <name> --confirm`) checks eight curated sites over HTTPS and stores hits as
  unconfirmed profiles. `footprint scan --registrations --confirm` asks four
  curated services whether your enabled monitored addresses are registered
  there. No login or session-cookie lookup.
- AES-256-GCM encrypted identity profile, standard Fernet encrypted database at rest, and explicit destructive-operation consent.
- Native SwiftUI dashboard, breach alerts, monitored assets, monitoring settings
  and footprint page for macOS, including opt-in local notifications. A new user
  enters name and email address in the app and creates the first campaign from the
  dashboard. Rust-only release DMGs bundle the Rust CLI/MCP server.

## Platform support

Product scope is Apple (macOS on Apple Silicon, iOS) plus Web. The current
implementation ships the macOS app and CLI; this scope does not claim an
existing iOS app or Web client. Linux remains supported for CLI/server use and CI.

| Platform | Current support |
| --- | --- |
| macOS arm64 (Apple Silicon) | Native app, CLI, PR parity and release gates |
| Linux amd64 / arm64 | CLI/server, native CI and release archives |
| iOS / Web | In product scope; no installable client shipped here |
| Windows, including ARM64 | Unsupported; no native CI or new release artifacts |
| macOS Intel | Unsupported; no native CI or new release artifacts |

Historical release assets and frozen platform observations stay immutable.
Windows-only source, native test harnesses and PowerShell helpers have been
removed ([#1276](https://github.com/danieljustus/symaira-eraseme/issues/1276));
frozen Windows captures under `tests/fixtures/go-frozen/` stay as read-only
historical evidence. See [#1274](https://github.com/danieljustus/symaira-eraseme/issues/1274).

## Install

### macOS Apple Silicon and Linux

```bash
brew tap danieljustus/tap
brew install symeraseme
symeraseme version
```

### Release archives

Download the macOS arm64 or Linux amd64/arm64 archive for your chosen version from
[GitHub releases](https://github.com/danieljustus/symaira-eraseme/releases).
Rust-only archives contain only the Rust CLI; no Go rollback binary
or legacy backend selector is distributed. The historical `v0.13.0` prerelease
is dual-backend and its assets must remain unchanged; `v0.12.1` is the last
Go-only stable release. Canary builds reach Homebrew only after stable promotion and the
release gates pass.

### macOS GUI

```bash
brew install --cask danieljustus/tap/symeraseme-app
```

Or download the versioned macOS DMG of a published Rust-only version from
[GitHub releases](https://github.com/danieljustus/symaira-eraseme/releases).
It bundles only the Rust CLI/MCP server. The release workflow requires Developer
ID signing, notarization, stapling and attestation before publication. Local builds may be ad-hoc signed
and are not equivalent to that published artifact. Historical `v0.13.0` assets
remain unchanged.

### Migration from the pre-cutover installation

The last pre-cutover implementation is preserved at the annotated Git tag
`python-final`. Existing installations should migrate their local data before
removing the old runtime:

```bash
symeraseme migrate \
  --source /path/to/old-state \
  --destination /path/to/rust-state \
  --dry-run
```

The migration is explicit, creates a backup before writing, never deletes the
source, and can resume from `.migration-state.json`. See
[TROUBLESHOOTING.md](TROUBLESHOOTING.md) for the full rollback procedure.

## Quick start

```bash
# Create an encrypted local identity profile; asks for your name and email address
symeraseme init-profile

# Inspect the embedded broker registry
symeraseme registry validate
symeraseme brokers list --law GDPR

# Plan, review, and dry-run a campaign
symeraseme plan create --campaign initial --max 5
symeraseme plan create --campaign named --broker acxiom-us --broker redfin-us
symeraseme plan show --campaign initial
symeraseme plan execute --campaign initial --dry-run

# Set up your own mail account once, then send, five requests per run
symeraseme mail-account set --host smtp.example.com --username you@example.com --password-stdin
symeraseme mail-account test
symeraseme plan execute --campaign initial --consent "$(symeraseme grant execute)"

# Sent a request by hand from your mail client? Record it so its deadline runs
symeraseme requests record-sent 7 --to privacy@example.com --message-id '<id@mail>'

# Created a campaign by mistake? Delete it while nothing was sent
symeraseme plan delete --campaign initial --dry-run

# Track deadlines and view reports
symeraseme tick --dry-run
symeraseme generate-report --all-campaigns --output report.html

# Local footprint data; nothing is fetched online
symeraseme footprint overview --json
symeraseme footprint import google-takeout ~/Takeout.zip

# Opt-in: list, then ask which services know your enabled addresses
symeraseme footprint scan --registrations --dry-run
symeraseme footprint scan --registrations --confirm
```

Destructive execution requires explicit consent. Review the plan first and use
`symeraseme grant execute --ttl 3600` for a short-lived automation token.

### Mail account

Requests leave from your own mail account. Set it up in the macOS app
(Settings, Mail Account) or with `symeraseme mail-account set`. The settings are
kept in `mail-account.toml` in the data directory, readable only by you. The
file never holds the password:

- `--password-stdin` reads one line and puts it into the OS keyring. On a
  terminal the typed password is visible. The keyring entry belongs to the
  server and the user name, so a file changed to another server finds no
  password.
- `--password-ref` stores a secret reference (`symvault://`, `vault://`,
  `env://`, `keychain://`).

Port 465 uses TLS from the first byte, every other port STARTTLS. Many
providers require an app password. `mail-account show` prints the settings in
use, `test` sends a mail to your own address and `remove` deletes the account
and the stored password. No MCP tool can read or change the account.

For servers and scripts the variables still work. While
`SYMERASEME_SMTP_HOST` is set, they decide alone and the file is ignored:

```bash
export SYMERASEME_SMTP_HOST=smtp.example.com
export SYMERASEME_SMTP_USER=you@example.com
export SYMERASEME_SMTP_PASSWORD=symvault://email/smtp-password
```

Breach monitoring is off by default. `symeraseme monitor settings --enabled true`
first prints the complete privacy notice and requires a second call with
`--confirm`: each enabled email address is then sent in full to XposedOrNot for
breach lookups, and to Have I Been Pwned only when
`SYMERASEME_HIBP_KEY_REF` names your own API-key secret reference. Phone numbers,
cards, credentials and disabled assets are never looked up. `monitor check
--dry-run` lists planned checks without a network request or write; only an
enabled master switch and enabled addresses allow lookups. See
[Breach sources](docs/breach-sources.md) and [Footprint](docs/footprint.md).

## MCP server

Start the local authenticated HTTP server:

```bash
symeraseme mcp
# Default: http://127.0.0.1:8000
```

Use `--host` and `--port` to change the loopback endpoint. Non-loopback binds
require `--allow-remote`. Use `--stdio` when an MCP client needs
newline-delimited JSON-RPC over standard streams.

The token is generated on startup and written with restrictive permissions to
the configured data directory (`mcp_token`). Send it on every HTTP request as:

```text
Authorization: Bearer <token>
```

Never put the token in source control, issue reports, shell history, or logs.
The complete transport and tool contract lives in
[docs/mcp-contract.md](docs/mcp-contract.md).

## Configuration and secrets

The event store defaults to `~/.local/share/symeraseme/symeraseme.db`; it never
falls back to a temporary directory in production. Configuration precedence is
built-in defaults, `~/.config/symeraseme/config.toml` (or
`$XDG_CONFIG_HOME/symeraseme/config.toml`), then environment variables.
`SYMERASEME_DATA_DIR` selects the base data directory, `SYMERASEME_DB_DIR`
overrides only the database directory, and `SYMERASEME_ENCRYPT_DB` accepts
`1|true|yes|on` or `0|false|no|off`. Invalid values fail closed. When encryption
is enabled, the SQLite file is written as a standard Fernet envelope and
decrypted only into a private temporary directory during use; switching modes is
atomic. An encrypted database stays encrypted until the setting is explicitly
false, so a process without the variable, such as the daily job, does not
decrypt it.

A `.symeraseme.toml` in the working directory can override `config.toml` for one
project. It is read only with `SYMERASEME_PROJECT_CONFIG=true`, so a file in
somebody else's checkout can neither move your database nor switch its
encryption off.

Credentials should be referenced through the canonical `symvault://` form or a
platform secure store; resolved values are never logged. Provider-specific
configuration is consumed by the shared Rust LLM provider layer.

Monitoring settings (`enabled`, `email_notifications`, `mac_notifications`,
`monthly`) are persisted in the local store with
`symeraseme monitor settings --enabled true|false --email-notifications true|false
--mac-notifications true|false --monthly true|false --confirm`. The optional
HIBP key reference comes from `SYMERASEME_HIBP_KEY_REF` (a secret reference, never
a literal key). Monitoring email delivery uses the same mail account and
outgoing-mail consent rules. `SYMERASEME_FOOTPRINT_SUMMARY=1` lets a model word
the footprint summary from redacted figures. It is off by default and falls back
to the deterministic template. `ollama`, the default, runs on this machine;
`agent` starts a program on this machine that sends the redacted figures to its
own model provider. Other providers are rejected.

## Development

Requirements: Rust 1.101.0 (pinned in `rust-toolchain.toml`). The Rust build,
test suite and frozen-observation checks do not require Go. A full Xcode
installation is required for the macOS GUI.

```bash
# Prepare immutable producer history once, before the first test run
python3 scripts/prepare-frozen-history.py --fetch

# Rust CLI and frozen-observation conformance suite
make build-rust
make rust-gate
make parity

# Additional Rust acceptance gates (require cargo-llvm-cov and pinned Miri)
make coverage
make miri

# macOS app
make app-test
./app/SymairaEraseMe/build.sh

# Local development packaging example only; not a release-version claim
VERSION=0.28.0 ./scripts/package-dmg.sh
```

Use a full-history clone. Even then, squash merges and deleted feature branches
can leave pinned producer commits outside ordinary branch/tag history. The
explicit preparation above fetches only missing immutable producer objects;
it does not change the checkout, fixtures or recorded source identities.
Subsequent replay is offline with respect to that history. Without `--fetch`,
the preparation command only checks availability and fails if an object is missing.

`make parity` replays recorded Go observations through Rust without a Go
executable. Keep the frozen observations and their source-provenance checks
intact. `make build`, `make test`, `make lint`, `make vet` and `make fmt-check`
now run Rust tooling. `make coverage` enforces 80% project line coverage and
90% aggregate critical-code line coverage. `make miri` runs the pinned Rust
interpreter contract; it is not a substitute for native concurrency tests.
The old live-oracle Make targets are retired. Native platform, security and
release-artifact gates remain separate from the local `make rust-gate`.

### Registry contributions

Add a verified YAML broker entry under `registry/brokers/`, then run:

```bash
make build-rust
./build/rust/debug/symeraseme-rust registry validate
```

Do not fabricate endpoints or include personal data. The registry is embedded
in the Rust CLI and is not rewritten by normal CLI operation.

### Project layout

```text
crates/                 Rust CLI, core, and engine
rust-tests/parity/      Conformance suite and frozen Go observations
registry/               Broker/law/schema source data
skills/                 Agent skill bundle and workflow documentation
app/SymairaEraseMe/      SwiftUI macOS client
scripts/                 Build, packaging, and verification tools
```

## Releases

Tags matching `v*` trigger [.github/workflows/release.yml](.github/workflows/release.yml):

1. The Rust prerelease workflow builds natively on macOS arm64 and Linux
   amd64/arm64, packages three static Rust CLI archives, and verifies the
   archives, `checksums.txt` and the per-archive CycloneDX SBOMs.
2. The staging job attests build provenance for the three archives and creates
   a draft prerelease, then reads every asset back without publishing it.
3. The macOS job builds the SwiftUI app with the Rust CLI/MCP server and uploads
   the versioned DMG to that draft. It is signed, notarized, stapled and attested.
4. The final job signs the completed `checksums.txt` with a keyless cosign
   signature (`symeraseme_<version>_checksums.txt.sig` and `.pem`, identity
   `release.yml` at the tag). The macOS app's in-app updater (Settings ▸
   Updates) verifies that signature with the `cosign` CLI and the DMG's
   SHA-256 before it installs a new version; a Homebrew-managed copy is
   pointed to `brew upgrade` instead.
5. After all assets and attestations are complete, the final job verifies both
   checksum manifests, publishes the canary and requires GitHub to report it as
   immutable. Enable the repository's **Immutable releases** setting before
   pushing a new tag. Published releases can no longer accept asset changes.
6. When an immutable canary is promoted to stable after its acceptance checks,
   the Homebrew publisher downloads the exact release archives, verifies their
   checksums, and updates `Formula/symeraseme.rb` and `Casks/symeraseme-app.rb`
   in `danieljustus/homebrew-tap` with one pull request.

Previously published `v0.13.0` dual-backend prerelease assets remain unchanged;
`v0.12.1` is the last Go-only stable release. The `v0.14.0` canary introduced
the Rust-only package layout; version 0.14.1 added identity/consent safety fixes
and complete-asset immutable publication; version 0.15.0 removes the Go sources
and the Windows and macOS Intel targets; version 0.15.1 patches the bundled
SQLite; version 0.16.0 adds `plan delete`, the compact dashboard data and
app server supervision fixes; version 0.17.0 improves CLI readability and help,
and cleans up timed-out secret-provider subprocesses; version 0.17.1 patches
the quinn and url dependency advisories, refuses the filesystem root as MCP
file-read workspace and stops the server with the macOS app; version 0.18.0
stores the identity master key in the macOS Keychain or Linux Secret Service
instead of an in-memory store, pages `list_brokers`, shows failed sends on the
dashboard and builds against CoreKit v0.28.0; version 0.19.0 runs Claude Code
without tools for the `agent` provider, retires the Hermes and Copilot agent
backends, redacts the identity profile in reply triage and skips brokers that a
repeated plan already covers; version 0.19.1 makes a non-dry `tick` record
deadline and re-scan transitions and queue due reminders and DPA complaints as
manual tasks; version 0.20.0 sends due reminders over SMTP as replies to the
original request and stops daily catch-up reminders; version 0.21.0 renders
and sends the request letter from `plan execute`, queues a manual task for a
bounced request and installs only a runnable daily `tick` schedule; version
0.22.0 marks a request overdue when the broker ignores a reminder past the
deadline and finds the identity profile when only `SYMERASEME_DATA_DIR` is
set; version 0.23.0 plans exactly the brokers named with `plan create
--broker`, records a request sent outside EraseMe with `requests record-sent`
and links web-form tasks to the broker's open request. Canary
publication alone
does not complete stable acceptance or Go-retirement technical gates. The
maintainer's
2026-10-12 decision separately authorizes source retirement and waives only
the seven-day observation period. The historical `python-final` tag remains
available for migration and recovery.

## Documentation

- [Security policy](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Troubleshooting](TROUBLESHOOTING.md)
- [MCP contract](docs/mcp-contract.md)
- [Breach sources](docs/breach-sources.md)
- [Footprint](docs/footprint.md)
- [Event-store contract](docs/event-store.md)
- [Registry contract](docs/registry-contract.md)
- [Historical Python test classification](docs/go-test-port-classification.md)
- [Agent skill bundle](skills/SKILL.md)

## License

Apache-2.0 — see [LICENSE](LICENSE).
