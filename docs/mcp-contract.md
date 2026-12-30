# MCP Tool Surface Contract

**Status:** pinned · **Tools:** 26 · **Scope:** milestone v1.0.0 (Go port)

This document freezes the MCP tool surface used by the SwiftUI app and records
the Go-port baseline for milestone v1.0.0. It is a historical interface
contract, not a statement that the Go server is the current product runtime.
The current source-tree implementation is Rust; Go remains only as a development
oracle for conformance checks. The Rust-only package layout was introduced in the
[`v0.14.0` canary prerelease](https://github.com/danieljustus/symaira-eraseme/releases/tag/v0.14.0).
The current source version is 0.29.0; see [GitHub releases](https://github.com/danieljustus/symaira-eraseme/releases)
for published versions and channels. The historical `v0.13.0` prerelease remains
dual-backend and unchanged; `v0.12.1` is the last Go-only stable release. Canary publication does not complete
stable acceptance, seven-day post-stable observation or separate Go-source
retirement approval. The pre-cutover implementation is preserved at the `python-final` tag for
historical comparison. Nothing here is invented — every schema is extracted
from and verified against the committed contract.

## 1. Transport and protocol

- Server: **HTTP JSON-RPC 2.0** on `symeraseme mcp` (default port 8000,
  loopback only unless `--allow-remote`).
- Endpoints:
  - `tools/list` → the exact 26-tool definition set from `internal/mcp/tools.json`
    (fixture frozen in
    `tests/fixtures/mcp-contract/tools.list.json`)
  - `tools/call` with `{"name": "<tool>", "arguments": {...}}`
  - legacy bare method `redact_file` (same redaction, returns plain text
    instead of the MCP content envelope)
- JSON-RPC error codes used by the server: `-32700` parse error, `-32600`
  invalid request, `-32601` method not found, `-32602` invalid params /
  missing argument / file-not-found (redaction), `-32603` internal error,
  `-32000` forbidden origin / unauthorized (HTTP status 401/403).
- **Error sanitisation contract:** database internals (sqlite text such as
  `no such table`, `database is locked`, `sqlite3.`) never reach the client.
  `sanitize_client_error` replaces them with
  `"Database not ready — start the server again"`. The Go server must
  implement the same list.

## 2. Response envelope

Every successful `tools/call` returns:

```json
{
  "jsonrpc": "2.0",
  "result": {
    "content": [{ "type": "text", "text": "<CliResult JSON>" }]
  },
  "id": 1
}
```

`<CliResult JSON>` (from `CliResult.to_json()`) has the shape:

```json
{
  "success": true,
  "message": "human readable summary",
  "...data fields": "...spread into the top level"
}
```

Rules:
- `success: true` + `message` + data fields spread at top level.
- `success: false` → `error` string instead of `message`, data fields still
  spread.
- Non-CliResult handler returns are JSON-dumped with `default=str` into the
  same content envelope.

## 3. Tool catalogue (26)

Required parameters are marked `*`.

[MAINTAINED: `internal/mcp/tools.json` plus Go contract tests]

### `redact_file`

Reads a file, runs PII redaction on it, and returns the redacted content.

Required: `['path']`

Parameters:
    - * `path` (string): The path to the file to redact

### `plan_create`

Create a removal campaign plan selecting brokers by jurisdiction and law.

Required: `['campaign_id']`

Parameters:
    - * `campaign_id` (string): Campaign identifier
    -   `jurisdiction` (string): Filter by jurisdiction (e.g. GDPR, CCPA)
    -   `law` (string): Filter by specific law
    -   `priority` (string): Filter by priority level
    -   `category` (string): Filter by broker category (e.g. people-search, marketing)
    -   `max_brokers` (integer): Maximum number of brokers to include
    -   `status` (enum=['active', 'deprecated', 'merged', 'out-of-business']): Broker lifecycle status filter (defaults to active)
    -   `include_inactive` (boolean): Include deprecated, merged, and out-of-business brokers

### `plan_show`

Show the current removal campaign plan.

Required: `—`

Parameters:
    -   `campaign_id` (string): Campaign identifier
    -   `status` (string): Filter by request status

### `execute`

Execute a removal campaign by sending opt-out requests in batches.

Required: `['campaign_id']`

Parameters:
    - * `campaign_id` (string): Campaign identifier
    -   `account` (string): Email account name (himalaya backend)
    -   `batch_size` (integer): Number of requests per batch
    -   `dry_run` (boolean): Preview actions without sending
    -   `backend` (enum=['smtp', 'himalaya']): Email backend to use
    -   `concurrent` (boolean): Use concurrent execution
    -   `workers` (integer): Number of concurrent workers
    -   `consent_token` (string): Consent token value for destructive operations
    -   `consent_file` (string): Path to consent token file

### `poll_inbox`

Poll IMAP inbox for broker replies and match them to removal requests.

Required: `['host', 'port', 'username', 'since_days', 'ssl']`

Parameters:
    - * `host` (string): IMAP server hostname
    - * `port` (integer): IMAP server port
    - * `username` (string): IMAP username (email address)
    -   `oauth2_access_token` (string): OAuth2 access token. A secret reference is refused; stored credentials come from the IMAP_* variables of the server and are used only with IMAP_HOST
    -   `oauth2_username` (string): OAuth2 username (defaults to the IMAP username)
    - * `since_days` (integer): Fetch messages from the last N days
    - * `ssl` (boolean): Use SSL/TLS connection
    -   `campaign_id` (string): Filter by campaign
    -   `folders` (array): IMAP folders to poll (default: ['INBOX']). Deduplicates by Message-ID across folders.

Implementation details:
- **Adapter**: Production adapter is the Rust IMAP client in `email/imap` over TLS 1.2+. It reads at most the first 64 KiB of a mail's headers and of its text.
- **Authentication**: Supports standard IMAP LOGIN as well as SASL XOAUTH2. Passwords and access tokens are resolved safely and never emitted in logs or error strings. Without a user name, or without a password and token, the poll stops before it connects and names what is missing.
- **Agent limits**: Over MCP the caller names the server, and a mail it read may have told it which one. A secret reference in an argument is therefore refused, and the configured `IMAP_PASSWORD` or `IMAP_OAUTH2_ACCESS_TOKEN` is used only when host and port match `IMAP_HOST` (default `imap.gmail.com`) and `IMAP_PORT` (default 993) of the server. The `poll-inbox` command has no such limit.
- **Persistent HWM**: High-water marks and `UIDVALIDITY` state are persisted per login name, host and folder in the `imap_state` SQLite table in `symeraseme.db`. UIDVALIDITY changes trigger a cold re-scan. One poll reads the oldest 50 mails after the mark (`IMAP_MAX_MESSAGES`), the next poll continues there. `since_days` bounds only the first poll of a folder, which has no mark yet. A mark of the Go version, which knew only the host, is continued by the first login that polls there.
- **Config Precedence**: Command flags > MCP tool arguments > Environment variables (`IMAP_HOST`, `IMAP_PORT`, `IMAP_USERNAME`, `IMAP_PASSWORD`, `IMAP_OAUTH2_USERNAME`, `IMAP_OAUTH2_ACCESS_TOKEN`, `IMAP_SSL`, `IMAP_FOLDER`, `IMAP_SINCE_DAYS`) > Built-in defaults. The `poll-inbox` CLI exposes `--oauth2-access-token` and `--oauth2-username`; when both credentials are present, XOAUTH2 takes precedence over IMAP LOGIN.
- **Deduplication**: When polling multiple folders, replies are deduplicated across folders by RFC 5322 `Message-ID`.
- **Matching & Storage**: Mail is correlated against active removal requests and `SENT` events in SQLite. Replies are persisted to `inbox_replies` as readable text: the decoded plain-text part, or the HTML part reduced to text and links, at most 10,000 bytes. Mail that matches no request is reported but not stored. `campaign_id` narrows the reported matches, while replies to other campaigns are stored all the same.

### `classify_reply`

Classify a broker reply using LLM (e.g. confirmation, rejection, info request).

Required: `['request_id']`

Parameters:
    - * `request_id` (integer): Removal request ID
    -   `provider` (string): LLM provider override
    -   `model` (string): LLM model override
    -   `save` (boolean): Save classification to database

### `generate_rebuttal`

Generate a jurisdiction-aware rebuttal for a broker rejection.

Required: `['request_id']`

Parameters:
    - * `request_id` (integer): Removal request ID
    -   `provider` (string): LLM provider override
    -   `model` (string): LLM model override
    -   `save` (boolean): Save rebuttal event to database

### `generate_dashboard`

Generate an HTML dashboard with campaign analytics.

Required: `—`

Parameters:
    -   `output` (string): Path of a new file that ends in .html, .json or .csv
    -   `auto_open` (boolean): Open dashboard in browser after generation
    -   `auto_refresh` (integer): Auto-refresh interval in seconds (0 = disabled)

### `generate_report`

Generate a campaign report in HTML, JSON, or CSV format.

Required: `—`

Parameters:
    -   `campaign_id` (string): Campaign identifier
    -   `format` (enum=['html', 'json', 'csv']): Report format
    -   `output` (string): Path of a new file that ends in .html, .json or .csv
    -   `all_campaigns` (boolean): Include all campaigns

### `manual_tasks_list`

List manual fallback tasks for forms that could not be automated.

Required: `—`

Parameters:
    -   `status` (string): Filter by task status
    -   `request_id` (integer): Filter by request ID

### `manual_tasks_show`

Show details of a specific manual task.

Required: `['task_id']`

Parameters:
    - * `task_id` (integer): Manual task ID

### `manual_tasks_complete`

Mark a manual task as completed.

Required: `['task_id']`

Parameters:
    - * `task_id` (integer): Manual task ID
    -   `notes` (string): Completion notes

Completing a task that `tick` queued (reason `reminder_due` or
`dpa_escalation_due`) also records `REMINDER_SENT` or `DPA_COMPLAINT_DRAFTED`
with source `user`, as long as the request is still `AWAITING_USER_ACTION`
(#1362). Otherwise only the `NOTE_ADDED` event is written.

### `manual_tasks_send`

Send the reminder of a pending `reminder_due` task by email as a reply to the
original request, then complete the task (#1375).

Required: `['task_id']`

Parameters:
    - * `task_id` (integer): Manual task ID
    -   `dry_run` (boolean): Return the reminder without sending
    -   `consent_token` (string): Consent token value for destructive operations
    -   `consent_file` (string): Path to consent token file

The reminder goes to the recipient of the request's first `SENT` event, with
`In-Reply-To` and `References` set to its Message-ID, rendered from
`registry/laws/gdpr-reminder.{de,en}.md.j2` by the request's locale. A dry run
returns `to`, `subject`, `body`, `in_reply_to` and `reminder_number` without
writing. A live run needs an SMTP sender and the same consent as `execute`.
The sender is read on every call: while `SYMERASEME_SMTP_HOST` is set, the
variables (`_HOST`, `_PORT`, `_USER`, `_PASSWORD` as literal or secret
reference, `_FROM`, `_TLS`) decide alone, otherwise `mail-account.toml` in the
data directory does (`symeraseme mail-account set`). The two are never mixed,
and no MCP tool reads or changes the account. `execute` uses the same sender; the single-use token is checked only after the
sender, the identity profile and the task proved usable. On success the task is
completed with `REMINDER_SENT` (`count`, `days_since_sent`, `message_id`,
`to`, source `user`) and the result adds `sent: true` and `message_id`. The
call fails without sending when the task is not a pending `reminder_due` task,
the request left `AWAITING_USER_ACTION` (a broker reply arrived), the request
is not an email request, or no `SENT` email is recorded. A failed send records
nothing.

### `manual_tasks_cleanup`

Remove old screenshot and HTML snapshot files from manual tasks.

Required: `—`

Parameters:
    -   `dry_run` (boolean): Preview without deleting

### `generate_scheduler`

Generate cron, launchd, or systemd scheduler configurations.

Required: `—`

Parameters:
    -   `platform` (enum=['cron', 'launchd', 'systemd']): Target platform (auto-detected if omitted)
    -   `output_dir` (string): Output directory for config files; existing files are not replaced
    -   `tick_hour` (integer): Hour to run tick engine
    -   `tick_minute` (integer): Minute to run tick engine
    -   `poll_hours` (string): Comma-separated hours for inbox polling
    -   `project_dir` (string): Project directory path (only with dry_run)
    -   `symeraseme_bin` (string): Path to symeraseme binary (only with dry_run)
    -   `venv_activate` (string): Virtualenv activate script path (only with dry_run)
    -   `dry_run` (boolean): Preview without writing files

### `schedule_install`

Generate and install scheduler configurations.

Required: `—`

Parameters:
    -   `platform` (enum=['cron', 'launchd', 'systemd']): Target platform (auto-detected if omitted)
    -   `tick_hour` (integer): Hour to run tick engine
    -   `tick_minute` (integer): Minute to run tick engine
    -   `dry_run` (boolean): Preview without installing

### `schedule_uninstall`

Get instructions for uninstalling scheduler configurations.

Required: `—`

Parameters:
    -   `platform` (enum=['cron', 'launchd', 'systemd']): Target platform (auto-detected if omitted)

### `schedule_status`

Check status of installed scheduler services.

Required: `—`

Parameters:
    -   `platform` (enum=['cron', 'launchd', 'systemd']): Target platform (auto-detected if omitted)

### `validate`

Validate broker registry YAML files against the JSON Schema and Pydantic model.

Required: `—`

Parameters:
    -   `registry_dir` (string): Path to registry directory

### `run_web_form`

Run a broker web-form opt-out preview or create an explicit durable manual task
when no browser executor is injected. This tool never claims a non-dry success
without an executor.

Required: `['broker_id']`

Parameters:
    - * `broker_id` (string): Broker identifier
    -   `request_id` (integer): Optional removal request ID used to link the durable manual fallback task
    -   `headed` (boolean): Run browser in headed mode (visible)
    -   `screenshot_dir` (string): Directory for screenshots
    -   `dry_run` (boolean): Preview without running

### `auto_confirm`

Auto-click confirmation links when an executor is injected; otherwise create a
linked durable manual-confirmation task without claiming a click. Only HTTPS
links on the fixed broker-domain allowlist are eligible; sender headers never
expand that allowlist.

Required: `['request_id']`

Parameters:
    - * `request_id` (integer): Removal request ID
    -   `headed` (boolean): Run browser in headed mode
    -   `screenshot_dir` (string): Directory for screenshots
    -   `dry_run` (boolean): Preview without clicking

### `get_dashboard_data`

Return aggregated dashboard data: campaigns, request status counts (totals and `by_status`, also per campaign), broker status, and recent events. Compact by default: the 20 brokers needing the most attention and no per-campaign request lists (post-cutover change #1296, recorded in `docs/rust-port-contract-matrix.md`; the frozen Go baseline took no parameters).

Required: `—`

Parameters:
    -   `limit` (integer, default 20): Most brokers in `broker_status`, chosen by overdue then pending then total requests; `0` lists every broker. Negative values are rejected.
    -   `summary_only` (boolean, default false): Return only totals, `by_status` and campaign counters: no `broker_status`, `recent_events` or `requests`
    -   `include_requests` (boolean, default false): Include every request under its campaign (can be very large)

### `list_requests`

Return paginated removal requests with optional filters.

Required: `—`

Parameters:
    -   `campaign_id` (string): Filter by campaign identifier
    -   `status` (string): Filter by request status
    -   `broker_id` (string): Filter by broker identifier
    -   `page` (integer): 1-indexed page number
    -   `page_size` (integer): Maximum items per page

Result: `{"page", "page_size", "requests", "total"}`; `requests` is `null` on an empty page and `total` counts every request matching all given filters, including `broker_id` (post-cutover change #1315, recorded in `docs/rust-port-contract-matrix.md`; Go ignored `broker_id` in the total).

### `get_events`

Return the event history for a removal request.

Required: `['request_id']`

Parameters:
    - * `request_id` (integer): Removal request ID
    -   `after_event_id` (integer): Only return events with ID greater than this

### `list_brokers`

Return filtered brokers from the registry.

Required: `—`

Parameters:
    -   `jurisdiction` (string): Filter by jurisdiction (e.g. GDPR, CCPA)
    -   `law` (string): Filter by specific law
    -   `priority` (string): Filter by priority level
    -   `category` (string): Filter by broker category
    -   `include_disabled` (boolean): Include disabled brokers
    -   `status` (enum=['active', 'deprecated', 'merged', 'out-of-business']): Broker lifecycle status filter (defaults to active)
    -   `include_inactive` (boolean): Include deprecated, merged, and out-of-business brokers
    -   `limit` (integer): Maximum brokers per page (1..500, default 50)
    -   `cursor` (string): Opaque continuation cursor from `next_cursor`; clients pass it back unchanged
    -   `detail` (enum=['summary', 'full']): `summary` (default) returns only `id`, `name`, `category`, `priority`, `status`; `full` returns complete broker records

Result: `{"brokers", "count", "filters", "schema_version", "total", "next_cursor", "detail"}`. `count` is the number of brokers in this page, `total` is the number matching the filters, and `next_cursor` is `null` on the last page. The registry order is stable, so a cursor obtained with one filter set can be applied to the same filters again. Compact JSON is kept (no TOON). This bounded default is a post-cutover change (#1342, recorded in `docs/rust-port-contract-matrix.md`). The CLI `brokers list` command keeps its frozen full-registry JSON; `brokers show <id>` is the existing per-broker lookup, so no new MCP lookup tool was added.

### `get_calendar`

Return upcoming deadlines and tick actions for the next N weeks.

Required: `—`

Parameters:
    -   `weeks` (integer): Number of weeks to look ahead
    -   `campaign_id` (string): Filter by campaign identifier

### `grant`

Issue, revoke, or list consent tokens for destructive operations.

Required: `—`

Parameters:
    -   `command` (string): Command to grant consent for
    -   `ttl` (integer): Token time-to-live in seconds
    -   `revoke` (string): Token value to revoke
    -   `revoke_all` (boolean): Revoke all active tokens
    -   `list_tokens` (boolean): List all active tokens
    -   `dry_run` (boolean): Preview without issuing or revoking

## 4. Golden fixtures

Directory `tests/fixtures/mcp-contract/`:

- `tools.list.json` — frozen `tools/list` result (exact `internal/mcp/tools.json`).
- `requests/<tool>.request.json` — one valid `tools/call` request per tool,
  maintained as committed contract fixtures.

The Go server's conformance run (milestone v1.0.0) validates that its own
tools/list output equals `tools.list.json` and that every fixture request is
accepted with a well-formed envelope.

## 5. CLI vocabulary decisions (settled before the port)

The MCP tool names (snake_case) and the CLI command names (kebab-case) are
two views over the same operations. Decisions made for v1.0.0:

| MCP tool | CLI command today | Decision |
|---|---|---|
| `plan_create` | `plan create` | keep |
| `plan_show` | `plan show` | keep |
| `execute` | `campaign` group | keep; CLI alias `execute` optional |
| `poll_inbox` | `poll-inbox` | keep |
| `classify_reply` | `classify-reply` | keep |
| `generate_rebuttal` | `generate-rebuttal` | keep |
| `generate_dashboard` | `generate-dashboard` | keep |
| `generate_report` | `generate-report` | keep |
| `generate_scheduler` | `generate-scheduler` | keep |
| `schedule_install` | `schedule install` | keep |
| `schedule_uninstall` | `schedule uninstall` | keep |
| `schedule_status` | `schedule status` | keep |
| `validate` | `registry validate` | keep |
| `run_web_form` | `run-web-form` | keep |
| `auto_confirm` | `auto-confirm` | keep |
| `manual_tasks_list/show/complete/cleanup` | `manual-tasks list/show/complete/cleanup` | keep |
| `get_dashboard_data` | `dashboard` | keep |
| `list_requests` | `requests list` | keep |
| `get_events` | `events show` | keep |
| `list_brokers` | `brokers list` | keep |
| `get_calendar` | `calendar` | keep |
| `grant` | `grant` | keep |
| `redact_file` | `review` / `--interactive` | keep both |
| (server) | `serve --host --port` | **rename to `mcp` at v1.0.0** |

### The one rename: `serve` → `mcp`

- **Decision:** the Go CLI ships `symeraseme mcp` as the server command;
  `symeraseme serve` is retained only as a hidden deprecated alias during the
  cutover.
- **Reason:** `serve` is ambiguous (HTTP server for what?); `mcp` names the
  protocol contractually. The Swift app launches the bundled Go binary with
  `mcp` through `ServerManager`.
- **Transition:** the v1.0.0 Go CLI may keep `serve` as a deprecated alias
  printing a redirect notice for one minor release.

### Accidental shapes noted (fix at v1.0.0 boundary)

- `poll_inbox` requires `host`/`port`/`username`/`ssl` inline — the Go
  server accepts inline params, environment variables (`IMAP_*`), or default values
  (with CLI flags > arguments > env vars > defaults precedence).
- `execute`'s `consent_token`/`consent_file` pair is the destructive-op
  consent mechanism; the Go server keeps both, never prompting from the
  MCP layer (tool calls are non-interactive by design).
- `grant`'s `dry_run` overlaps with `list_tokens` — keep both; they are
  cheap and already shipped.

## 6. Drift protection

The Go contract tests verify the fixture requests and the pinned 26-tool surface:

- `tools.json` is the source for the catalogued tool definitions;
- every fixture request validates against its tool's input contract;
- the tool surface is pinned at 26 names.

Any intended surface change requires updating the committed request fixtures
and the Go contract tests. Schema changes without fixture/test updates fail CI.

## 7. Post-cutover monitoring and footprint surface (#1448–#1461)

The historical 26-tool Go catalogue and `tests/fixtures/mcp-contract/tools.list.json`
stay frozen and byte-identical. The current Rust server appends eight additive
tools to its served `tools/list` after the historical entries:

- `monitor_assets_list {}` → `{assets, settings, monitoring, notifications}`.
  Assets are `{id, kind, value, source, primary, enabled, unresolved, last_checked?}`,
  settings are `{enabled, email_notifications, mac_notifications, monthly}`,
  monitoring is `{enabled, unresolved, resolved, by_kind:{email, username},
  last_checked?}`, notifications are `{id, kind}`. Read-only.
- `monitor_assets_update {action: add|remove|enable|disable|set-primary|settings|ack,
  id?, value?, kind?, enabled?, email_notifications?, mac_notifications?, monthly?,
  confirm:true}` → same shape as `monitor_assets_list`. Every write requires
  explicit `confirm:true` from an explicit local user action. Before the user
  enables the monitoring master switch, the confirmation must explain that each
  monitored email address is sent in full to XposedOrNot for a breach check and
  to Have I Been Pwned (HIBP) when separately configured in the CLI. `ack`
  acknowledges one delivered local notification by id.
- `monitor_alerts_list {state?: unresolved|resolved, sort?: risk|date}` →
  `{alerts, unresolved, resolved}`. `sort` defaults to risk then discovery date;
  `date` sorts newest discovery first. Read-only.
- `monitor_alerts_show {id}` → one `Alert` with audit `history`; read-only.
- `monitor_alerts_update {action: resolve|reopen|create_tasks, id, note?, confirm:true}`
  → the updated `Alert` directly. Every write requires explicit `confirm:true`.
  `create_tasks` is idempotent and turns remediation steps into durable tasks.
- `footprint_overview {}` → `{score, level, summary, top_risks, profiles,
  activity, timeline, locations, plan, report_html}`. The HTML export is
  redacted and offline.
- `footprint_profiles_list {}` → `{profiles}` in the compact inventory shape.
- `footprint_timeline {type?}` → `{timeline}` filtered by `data_leak`,
  `account_activity`, `profile_update`, `location_activity` or `other`.

Response shapes use Unix seconds (`i64`) and snake_case keys. `Alert` is
`{id, asset_id, address, breach, domain, breach_date, classes, password_risk,
records, description, sources, risk, state (unresolved|resolved),
discovered_at, resolved_at?, steps:[{id, text, done}], ready_to_resolve}`;
the `state` field is `unresolved` or `resolved`.

Privacy and read-only guarantees:

- No MCP tool performs a breach lookup or any other account/network discovery.
  `symeraseme monitor check` is an explicit CLI command only; it sends each
  enabled email address in full to XposedOrNot (and HIBP only when separately
  configured in the CLI) and requires the user's opt-in before its first
  network request. It performs no lookup for disabled assets.
- Read-only monitoring/footprint tools project an in-memory copy of the
  existing store and actual identity profile addresses. They never initialize
  or seed `monitor_*`/`footprint_*` tables, and they never persist projection
  writes, including initialization and breach seeding. `get_dashboard_data`
  adds the optional `monitoring` object only to an explicit non-compact
  response (`limit:0`, `include_requests:true` or `include_monitoring:true`,
  never `summary_only:true`); the compact default response stays byte-stable
  for historical comparisons. The native app requests it explicitly for the
  dashboard monitoring card.
- Footprint reads force `summary:false`; no MCP read triggers a local or remote
  model summary. No new outbound-lookup MCP tool exists.
- Errors carry no raw secrets or credential values; handler and store failures
  fail closed through the normal sanitized error envelope.

The `tools/list` count is therefore 35 (27 historical served entries plus 8
additive monitoring/footprint tools).