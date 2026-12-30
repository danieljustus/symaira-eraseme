# Digital Footprint Module

**Scope:** issues #1459, #1460, #1461, #1462, #1463, #1466 and #1467. Inventory,
score, plan, report and monthly comparison run locally. Public username
discovery and the registration check are explicit opt-in HTTPS actions; Google
account lookups, login and automated model calls are not performed.

## Google Maps import

Run `symeraseme footprint import google-takeout <path>` on your own local
Takeout ZIP, its extracted parent folder or the extracted `Reviews.json`.
Only `Takeout/Maps (your places)/Reviews.json` is selected in a ZIP or folder.
ZIP import streams the member through `/usr/bin/unzip` without extracting it;
if unavailable or the folder is localized, pass `Reviews.json` directly.
The reviews file is limited to 16 MiB. No Google login or network call is used.

The [source export](https://github.com/Vasavi-Gajji/google_maps_takeout/tree/4ba69cf273f6b818cc474e687fe8159e73f2b038/takeout-20260827T122155Z-1-001)
is distinct from that repository's synthetic fixture. The local fixture retains
one feature's structure and field types with all personal values replaced.
Only published reviews or ratings with a dated GeoJSON point are accepted.
Saved places, drafts, unknown property layouts and missing or zero-pair
coordinates are skipped. The importer keeps a location and timestamp, not
review text, street addresses or the original URL. Repeating an import skips
known contributions. The profile uses the same database encryption as the
rest of the inventory. Reports can include exact coordinates even when
usernames and email addresses are masked. Keep both report and archive private.

## Public username scan (#1460)

`symeraseme footprint scan --usernames <name[,name...]> --confirm` checks the
supplied public usernames against the curated HTTPS definitions in
`crates/symeraseme-core/src/footprint/sites.yaml`. Without `--confirm`, a live
scan fails before opening the store or sending any request. `--dry-run --json`
lists the usernames and sites and performs neither requests nor writes.
Usernames are restricted to letters, digits, `.`, `_` and `-`; no login,
password-reset or registration endpoint is used. At most four site probes run
concurrently and each site has an 8-second timeout. Every hit is stored as a
`likely_account` with `source: public_check`; it remains unconfirmed until
`footprint profiles confirm` and an existing profile is never overwritten.

The eight curated sites are GitHub, Codeberg, Gitea, Hugging Face, Docker Hub,
Mastodon, DEV.to and Keybase. The definitions and existence rules are a
reduced, categorised subset adapted from
[Sherlock](https://github.com/sherlock-project/sherlock), MIT-licensed. The
recorded hit/miss responses in
`crates/symeraseme-core/tests/fixtures/footprint/site-responses.json` were
captured once from the corresponding public HTTPS endpoints with the claimed
usernames from the source data and a nonexistent control username. A site's
"not found" answer is a `miss`. Redirects, blocks and server errors are
`unknown`, because they say nothing about the account. Tests replay
those responses through a fake transport and make no network requests. The
original MIT licence is preserved in `SHERLOCK-LICENSE.txt`; attribution and
source commit are recorded in `sites.yaml` and the fixture.

## Registration check (#1467)

`symeraseme footprint scan --registrations --confirm` asks a few curated
services whether your own email addresses are registered there. It sends the
complete address, so it is off by default, never part of `tick` or the monthly
re-check, and every run needs `--confirm`. Without it the command names the
services, sends nothing and does not open the store; `--dry-run --json` lists
them as well. Only monitored email addresses that are **enabled**
(`monitor assets enable`) are sent.

| Service | Endpoint | Side-effect review (2026-12-22) |
|---|---|---|
| Mozilla account | `POST api.accounts.firefox.com/v1/account/status` | Documented lookup, returns only `exists` |
| WordPress.com | `GET public-api.wordpress.com/rest/v1.1/users/{email}/auth-options` | Read-only login-method lookup; the magic-link endpoint is not used |
| Spotify | `GET spclient.wg.spotify.com/signup/public/v1/account?validate=1` | Validation only, no account is created |
| X | `GET api.x.com/i/users/email_available.json` | Availability lookup, starts no sign-up |

Each answer is `registered`, `not_registered` or `unknown`. Only the reviewed
status and JSON values in `registrations.yaml` count; a captcha, block, error or
changed format is `unknown`. Requests to one service run one after another with
at least one second between them, and a service that answers 429 is not asked
again in that run. Except for Mozilla these endpoints are undocumented and can
change or disappear. Checking your own few addresses is the only intended use;
the services' terms apply.

A registered address is stored as an unconfirmed `likely_account` with
`source: registration_check` and the address as its username. Nothing is added
when the inventory already has that platform for the same address or as a breach
entry without a username, dismissed entries included.

The definitions are a clean-room implementation based on observed public
behaviour; no code or data of holehe (GPL-3.0) is used. The answers in
`crates/symeraseme-core/tests/fixtures/footprint/registration-responses.json`
were recorded with addresses at the reserved `example.com` domain.

Reviewing a service, before adding it and whenever its behaviour changes:

1. Confirm that the endpoint only answers a lookup: no login, cookie, sign-up,
   password reset or magic link. The reviews of 2026-12-22 rest on this step,
   that is on the documentation (Mozilla) and the observed requests and answers;
   no mailbox was watched.
2. If a check of your own address ever causes an email, push or security
   notice, or the endpoint starts to need a login or cookie, remove the service
   from `registrations.yaml`. The loader accepts only `side_effects: none`.
3. Record both answers with `example.com` addresses in the fixture and update
   `reviewed` and `review_note`.

Source layout:

- `crates/symeraseme-core/src/footprint.rs` — worker entry `execute` and action
  dispatch.
- `crates/symeraseme-core/src/footprint/` — data model, alert view, SQLite
  storage, embedded platform registry (`platforms.yaml`, `platforms.rs`),
  opt-in username scan (`sites.yaml`, `sites.rs`), opt-in registration check
  (`registrations.yaml`, `registrations.rs`), scoring, action plan and HTML
  report.
- `docs/footprint.md` — this contract.

## Worker Entry

```rust
pub fn execute(
    store: &crate::storage::Store,
    action: &str,
    args: &serde_json::Value,
    alerts: &[serde_json::Value],
    now: i64,
) -> Result<serde_json::Value, String>
```

- All timestamps are Unix seconds (`i64`); all JSON keys are `snake_case`.
- Every response is a JSON object. The parent wraps it in the existing MCP
  envelope and writes any report file itself.
- `alerts` contains the parent's alert objects in **all states** (`unresolved`
  and `resolved`). The fields read are `id`, `asset_id`, `address`, `breach`,
  `domain`, `breach_date`, `classes`, `password_risk`, `records`, `description`,
  `sources`, `risk`, `state`, `discovered_at`, `resolved_at`.
- The module fails closed on unknown actions, invalid arguments, invalid
  enums, incoherent coordinates or malformed stored state.

Actions: `overview`, `list`, `add`, `confirm`, `dismiss`, `timeline`, `score`,
`plan`, `report`, `monthly`.

## Response Shapes

- `overview` returns exactly: `{score, level, summary, top_risks, profiles,
  activity, timeline, locations, plan, report_html}`.
  - `profiles[]`: `{id, platform, category, username, url, state}`.
  - `activity[]` and `timeline[]`: `{id, type, title, timestamp}`.
  - `locations[]`: `{latitude, longitude, precision, label}` where `precision`
    is `city` or `exact`.
  - `plan[]`: `{id, text, links, done}`.
  - `report_html` in `overview` is always the redacted export.
- `list` returns `{profiles: [...]}`. Default entries use the compact profile
  shape above. Extra arguments:
  - `state`: one of `likely_account`, `confirmed`, `dismissed`.
  - `include_dismissed`: boolean (default `false`; ignored when `state` is set).
  - `detail`: boolean (default `false`). Adds `source`, `public_name`,
    `public_photo_url`, `location`, `display_name`, `public_profile_url`,
    `created_at`, `updated_at`.
- `add` returns `{profile, profiles}` where `profile` is the detailed shape and
  `profiles` is the active compact list. Required argument: `platform`.
  Optional arguments:
  - `category`: `social_media`, `gaming`, `productivity`, `technology`,
    `education`, `other` (defaults to the curated platform category or `other`).
  - `username`, `url`, `id` (otherwise a deterministic id is derived).
  - `source`: `breach_data`, `public_check`, `registration_check`, `import`,
    `user` (default `user`; automated discovery is not performed).
  - `state`: profile state (default `likely_account`).
  - `public_name`, `public_photo_url`, `display_name`, `public_profile_url`.
  - `location`: object `{latitude, longitude, precision, label}` **or** flat
    `latitude`, `longitude`, `precision`, `label` on the add arguments.
    `precision` defaults to `city`; coordinates must be finite and in range.
  - `activity`: array of `{id?, type, title, timestamp, detail?,
    location?}`. `type` is `account_activity`, `profile_update`,
    `location_activity` or `other`. `location` has the same shape as above.
- `confirm` / `dismiss` require `id` and return `{profile, profiles}`.
- `timeline` accepts optional `type`: `data_leak`, `account_activity`,
  `profile_update`, `location_activity`, `other`; returns `{timeline}`.
- `score` returns `{score, level, summary, top_risks, factors,
  summary_source}`. `factors[]` is `{id, label, weight, count, points}`. Extra
  argument `summary`: boolean (default false, also enabled by
  `SYMERASEME_FOOTPRINT_SUMMARY=1`).
- `plan` returns `{plan, created_tasks}`. Extra argument `create_tasks`: boolean
  (default false) inserts missing rows into the shared `monitor_tasks` table.
- `report` returns `{report_html, redacted, score, level, summary, top_risks}`.
  Extra arguments: `redact`: boolean (default false) masks email addresses and
  usernames; `summary`: boolean as above. The parent writes `report_html` to
  `--output` atomically in the target directory through an owner-only file
  (mode `0600` on Unix); a failed write leaves an existing report untouched.
  The native app's export uses the same owner-only atomic replacement rule.
- `monthly` returns `{changed, skipped, baseline, new_profiles,
  removed_profile_ids, score_change, previous_score, score, level, summary,
  top_risks, last_run, next_run}`. The parent **must call it only when the
  monthly setting is enabled**; when off, `tick` must never call this action.
  Within one interval it returns `{changed:false, skipped:true,
  reason:"interval_not_elapsed", last_run, next_run}` without modifying state.

### Breach Seeding Rules

- Every breached service from an unresolved or resolved alert appears once as
  a `likely_account` with `source: "breach_data"`.
- Service identity is the alert domain (normalized, `www.` removed) or the
  breach name; known services resolve through the platform registry.
- Dismissed entries stay dismissed and are never suggested again. Confirmed
  entries keep their stored attributes and are never overwritten by re-scans.
- Seeding is idempotent and also skips an existing profile on the same curated
  platform.

## Score Contract (#1461)

Score is deterministic from 0 to 100, clamped after adding factor points. Each
factor contributes `min(count * weight, max_points)`:

| Factor id | Weight | Max | Unit |
|---|---:|---:|---|
| `unresolved_password_alerts` | 25 | 50 | per unresolved alert with an exposed password risk |
| `public_profiles` | 5 | 20 | per active profile |
| `public_names` | 5 | 15 | per active profile with `public_name` |
| `public_photos` | 5 | 15 | per active profile with `public_photo_url` |
| `exact_locations` | 10 | 20 | per active profile with `precision: exact` |
| `shared_display_names` | 5 | 10 | per active profile whose display name occurs on at least two profiles |
| `public_profile_urls` | 1 | 5 | per active profile with `public_profile_url` |

Dismissed profiles are excluded from profile factors. Levels use inclusive
thresholds: `low` 0–24, `medium` 25–49, `high` 50–74, `critical` 75–100.
`top_risks` are deterministic plain-language templates ordered by points.

The summary is a deterministic template by default. With the summary switch
enabled, only **redacted findings** (score, level, factor labels/counts/points,
top-risk text, profile count and category counts — no usernames, emails, names
or URLs) are sent through the existing LLM provider layer to `ollama` or `agent`
(`SYMERASEME_FOOTPRINT_SUMMARY_PROVIDER`, optional
`SYMERASEME_FOOTPRINT_SUMMARY_MODEL`). `ollama`, the default, runs the model on
this machine. `agent` starts a program on this machine, for example Claude Code,
which sends the redacted findings to its own model provider, for Claude Code
normally Anthropic. Every other provider is rejected and any failure falls back
to the template; the summary is never required. With the switch disabled no
generator call is made.

## Action Plan Contract (#1462)

Steps are generated in catalogue order from current findings; a step disappears
when its finding is fixed or dismissed. Every score factor maps to at least one
step:

- `review_breach_alerts`, `respond_exposed_credentials` ←
  `unresolved_password_alerts`.
- `restrict_location_sharing` ← `exact_locations`.
- `hide_replace_profile_photos` ← `public_photos`.
- `reduce_name_visibility` ← `public_names`.
- `restrict_profile_visibility` ← `public_profiles`.
- `limit_public_profile_urls` ← `public_profile_urls`.
- `change_linked_usernames` ← `shared_display_names`.
- Always included hygiene steps: `hygiene_macos_ios_app_permissions`,
  `hygiene_browser_tracker_protection`, `hygiene_cookie_cleanup`.

Each finding step lists affected profiles in its text and deduplicated direct
privacy-settings links taken only from the validated embedded platform
registry. With `create_tasks: true`, missing rows are inserted into:

```sql
monitor_tasks(id TEXT PRIMARY KEY, owner TEXT NOT NULL, title TEXT NOT NULL,
              done INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL)
```

Owner is `footprint:<step_id>` for footprint steps (`alert:<alert_id>` is
reserved for the parent's alert tasks). Existing tasks are never duplicated;
`done` is read from `monitor_tasks`, and completed rows stay after a finding is
fixed while the step itself disappears from the plan.

## Report and Monthly Re-Scan (#1463)

`report` renders a self-contained offline HTML document with: risk score,
summary, top risks, profiles by category (with per-category counts), active
footprint activity newest first, merged timeline, locations and action plan.
All dynamic text is HTML-escaped. No credential, key, token or secret value is
stored or emitted. With `redact: true`, alert email addresses and profile
usernames are masked as `[REDACTED-EMAIL]` and `[REDACTED-USERNAME]`; the
`overview` export always uses redaction.

`report` and `monthly` store a compact snapshot (`last_report`: score, active
profile ids, timestamp). `monthly` enforces a 30-day interval
(`MONTHLY_INTERVAL_SECONDS = 2_592_000`) using `last_monthly_at`, compares with
the previous report snapshot and reports `new_profiles`, `removed_profile_ids`
and `score_change`. When no previous snapshot exists it records a baseline and
returns `changed: false, baseline: true`.

## Platform Registry

The curated platform registry ships embedded in `footprint/platforms.yaml` and
is strictly validated in `platforms.rs` at load time and in its unit tests:
schema version 1, unique lowercase `^[a-z0-9-]+$` ids, closed categories,
non-empty display names, unique valid domains, HTTPS privacy-settings URLs and
rejection of unknown YAML fields. It contains no network dependency; loading
is cached and a malformed document fails closed.

## Storage and Upgrade

All tables are additive, created with `CREATE TABLE IF NOT EXISTS` without
changing `user_version` (remains the existing schema version 2):

- `footprint_profiles` — inventory, attributes, location, state and source.
- `footprint_activity` — dated activity per profile.
- `footprint_state` — `last_monthly_at`, `last_report`, `last_monthly`
  snapshots.
- `monitor_tasks` — shared task table specified above; the parent integrates
  its queue.

Because data goes through the existing `Store` connection, encrypted stores
keep encryption at rest automatically. The inline tests cover an upgrade on an
existing v2 store, preservation of existing rows and idempotent re-open.
