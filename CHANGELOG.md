# Changelog

All notable changes to this project are documented in this file.

## [v0.29.0] - 2026-12-30

You can now set up the account that sends your requests in the app. If the daily
job runs on Linux from a directory with a space, `%` or `$`, run `symeraseme
schedule install` once after the update.

### Security

- zbus 5.19.2 and zvariant 5.15.2 fix RUSTSEC-2026-0740 and RUSTSEC-2026-0741.
  On Linux another program on the same D-Bus could end the connection to the
  keyring or use up memory.
- Over MCP, `poll_inbox` no longer looks up a secret reference from the caller,
  and it uses the configured IMAP account only with the configured server. An
  agent misled by a mail could have sent a stored secret to any server. If you
  poll another server than Gmail over MCP, set `IMAP_HOST` for the MCP server.
- Over MCP, `generate_report` and `generate_dashboard` only create new `.html`,
  `.json` or `.csv` files, and `generate_scheduler` writes only into a new
  directory and no script for another program. An agent could have overwritten any file of
  yours, also the script of the daily job. The commands are unchanged.

### Added

- You can set up the mail account that sends your requests without a terminal.
  The macOS app has a "Mail Account" section in Settings with common providers,
  a test mail and removal, and asks for the account before the first campaign
  is executed. The new command `symeraseme mail-account set|show|test|remove`
  does the same. The settings are kept in `mail-account.toml` in the data
  directory. The password goes into the OS keyring, or the file holds a secret
  reference. While `SYMERASEME_SMTP_HOST` is set, the `SYMERASEME_SMTP_*`
  variables still decide alone (#1494).

### Fixed

- `generate-dashboard` and the MCP tool failed as soon as a campaign covered all
  brokers. The dashboard and the HTML report now cover several campaigns over
  the whole registry (#1478).
- Replies of brokers were stored as the first 200 bytes of the raw mail, so the
  classifier hardly saw a sentence and confirmation links were cut off. The
  readable text is now stored with up to 10,000 bytes. Replies that are already
  stored stay as they are (#1480).
- `footprint scan` never found a GitHub account. Blocks, redirects and server
  errors no longer count as "no account" but as `unknown` (#1481).
- `poll-inbox` without a user name or password now says which setting is missing
  instead of passing on an unclear answer of the server (#1490).
- Every release now updates the Homebrew cask of the macOS app. That was done by
  hand before, and the cask stayed at 0.23.0 for several releases (#1491).
- The documentation called the footprint summary local with the `agent`
  provider too. Claude Code sends the redacted figures to its model provider
  (#1493).
- `schedule install` and `migrate` wrote cron and systemd entries that never ran
  for a directory with a space, `%`, `$`, quotes or another character with a
  meaning of its own; the generated `install.sh` had the same problem. A
  directory name with a line break is now refused (#1482).
- `schedule install` left the `poll` and `rescan` templates and wrappers of
  earlier releases in `<data_dir>/schedules`, so running `install.sh` set all
  three jobs up again. It now removes them, and the systemd `install.sh` enables
  only the daily timer (#1495).
- `migrate` wrote native units without the wrapper scripts they call when the
  source had no `schedules` directory, and turned one installed job into three.
  It now writes the wrappers and only the jobs that were installed, also when an
  interrupted run resumes (#1483).
- A mail server on port 465 no longer hangs until the timeout. This port now
  uses TLS from the first byte (#1494).

## [v0.28.0] - 2026-12-28

After the update, run `symeraseme schedule install` once if you use the daily
job on macOS. If you use a `.symeraseme.toml`, see the second point below.

### Security

- With the `agent` provider, Claude Code ran the hooks in the
  `.claude/settings.json` of the directory you were in, so somebody else's
  checkout could run commands with your rights. It now starts outside of it
  (GHSA-4fw6-267m-pjcx).
- A `.symeraseme.toml` in the working directory could move the database or
  switch its encryption off. It is now read only with
  `SYMERASEME_PROJECT_CONFIG=true`; settings for every directory belong in
  `~/.config/symeraseme/config.toml` (GHSA-q3hp-3xj7-gwgj).
- An encrypted database stays encrypted until `encrypt_db` is explicitly false.
  Every process without `SYMERASEME_ENCRYPT_DB`, such as the daily job, used to
  decrypt it (GHSA-q3hp-3xj7-gwgj).
- With a relative entry in `PATH`, such as `.`, a program from the working
  directory could run in place of `symvault` or a system tool such as
  `launchctl` or `security`. Such a match now counts as not found
  (GHSA-4fw6-267m-pjcx).
- On macOS the daily job wrote its log to `/tmp`, where other local accounts
  could read the monitored email addresses. The log is now private, next to the
  job. Delete `/tmp/com.symeraseme.*` after `symeraseme schedule install`
  (GHSA-9654-7gpc-552f).
- Monitoring and footprint commands no longer leave a decrypted copy of an
  encrypted database on disk, and copies of interrupted runs are removed
  (#1487).
- Footprint addresses must start with `https://` or `http://`. Older entries
  with another scheme are shown as text instead of a link (#1487).
- zbus 5.19.1 fixes RUSTSEC-2026-0724. On Linux another program on the same
  D-Bus could make the stored key unreadable for a run (#1487).

### Added

- macOS app: an empty dashboard shows the first steps, and you enter your name
  and email address in the app instead of the command line.
- `init-profile` asks for the name and the email address when you run it in a
  terminal (#1485).

### Changed

- Text output says what a command did instead of `success`: `grant` prints the
  token, `classify-reply` the meaning of a reply, `generate-rebuttal` the
  letter. Completing an unknown manual task is an error (#1477).
- `init-profile` on an existing profile changes the name and the first email
  address and keeps the rest. It used to replace the whole profile.
- Footprint and monitoring reads are faster because they no longer copy the
  database to disk (#1487).
- The project builds with Rust 1.101.0.

### Fixed

- `poll-inbox` works with real mail servers and stores the replies. It accepted
  only the greeting of the test server, so no broker reply ever arrived (#1476).
- An interrupted campaign run no longer asks companies twice. Each sent mail is
  recorded before the next one, and the run stops when that fails (#1487).
- A refused or locked keychain is an error. It counted as a missing key, and
  creating a profile then stored a new one in its place (#1487).
- `symeraseme` and every command that only groups others show their help again,
  and a run without a mail account names the missing settings (#1485).
- The daily job on macOS also starts when the data directory has `&`, `<` or `>`
  in its name.
- macOS app: Execute says how many requests were sent, need a web form or
  failed, instead of a green notice in every case (#1484).
- macOS app: no more "Server unreachable" while the engine starts, no red tiles
  for a count of zero, and the campaign and broker tables fit the window.
- macOS app: a profile that cannot be read no longer hides the dashboard, and
  the message says what to do.
- macOS app: loading texts, filters and two settings labels are now translated
  into German, and New Campaign opens its form from every page.

## [v0.27.0] - 2026-12-22

### Added

- `footprint scan --registrations --confirm` asks Mozilla, WordPress.com,
  Spotify and X whether your enabled monitored email addresses are registered
  there and stores hits as unconfirmed accounts. It sends the full address, is
  off by default and needs consent for every run (#1467).

### Changed

- The Rust binaries use the Symaira CoreKit 0.31.4 crates (#1445).

## [v0.26.0] - 2026-12-17

### Added

- Opt-in breach monitoring, off by default. `monitor assets` chooses which
  email addresses are watched; enabling `monitor settings` shows a privacy
  notice and needs a separate `--confirm`. Enabled addresses are checked
  against XposedOrNot and, only with your own API key reference, Have I Been
  Pwned (#1448, #1449, #1453).
- Breach alerts with risk levels, unresolved and resolved state, sorting and
  guided remediation steps. `monitor check --scheduled` re-checks at most
  daily and reports new breaches by email or local macOS notification;
  `--dry-run` lists the planned lookups without a request or write (#1450,
  #1451, #1452).
- Local digital footprint (`footprint overview|profiles|timeline|score|plan|report`):
  an inventory of profiles and exposed attributes with an exposure timeline,
  a deterministic privacy risk score with top risks, an action plan, a
  redacted HTML report and a monthly re-check (#1459, #1461, #1462, #1463).
- `footprint import google-takeout` imports published Google Maps reviews
  from your own local Takeout export without a login or network call (#1466).
- `footprint scan --usernames <name> --confirm` checks public usernames on
  eight curated sites over HTTPS and stores hits as unconfirmed profiles.
  Site definitions are adapted from Sherlock (MIT) (#1460).
- macOS app: breach monitoring status on the dashboard, a breach alerts page
  with a review-and-fix sheet, monitored assets and monitoring settings with
  opt-in local notifications, and a digital footprint page (#1455, #1456,
  #1457, #1464).
- MCP: eight additive tools for monitored assets, breach alerts and the
  footprint, and `include_monitoring` for `get_dashboard_data`. No MCP tool
  performs a lookup or write without explicit confirmation; the other tool
  definitions are unchanged.

### Changed

- The macOS app uses Symaira CoreKit 0.31.4 (#1444).

## [v0.25.2] - 2026-12-16

### Fixed

- The macOS app no longer crashes at launch. Since v0.24.0 the packaged app
  could not find its own string resources and stopped while building the menu
  bar; it now loads them from the app bundle (#1443).
- The German interface translation now reaches the packaged app: the
  packaging step compiles the String Catalog into the tables macOS reads at
  runtime (#1443).

## [v0.25.1] - 2026-12-16

### Changed

- The macOS app and the Rust crates use Symaira CoreKit 0.31.3 (#1433, #1437,
  #1439).
- rustls is updated to 0.23.49, hyper-util to 0.1.22, tar to 0.4.47 and rand
  to 0.10.5 (#1442).
- CI fails when a lockfile pins a yanked crate: `cargo audit` runs with
  `--deny yanked` (#1432).

### Fixed

- serde is updated to 1.0.230 and pin-project-lite to 0.2.19; serde 1.0.229
  and pin-project-lite 0.2.17 were yanked from crates.io (#1431, #1432).

### Security

- MCP HTTP conformance in CI runs on Node.js 24.24.0, the December 2026
  security release of the 24.x line (#1436).

## [v0.25.0] - 2026-12-08

### Added

- App updates from Settings: the Updates section shows the installed version,
  an opt-in Check on Launch toggle (off by default) and Check Now. For a newer
  release it offers Install and Relaunch, Skip This Version and the release
  notes. Installing downloads the release DMG, verifies the keyless cosign
  signature of `checksums.txt` and the DMG's SHA-256 against it, then replaces
  the app in `/Applications` and relaunches. A Homebrew-managed copy is never
  replaced in place and shows a `brew upgrade` hint instead (#1419).

### Changed

- IMAP and SMTP connections use the aws-lc-rs rustls provider with
  post-quantum key exchange preferred, and rustls is updated to 0.23.48. No new
  crate enters the build; certificates are unchanged (#1420).
- The macOS app and the Rust crates use Symaira CoreKit 0.31.0, which passes
  `verify-blob` to the cosign CLI so the update signature check works.
- hyper is updated to 1.13.1 and rcgen to 0.14.12.

### Security

- serde_json is updated to 1.0.157 for RUSTSEC-2026-0650 (stack overflow when
  parsing a `Value` from untrusted input) and RUSTSEC-2026-0649 (a `RawValue`
  deserialized from a map skipped JSON validation) (#1422).
- MCP HTTP conformance in CI runs on Node.js 24.23.0, which includes the
  November 2026 security release of the 24.x line (#1421).

## [v0.24.0] - 2026-12-04

### Added

- German localization for the macOS app: English source text is the lookup key,
  `Localizable.xcstrings` carries the German translations, the app bundle lists
  `en` and `de`, and `check-strings.py` runs in CI and fails on a missing German
  entry. Dates and text now follow the same system language (#1411).
- Menu commands in the app: Command-1 to Command-6 select the six destinations,
  Command-N opens New Campaign and Command-R refreshes the current page. Requests,
  Campaigns, Manual Tasks and Brokers rows expose their actions in a context menu,
  refresh and close controls carry tooltips, and each status bar announces its
  count to VoiceOver (#1412).
- The broker registry is a sortable native table with name, category, priority,
  jurisdictions and channels; double-click or Return opens the detail sheet
  (#1415).
- Help → Symaira EraseMe Help opens the project documentation instead of the
  system "help isn't available" alert (#1406).
- Dashboard Total and Overdue tiles open Requests with the matching filter, and
  the Campaigns page shows in flight and send-failed counts for every row
  (#1405, #1408).

### Changed

- Calendar week headings read as date ranges instead of `2026-W31`, and Calendar
  and Manual Tasks use the dashboard summary tile; the product-local `StatCard`
  is gone (#1414).
- Manual Tasks keeps one scroll surface with the table filling the page, lists
  pending tasks first, uses the workbench control size for Complete and shows a
  readable reason in the sheet (#1410).
- Dashboard broker cards show registry names and call their pending counter
  "open", matching the sent-and-unresolved In Progress tile (#1401, #1407).
- The Requests table keeps explicit column budgets and hides Jurisdiction while
  the detail panel is open; status and channel are shown as plain labels
  (#1413).

### Fixed

- Request details decode the `get_events` array the server actually answers, so
  the event history renders instead of a decoding error (#1399).
- The Requests broker filter matches case-insensitive id fragments in both the
  list and its count (#1404).
- A filter without matches shows "No Matching Requests" with Clear Filters
  instead of suggesting a new campaign (#1403).
- Manual Tasks counts come from the unfiltered load and the notice after Mark
  Complete stays visible (#1409).
- A rejected MCP token is reported as such with the Settings explanation instead
  of "Server unreachable" plus the raw JSON-RPC body, and the sidebar shows a
  third state (#1402).
- Campaign execution obtains a single-use consent token from the user's
  confirmation before the live run, so Execute works from the app and still
  fails closed without consent (#1400).

## [v0.23.0] - 2026-12-03

### Added

- `plan create --broker <id>` (repeatable) and the MCP `plan_create` argument
  `broker_ids` plan exactly the named brokers, in the order given. An explicit
  list replaces the metadata filters and `--max`/`max_brokers`, because a
  default `status=active` or a cap would otherwise drop a broker the person
  named, and an unknown broker id is a clear error instead of an empty plan
  (#1392).
- `requests record-sent <request-id> --to <address> [--message-id <id>]`
  appends the `SENT` event with source `user` for a request sent outside
  EraseMe, for example from a normal mail client. The request leaves
  `SEND_FAILED`, receives the same deadline an EraseMe send records (the
  response window of its plan, 30 days when the plan recorded none) and
  rejoins the reminder and silent-broker escalation schedule. Only `PLANNED`
  and `SEND_FAILED` requests are accepted; every later state is refused
  (#1392).

### Changed

- The macOS app uses the native controls that CoreKit 0.29.0 names instead of
  its deprecated wrappers: filters and menus are `Picker` with
  `.pickerStyle(.menu)`, sheets are `.sheet { NavigationStack { Form { … } }
  .toolbar { cancellationAction, confirmationAction } }`, and the Settings
  window and sheet bodies are `Form { Section { … } }.formStyle(.grouped)`
  with native rows. Labels, bindings, identifiers and the disabled states stay
  as they were (#1396).
- The macOS app builds in the Swift 6 language mode (tools-version 6.4) with
  complete data-race checking: tool arguments are `Sendable`, decoded models
  are `Sendable`, and raw JSON results cross the `MCPClient` actor as
  `sending` values (#1393).
- Adikteev (`adikteev-eu`), AdRoll (`adroll-eu`) and AdSpirit (`adspirit-eu`)
  requests go by email to `dpo@adikteev.com`, `dpo@nextroll.com` and
  `datenschutz@adspirit.de`; none of their registered web form URLs hosts a
  usable erasure form, so every run ended in `SEND_FAILED` (#1391).
- CoreKit crates and the macOS app's Swift package 0.29.0 (#1394, #1395), with
  `nix` 0.32.0 so the dependency tree keeps a single version; http 1.6.0,
  rustls 0.23.47 and sha2 0.11.3 (#1390).
- The macOS app and its icon are built with the newest stable Xcode.
- The `generic_error` web form task notes that a DNS ad blocker (AdGuard,
  Pi-hole) can make a broker's site resolve to `0.0.0.0` (#1391).

### Fixed

- A web-form manual task queued by `run-web-form` / the MCP tool `run_web_form`
  without a request id is linked to the broker's open request (`PLANNED` or
  `SEND_FAILED`) instead of carrying `request_id: NULL`, so it appears in that
  request's history and request-scoped task list (#1392).

## [v0.22.0] - 2026-12-03

### Fixed

- `tick` escalates a request the broker never acknowledged: once its deadline
  has passed and a reminder went unanswered for seven days it becomes
  `OVERDUE`, so the DPA complaint task follows like for answered requests
  (#1382).
- With only `SYMERASEME_DATA_DIR` set, the identity profile in
  `~/.config/symeraseme` (or `SYMERASEME_CONFIG_DIR`) is found again when the
  data directory has none (#1383).
- `review FILE` prints the redacted text in text mode instead of `success`
  (#1384).
- The `manual-tasks cleanup --dry-run` hint no longer names a nonexistent
  `--yes` flag (#1386).
- The frozen MCP runtime test caches retired Go sources, so `make test`
  finishes on macOS (#1385).

## [v0.21.0] - 2026-11-30

### Added

- `plan execute` and the MCP tool `plan_execute` render the request letter
  from its template (German or English, subject from the letter's
  `Betreff:`/`Subject:` line) instead of Go's placeholder, and a consented
  live run sends it through the SMTP sender configured with
  `SYMERASEME_SMTP_*`, recording `SENT` with the Message-ID (#1376).
- `tick` turns a bounced request into one manual task `endpoint_bounced`
  asking for the broker's current address, and `classify-reply` recognises a
  permanent delivery failure (DSN with a 5.x.x status) as `bounce` without a
  model (#1377).

### Changed

- ActionIQ (`actioniq-eu`) requests go to `privacy@uniphore.com`; the old
  address bounces since Uniphore took ActionIQ over (#1377).
- `schedule install` installs only the daily `tick`, with its wrapper and
  working directory under the data directory, and removes `poll`/`rescan`
  units of earlier releases; the old units could not run under launchd
  (#1374).
- The macOS CLI in the release archive is signed with the Developer ID and
  the identifier `symeraseme`, so the Keychain permission survives upgrades.
  A headless run (`SYMERASEME_HEADLESS=1`) fails after 10 seconds with
  `identity: keychain access was not granted` instead of hanging (#1381).
- CoreKit crates 0.28.2 (#1379).

### Fixed

- MCP handlers resolve the identity profile from their own configuration;
  tests no longer reach the developer's real profile and keychain (#1380).
- DMG packaging retries a busy `hdiutil detach` (#1372), and `make coverage`
  removes the stray `*.profraw` files it leaves in the source tree (#1373).

## [v0.20.0] - 2026-11-30

### Added

- `symeraseme manual-tasks send <id>` and the MCP tool `manual_tasks_send`
  email the reminder of a pending `reminder_due` task. The reminder answers
  the original request mail (`In-Reply-To` and `References` carry its
  Message-ID), is rendered in the request's language from
  `registry/laws/gdpr-reminder.{de,en}.md.j2` and goes through the SMTP
  sender configured with `SYMERASEME_SMTP_HOST`, `_PORT`, `_USER`,
  `_PASSWORD` (a `symvault://` reference works), `_FROM` and `_TLS`. A live
  send needs a consent token from `grant execute`, checked after the sender,
  profile and task proved usable; sending completes the task and records
  `REMINDER_SENT` with the new Message-ID. `--dry-run` prints the reminder.
  A broker reply that arrived after `tick` stops the reminder, and a failed
  send records nothing (#1375). `plan execute` still has no sender (#1376).

### Fixed

- `tick` no longer queues one reminder per daily run for a request found
  late. From the second reminder on, the previous interval (7, 14, 28, ...
  days) must also have passed since the request's last event. A punctual
  schedule is unchanged (#1375).

## [v0.19.1] - 2026-11-28

### Fixed

- `symeraseme tick` without `--dry-run` applies the due actions. Before, it
  reported them and wrote nothing, so the daily scheduler job never marked a
  request overdue or due for a re-scan. Now it records `DEADLINE_REACHED` and
  `RE_SCAN_TRIGGERED`. A due reminder or DPA complaint needs a person, so it
  becomes a pending manual task (`reminder_due`, `dpa_escalation_due`) instead
  of an event claiming it was sent or drafted; completing the task records
  `REMINDER_SENT` or `DPA_COMPLAINT_DRAFTED`. JSON adds `applied` and text one
  line per action when there are actions (#1362).

## [v0.19.0] - 2026-11-28

### Security

- Replace the unmaintained `chrono` (RUSTSEC-2026-0543) with `time` 0.3.55 in
  `symeraseme-core` and `symeraseme-cli`; the `deny.toml` ignore is removed.
  Timestamp bytes stay identical. An RFC 3339 leap second such as
  `12:34:60Z` is now rejected, as Go's `time.Parse` does (#1335).
- The `agent` LLM provider works with Claude Code again and runs it without
  tools: current Claude Code rejected the Go-era `--no-input`, so every call
  failed. The invocation now passes `--tools ""`, `--strict-mcp-config` and
  `--no-session-persistence`, so untrusted broker mail in the prompt cannot
  drive file, shell or MCP tools and no transcript is saved (#1356). The
  Hermes and Copilot command lines are retired, see below (#1357).
- `classify-reply` and `generate-rebuttal` (CLI and MCP) use the identity
  profile when one exists and the request's broker. Before, the user's name in
  a broker reply reached the model unredacted, and a rebuttal was signed
  `<no value>` without the profile's identity details. A profile that exists
  but cannot be read now fails the call instead of sending an unredacted
  prompt (#1359).
- The `agent` provider no longer runs Hermes or GitHub Copilot CLI. Their
  command lines were obsolete, and the replacements are agents that load
  tools (`hermes -z` even auto-approves them) and would receive untrusted
  broker mail as the prompt. Automatic selection now considers only Claude
  Code; `SYMERASEME_AGENT_BACKEND=hermes` or `copilot` fails with a clear
  "not supported" error before any process starts (#1357).

### Fixed

- `plan execute` in text mode counts only requests that succeeded, says when
  it is a dry run and lists each failed request with its error. It used to
  print `executed N request(s)` for every attempted request, even when all of
  them failed (#1358). `--output json` is unchanged.
- The app's dashboard counts acknowledged requests (and every other sent,
  unresolved status) as In Progress and In Flight, so the tiles add up to the
  total again; `get_dashboard_data` returns `by_status` per campaign for this
  (#1363). The dashboard's campaign table is visible again instead of
  collapsing to its title inside the page's scroll view.
- The Campaigns table fits the default window size, so the Execute button is
  no longer hidden behind a horizontal scroll (#1364).
- Status pills in the Requests and Calendar tables no longer cover the next
  column: tables show "Awaiting Receipt" for AWAITING_ACK, with the full label
  as tooltip and accessibility label (#1365).
- Timestamps whose offset moves the UTC instant past year 9999 (or before
  -9999), such as `9999-12-31T23:59:59-23:59`, are rejected as malformed
  instead of crashing the command that reads them (#1369).
- Overdue calendar entries count the whole days that have passed: a deadline
  13 days and 10 minutes ago reads "13 days overdue" in `calendar` text mode
  and in the app, not "14 days overdue", and one from earlier today reads
  "overdue today". The JSON `days_from_now` is unchanged (#1367).
- `generate-report` in text mode prints the report when no `--output` file is
  given, instead of printing `success` and discarding it, and names the file
  (`wrote <path> (<format>)`) when one is given. `--output json` is unchanged
  (#1366).
- Running `plan create` (or `plan_create`) again for an existing campaign no
  longer plans the same brokers a second time, which made `plan execute` send
  them the same request twice. Brokers that already have a request in the
  campaign are skipped and reported (`skipped` in JSON, `skipped N broker(s)
  already in the campaign` in text, and in the app's notice); other filters
  or a larger `--max` still add new brokers (#1360).

### Changed

- Capture snapshots port only the chrono calls of three retired live
  comparators to `time`, as listed in `scripts/capture_overrides.json`; the
  native evidence is refreshed as `refresh-8dc0b7bb` (#1335).

## [v0.18.0] - 2026-11-27

### Security

- The identity master key is stored in the real platform keyring. keyring
  3.6.3 had no backend feature enabled and fell back to its in-memory mock
  store, so `identity init` lost a new master key when the process exited and
  Go-era Keychain items were never read. keyring 4.2.0 uses the macOS
  Keychain and the Linux Secret Service; reads decode values written by the Go
  implementation, and initialization fails closed when no store is available
  (#1352, #1347, #1349).

### Changed

- Move the CoreKit crates to v0.28.0 and take the cargo minor-patch group
  (#1346) and the GitHub Actions minor-patch group (#1336); the native
  evidence is refreshed for the new lockfile.
- `list_brokers` pages its result: optional `limit` (default 50, at most
  500), an opaque `cursor` and `detail` (`summary` by default, or `full`).
  The response adds `total` and `next_cursor`; `count` is now the size of the
  returned page. A default call returns about 5,900 characters instead of
  858,000 (#1342).
- macOS app dashboard: the status breakdown shows every backend status,
  including failed sends, a Send Failed tile opens the matching requests,
  Overdue is an attention tile, recent events show relative times, and the
  campaigns table and status chart fit and read better (#1340, #1341).
- The macOS app builds against symaira-corekit 0.28.0 (#1350). The CoreKit
  Dependabot landing workflow uses the v0.28.0 action, which re-resolves
  partly moved Cargo lockfiles (#1343).
- Move every CoreKit pin to v0.27.1 and refresh the native evidence as
  `refresh-5f5b27a2` (#1344).
- `scripts/derive_capture_snapshot.py` and `scripts/import_capture_refresh.py`
  automate preparing a native evidence refresh; the import still needs review
  and every frozen and native gate (#1345).

## [v0.17.1] - 2026-11-23

### Security

- Update `quinn-proto` 0.11.18 to 0.11.19 (RUSTSEC-2026-0523,
  RUSTSEC-2026-0524), `quinn-udp` 0.5.15 to 0.5.16 (RUSTSEC-2026-0538) and
  `url` 2.5.8 to 2.5.9 (RUSTSEC-2026-0592, with `form_urlencoded` 1.2.3), plus
  the minor-patch group from #1328; refresh native evidence as
  `refresh-a8eda4f7` (#1329, #1330).
- MCP file reads no longer accept the filesystem root as their workspace. A
  server started with `/` as its working directory (the macOS app's bundled
  server, GUI-launched stdio clients) now answers `redact_file` with
  `workspace root is unavailable` instead of reading any user-readable file
  (#1319).

### Changed

- `scripts/record_standalone_evidence.py` records the Rust standalone release
  evidence (`evidence/standalone.json` plus the locked release binary and its
  build provenance) that CoreKit's consumer verifier requires in the tagged
  release commit; the two-commit release sequence is in CONTRIBUTING.md
  (#1325).
- The MCP servers decode the embedded broker registry once per process
  instead of on every call; `list_brokers`, `plan_create` and `run_web_form`
  answer a long-running server in under 1 ms instead of about 33 ms (#1321).
- The Rust toolchain pin moves from 1.98.0 to 1.98.1, which fixes a 1.98.0
  miscompilation of trait object vtables (#1333).
- The macOS app builds against symaira-corekit 0.22.4 (#1332).

### Fixed

- macOS app: the `symeraseme mcp` server no longer outlives the app when it
  ends by SIGTERM, a crash or a kill. The app launches the server with
  `SYMERASEME_MCP_PARENT_PID`; when that process stops being the server's
  parent, the server shuts down gracefully within about a second and frees its
  port. Without the variable (plain CLI use) nothing changes (#1322).
- The MCP servers (`mcp` over HTTP, which the macOS app runs, and `mcp
  --stdio`) record the time of each tool call. They used the server's start
  time for every event, completion, `as_of` and `generated_at` written while
  they kept running (#1312).
- macOS app: the Complete Task sheet shows the task's broker, reason, form
  link and instructions and enables "Mark Complete" on the first open (#1314).
- macOS app: New Campaign opens with an empty form after a successful create;
  a failed create keeps the input for correction (#1316).
- macOS app: the Requests page loads again; it decodes the server's
  `requests` list (and an empty page's `null`) instead of failing with a
  decoding error (#1310).
- macOS app: the Calendar page loads again and shows open requests grouped by
  ISO week with their next action or deadline, matching the server's
  `get_calendar` result (#1311).
- `list_requests` (MCP) and `requests list` now count `total` with the
  `broker_id` filter, so a broker-filtered page reports its own total and
  paging stops at the last filled page (#1315).
- macOS app: the Brokers filters offer the jurisdictions, categories and
  priorities the registry actually uses. The Jurisdiction menu listed law
  names (GDPR, CCPA, LGPD, PIPEDA), so every choice showed no brokers, and
  the "other" category was missing. The subtitle keeps the registry total and
  shows the filtered share as "119 of 1273 brokers" (#1313).
- macOS app: New Campaign picks jurisdiction, law and priority from registry
  values instead of free text, shows how many brokers match, and refuses a
  combination that matches none instead of creating an empty campaign and
  reporting success (#1318).
- macOS app: form fields in New Campaign, Complete Task and Settings and the
  Max Brokers stepper expose their visible label to VoiceOver; they announced
  only the placeholder or the value (#1317).
- macOS app: the zero-match warning, the Settings connection error and the
  overdue tint in the Calendar show their color; the caption style overrode
  it with its muted gray (#1323).
- macOS app: six more texts show the tone they were written for instead of
  their role's color: the broker id in Recent Events and the event names in
  the request detail now use primary ink, and the broker category, broker
  Notes, task instructions and the Settings About line use secondary gray.
  The other 27 `.foregroundStyle` calls after `.symairaText` repeated the
  role's own color and were removed; a test fails if one reappears (#1323).

## [v0.17.0] - 2026-11-12

### Changed

- Text output of the read-only commands `manual-tasks list|show`, `requests
  list`, `events show`, `calendar`, `dashboard` and `schedule status` now
  prints the data instead of a bare `success`; `--output json` is unchanged
  (#1302).
- Every command and subcommand now has a description in `--help` (#1303).

### Fixed

- Secret-provider commands no longer hang when a timed-out or exited provider
  leaves background descendants holding stdout or stderr open. On Unix the
  owned process group is terminated and output-reader waits are bounded;
  timeout, failure and redaction behavior is preserved (#1307).

## [v0.16.0] - 2026-11-10

Canary prerelease on the Rust-only line. It adds `plan delete`, makes the MCP
dashboard data compact by default and fixes the macOS app's server
supervision; supported targets are unchanged (macOS on Apple Silicon, Linux
amd64/arm64). Stable promotion and Homebrew distribution require separately
verified acceptance. `v0.15.1` was promoted to stable and published to the
Homebrew tap on 2026-11-10 after its acceptance checks; its notes below
describe the canary as first published.

### Added

- `symeraseme plan delete --campaign <id> [--dry-run]` removes a campaign
  created by mistake together with its requests and events. It refuses unless
  every request is still PLANNED and no reply, draft, manual task or other
  event is attached, deletes in one transaction, and prints the row counts
  (`--output json` for a machine-readable object). `--dry-run` counts without
  deleting (#1297).

### Changed

- MCP `get_dashboard_data` (and `symeraseme dashboard`) is compact by default:
  at most 20 brokers needing attention and no per-campaign request lists, plus
  `by_status`, `broker_total` and `broker_status_truncated`. New arguments
  `limit` (`0` = all brokers), `summary_only` and `include_requests` resize it.
  A store with 9134 requests no longer returns ~2 MB. `generate-dashboard` is
  unchanged (#1296).
- User-facing leftovers of the Go port are retired: `symeraseme --help` and
  `migrate` describe the current CLI, `status` / `plan status` print
  `Total: 9134 requests, 9134 open, 0 resolved` instead of Go's map formatting
  (JSON unchanged), and the MCP `initialize` response reports the product
  version instead of `dev`. Recorded as a post-cutover contract change in
  `docs/rust-port-contract-matrix.md` (#1295).
- Update `aes` 0.9.3 to 0.9.4, `flate2` 1.1.10 to 1.1.11, and
  `toml` 1.1.x to 1.2.0 (including `toml_datetime`, `toml_writer`, and
  `toml_parser`); refresh native evidence as `refresh-2a7a5c1f` (#1300).

### Fixed

- The dashboard `overdue` KPI, campaign rows and broker rows use the same
  deadline-based rule as `symeraseme status` (`upcoming.overdue`): unresolved
  requests past their deadline, not only the `OVERDUE` status (#1296).
- macOS app: persisted server host/port are validated (invalid values such as
  host `0` fall back to `127.0.0.1:8000`), the bundled server starts
  automatically at launch and is stopped on quit, and the Dashboard reloads
  once the server becomes reachable (#1294).

## [v0.15.1] - 2026-11-10

Canary patch prerelease on the Rust-only 0.15 line. It ships the bundled
SQLite fix for RUSTSEC-2026-0459; supported targets are unchanged (macOS on
Apple Silicon, Linux amd64/arm64). Stable promotion and Homebrew distribution
still require separately verified acceptance.

### Changed

- Dependency refreshes of the frozen native evidence bind to the supported
  targets only (macOS arm64, Linux amd64 and arm64), so `Cargo.lock` updates
  can pass the frozen readers again. Historical Windows and macOS Intel records
  stay unchanged. The unused Windows-only dependency declarations, the Windows
  sandbox control and the Windows branches of the parity harness are removed
  (#1282).

### Security

- `rusqlite` 0.41.1 (bundled `libsqlite3-sys` 0.39.1) fixes RUSTSEC-2026-0459
  in the bundled C SQLite; `symaira-core-sqlite` moves to corekit `b72cbc5`
  (#1291).

### Fixed

- The release publication step expects exactly the three supported archives;
  its test now derives them from the staged release targets. `v0.15.0` was
  published by running the same controls manually after the workflow stopped
  on the stale Windows and macOS Intel expectation (#1286).

## [v0.15.0] - 2026-11-05

Canary prerelease on the Rust-only line and the first release built from a
source tree without Go product sources. Assets are completed before immutable
publication; stable promotion and Homebrew distribution require separately
verified candidate-bound acceptance. Historical `v0.13.0`, `v0.14.0` and
`v0.14.1` assets remain unchanged.

### Breaking

- Supported targets are now macOS on Apple Silicon and Linux amd64/arm64. New
  releases no longer ship Windows (amd64/arm64) or macOS Intel archives, and
  the Homebrew Formula restricts macOS to arm64 (#1275). Windows-only source,
  tests and helper scripts are removed (#1281). Frozen Windows and Intel
  conformance captures stay unchanged as historical evidence.

### Changed

- `generate-dashboard` and `generate-report --format html` render in the
  Symaira Liquid Topography design: light and dark appearance, system fonts and
  no network request when the file is opened (the dashboard used to load Google
  Fonts). The report timeline now lists its event counts. The HTML no longer
  matches the frozen Go output byte for byte; data, MCP envelopes and process
  output still do (#1259).
- Remove retired Go product sources, module files and live capture tooling.
  Normal builds, tests and six-target CLI packaging use Rust without a Go
  installation. Frozen Go observations and immutable producer history remain
  conformance evidence; the maintainer's observation-period waiver does not
  waive native, privacy, backup/restore or release acceptance (#1232).
- Replace the unmaintained YAML backend with `yaml_serde` and `libyaml-rs`,
  retaining registry contracts, resource preflight and reviewed six-target
  conformance captures (#1228).
- Document explicit frozen-history preparation before testing a fresh clone;
  preserve the source pins and offline replay after preparation (#1237).
- The macOS app adopts the shared Symaira Liquid Topography workspace (#1255)
  and the shared AppKit 0.18 page and sheet scaffolds; load errors show a
  notice with Retry, and shared controls localize to English and German
  (#1284). Brand assets and the app icon follow the refreshed palette (#1266).
- Update the MiniJinja, sha2, rustls-native-certs, signal-hook and schannel
  dependencies, with refreshed source-bound native conformance evidence
  (#1248, #1280).

### Fixed

- Resolve an existing draft through its release-ID API before immutable
  publication, retaining exact-source and complete-asset safeguards (#1217).
- Keep frozen grant privacy-derivation integrity and output protections active
  under Python optimization without changing valid derived bytes (#1220).
- Publish the stable Homebrew Formula through a protected tap pull request,
  after four-host validation and exact stable-release revalidation (#1221).
- Audit the generated Formula and verify its inferred version before native
  installation or tap publication (#1223).

### Security

- Store the macOS app's Anthropic API key in the login Keychain instead of the
  plain-text preferences plist. An existing key is migrated on launch and the
  old preference is removed only after a verified Keychain write; on failure
  the key is kept and the Settings window shows the error (#1254).
- Patch dependency advisories with refreshed native evidence: rustls (#1247),
  rustls-webpki and its root store (#1261), and `ctutils` plus `tokio`
  (RUSTSEC-2026-0385, RUSTSEC-2026-0386) (#1268).

## [v0.14.1] - 2026-10-10

Security and release-safety patch on the Rust-only line. Publication starts as
a canary; stable promotion requires candidate-bound acceptance. The seven-day
post-stable observation and separate Go-source retirement are not implied.

### Security

- Preserve an existing identity key when configured key material is invalid;
  create a key only when the source is genuinely missing (#1208).
- Serialize consent-token consumption with a native lock on the existing token
  file so overlapping authorizations cannot both succeed (#1208).

### Fixed

- Complete CLI archives, the signed macOS DMG, checksum manifests and
  attestations in a draft before publishing the immutable canary. Publication
  checks remain active with Python optimization enabled (#1213).
- Require the exact stable, immutable release before non-dry-run Homebrew
  publication; malformed or unavailable release state fails closed (#1210).
- Isolate manual-task test environments in child processes without changing
  production behavior or weakening private-file assertions (#1209).

Historical `v0.13.0` and `v0.14.0` assets remain unchanged. The Go implementation
continues only as a development oracle pending separately approved retirement.

## [v0.14.0] - 2026-10-09

Canary prerelease.

### Changed

- New CLI archives and the macOS app distribute only the Rust backend. The
  former Go sibling and runtime selector are retired; Go remains temporarily
  as a development oracle for copied-store compatibility checks.
- Release provenance and archive verification bind the Rust-only payload and
  its embedded dependency inventory. Historical `v0.13.0` assets are unchanged.
- Removed the obsolete root Python Dependabot updater. The removed Python
  product's `virtualenv` alerts were verified and dismissed as unused, not as
  accepted runtime risk.
- The Rust unsafe policy remains deny-by-default, with only the three scoped
  Windows FFI boundaries eligible for independent review and native acceptance.

## [v0.13.0] - 2026-10-06

Canary prerelease. The Rust implementation becomes the default `symeraseme`
binary; the Go implementation ships alongside it only as an explicit rollback.

- **Rust cutover**: Release archives contain the Rust `symeraseme` and the Go
  `symeraseme-go`. `SYMERASEME_BACKEND=go` dispatches to the Go sibling; both
  read and write the same plain and encrypted data (CUT-001..003, verified
  Go -> Rust -> Go on six native targets, #1130).
- **Release**: Tags build the six archives natively with the Rust prerelease
  workflow instead of GoReleaser, attach per-archive CycloneDX SBOMs and GitHub
  build-provenance attestations, and publish them as a prerelease. Homebrew is
  updated only for stable releases or when a canary is promoted (#1128).
- **macOS app**: The DMG bundles the Rust backend by default with the Go
  rollback, and its provenance is attested (#1127, #1129).

- **Rust migration**: Keep browser submission and confirmation clicks as manual
  tasks for the Rust cutover, as accepted in #809 on 2026-09-28. Dry-run previews,
  persisted manual tasks and confirmation fallback remain supported. The
  automatic browser executor is deferred; no clicks are performed automatically
  by these paths (#1122).

- **Release**: Notarize and staple macOS app before creating DMG, sign DMG
  container with Developer ID before notarization, staple and validate DMG with
  Gatekeeper checks, and verify published download bytes before updating release
  checksums and notes. Fail closed on missing release signing or notarization
  credentials (#794).

## [v0.12.1] - 2026-09-01

- **Fix**: Load existing campaigns whose nullable `notes` field is `NULL`
  instead of failing the dashboard with a SQLite scan error (#790).

## [v0.12.0] - 2026-08-31

- **Go/Swift cutover**: Replace the Python runtime with a static Go CLI,
  authenticated 26-tool MCP server, and the SwiftUI macOS client bundled with
  the Go backend (#725, #726, #727, #731).
- **Distribution**: Add GoReleaser archives for Linux, macOS, and Windows on
  amd64/arm64; publish the Homebrew Formula from exact release-asset checksums;
  keep legacy PyPI publishing manual (#730).
- **Migration**: Add explicit, backup-first migration for pre-cutover data,
  profiles, and scheduler units. The last pre-cutover tree is preserved at the
  `python-final` tag (#728, #731).
- **Verification**: Add the exact 75% Go coverage gate and classify all 74
  pre-cutover test files with Go replacements or explicit removal rationale (#729).

## [v0.11.0] - 2026-08-27

- **Registry contract**: Broker registry schema is now versioned (`schema_version` in
  `registry/manifest.json` and `registry/schemas/broker.schema.json`); the loader refuses
  to process a registry when the versions disagree (#736).
- **Registry validation**: Broker YAML files are validated against a stricter schema
  (`additionalProperties: false`, closed enums for category and jurisdictions); unknown
  fields or values are rejected instead of silently ignored (#736).
- **Go port foundation**: Broker registry, MCP tool surface, and SQLite event-store
  contracts frozen as versioned data contracts with golden fixtures (#736); LLM clients
  ported onto corekit/llmkit (#737). The Go rewrite ships in a future release.

## [v0.10.6] - 2026-08-26

- **macOS app**: Rename the bundle identifier from `com.symaira.eraseme.app` to
  `com.symaira.eraseme` (#696). **Warning:** macOS treats the new identifier as
  a different app — on first launch after upgrading, re-grant Full Disk Access
  (and any other TCC permissions) to Symaira EraseMe, otherwise erasure runs
  will silently fail.
- **macOS app**: The `.app` bundle is now named `Symaira EraseMe.app` (display
  convention) and the release asset carries a version:
  `Symaira-EraseMe-<version>-macos.dmg` instead of the ambiguous unversioned
  `SymairaEraseMe.dmg` (#696).

## [v0.10.5] - 2026-08-18

- **Security**: Remove vault path from secret resolution debug logs to prevent credential storage location leakage (#688, CodeQL alert #25).
- **Security**: Remove vault path from secret resolution error message (#683).
- **Test**: Add branch coverage to the CI pytest command (#687).
- **CI**: Pin PyPI publisher to image commit and add PyPI metadata 2.5 support (#680).
- **Chore**: Bump trufflesecurity/trufflehog 3.96.0 → 3.97.0 (#681).
- **Chore**: Bump astral-sh/setup-uv 9.0.0 → 10.0.1 (#682).

## [v0.10.4] - 2026-08-13

- **Fix**: Close the previous thread-local database connection when the database path genuinely changes, instead of dropping it unclosed (#676).
- **Chore**: Pin the macOS app's symaira-appkit dependency to 0.9.2 (#675).

## [v0.10.3] - 2026-08-10

- **Fix**: Close SQLite connections cleanly when equivalent database paths use macOS symlink aliases (#672).
- **Test**: Reduce redundant full registry validation in the test suite while retaining authoritative validation coverage (#672).
- **CI**: Correct the TruffleHog configuration for the Lob detector false-positive exclusion (#668, #669).
- **Docs**: Point the Cline example at the repository agent guidance (#667).

## [v0.10.2] - 2026-08-07

- **Fix**: Resolve identity profile decrypt failures, validate email addresses, and honor the configured data directory for identity storage (#648).
- **Fix**: Report accurate doctor environment verdicts for optional checks (#649).
- **Fix**: Format numbers in the macOS app according to the system locale (#650).
- **Fix**: Prevent a nested event loop in plan execute and reject blank campaign ids (#651).
- **Fix**: Keep the Settings Test Connection status in sync with server stop (#652).
- **Fix**: Expose accessible names on sidebar navigation buttons (#653).
- **Fix**: Chain decrypt errors to the user and cover the error paths (#655).
- **Refactor**: Move the web-form sync runner into the service layer for reuse by MCP/app backends (#660).
- **Test**: Cover the concurrent execution branch of `handle_execute` (#661).
- **Test**: Make smoke and tick tests hermetic (#665).
- **Docs**: Add a "Why EraseMe" / comparison section to the README (#662).
- **Chore**: Ignore generated docs/app-test output (#647).

## [v0.10.1] - 2026-08-05

- **Fix**: Ship broker registry data in wheel and sdist so packaged installs can list brokers and create campaigns (#615).
- **Fix**: Default plan creation to active brokers, initialize the database schema at server startup, and sanitize internal database errors (#619, #627).
- **Fix**: Accept Homebrew-installed CLI binaries and show actionable server failure diagnostics (#616, #617).
- **Fix**: Use the configured data directory for MCP authentication and distinguish unauthorized responses from unreachable servers (#618).
- **Fix**: Keep Settings connection state synchronized after server startup (#621).
- **Fix**: Allow Escape to dismiss sheets and size the New Campaign sheet so its primary action remains visible (#622, #623).
- **Fix**: Expose accessible names for sidebar navigation and correct data-directory and calendar escalation labels (#620, #624).
- **Test**: Add regression coverage for server launch diagnostics, fallback interpreter timeouts, packaged registry data, and dashboard/MCP behavior.

## [v0.10.0] - 2026-08-04

- **Feat**: Honor broker lifecycle status in planning and listing (#606).
- **Feat**: Add help descriptions to CLI commands (#607).
- **Feat**: Adopt the shared Symaira app design system for typography, text fields, forms, and accessible status feedback (#584).
- **Fix**: Repair malformed broker website URLs and harden the weekly registry link check (#592).
- **CI**: Restore the maintained Homebrew formula publisher (#590) and halve main-push test cost with macOS gated to weekly (#603).
- **Chore**: Raise the macOS app's `symaira-appkit` dependency to 0.7.0 and bump `cryptography` to 50.0.0 (#591).

## [v0.9.4] - 2026-07-31

- **Fix**: MCP client auth header — read token from server and attach `Authorization: Bearer` to every request (#580).
- **Fix**: ping() parser — correctly parse `tools/list` JSON-RPC response instead of reusing tool-call-envelope decoder (#581).
- **Fix**: Disable locale grouping on server PID display to prevent formatting artifact (#582).
- **Fix**: Surface server stderr in failure banner — show actionable diagnostics instead of only exit code (#583).

## [v0.9.3] - 2026-07-30

- **Fix**: Disable locale grouping on port TextField to prevent formatting artifact (#566).
- **Fix**: Fix MCPClient SIGABRT crash and sidebar engine status indicator (#568).
- **Fix**: Reconcile view model tool names with server and add loading/error states (#569).
- **Feat**: Add Escape key shortcut to dismiss modal sheets (#567).
- **CI**: Fast PR gate — lint + ubuntu tests on PRs, full suite on main + weekly schedule.
- **CI**: Switch from `uv pip audit` to `uv tool run pip-audit` for vulnerability scanning (#558).
- **Chore**: Bump astral-sh/setup-uv from 8.3.2 to 9.0.0 (#571).
- **Chore**: Bump trufflesecurity/trufflehog from 3.95.9 to 3.96.0 (#570).
- **Chore**: Prepare v0.9.2 release — license migration, branding assets, DMG packaging.

## [v0.9.2] - 2026-07-28

- **Fix**: CLI exit codes, help text, and `db-migrate` error message (#555).
- **Fix**: Consume the consent token after verification to enforce a single-use contract (#551).
- **Fix**: Update MCP `serve` auth docs and add MCP schema-sync CI check (#557).
- **Perf**: Persist the IMAP UID high-water mark and batch FETCH commands (#556).
- **Perf**: Short-circuit the registry cache-key walk via directory mtime (#550).
- **CI**: Add a dependency-vulnerability scan with `uv pip audit` (#543, #552), later fixed to use `uv tool run pip-audit` (#558).

## [v0.9.1] - 2026-07-27

- **Fix**: Code-sign and notarize the macOS `.app` release using `notarytool` API-key auth (#541), including a base64 key-decoding fix.

## [v0.9.0] - 2026-07-27

- **Feat**: Migrate the macOS app's `ServerManager` to `SymairaDaemonKit.DaemonSupervisor` (#493).
- **Feat**: Redesign the SwiftUI dashboard and configure DMG release packaging (#490); rename `SymairaDashboard` → `SymairaEraseMe` and migrate to `symaira-appkit` (#491); add MCP dashboard data handlers (#492).
- **Fix**: Redact profile PII in LLM triage prompts (#532); persist the MCP auth token and close a shutdown auth race (#531); fail hard when a `vault://` IMAP password cannot be resolved (#506).
- **Refactor**: Remove the dead orchestrator shim and inbox pass-through (#537); split `himalaya.py` into focused modules (#524, #534); harden and simplify the MCP JSON-RPC server (#505).
- **Perf**: Persist a registry mtime snapshot instead of TTL re-stat (#539); scope inbox poll queries to relevant rows (#538); improve registry loader consistency and performance (#507).
- **CI**: Suppress raw tracebacks with a top-level CLI exception guard (#533); pin the release-app workflow actions to commit SHAs (#530); exclude the inaccessible private Swift dependency from CodeQL (#517).

## [v0.8.0] - 2026-07-08

- **Feat**: Optimize the dashboard UI with Symaira branding and client-side filtering (#488).

## [v0.7.0] - 2026-06-30

- **Feat**: Multi-folder `poll-inbox` and a workflow orchestration template (#481).
- **Fix**: Resolve multiple CLI and execution bugs, and adapt to the Himalaya v1.2 CLI/API breaking changes (#480, #471).
- **Docs**: Add macOS 27 (Tahoe) `pydantic_core` troubleshooting guide and fix script (#455).
- **Chore**: Adopt canonical Apache-2.0 license text (#464).
- **Test**: Add coverage for new modules and service handlers/adapters (#486, #462).

## [v0.6.1] - 2026-06-22

- **Security**: Cap MCP request body size and guard Content-Length parsing to reject oversized payloads (#439).
- **Security**: Refuse non-loopback MCP binds unless `--allow-remote` is explicitly set (#440).
- **Fix**: Use `ThreadingHTTPServer` for the MCP server so concurrent client requests do not block (#444).
- **Fix**: Deduplicate read/redact/error handling blocks in the MCP request handler (#443).
- **Fix**: Route MCP server lifecycle output through Rich console helpers for consistent formatting (#442).
- **Docs**: Document the v0.6.0 MCP server and interactive PII-redaction features in README (#441).

## [v0.6.0] - 2026-06-19

- **Feat**: Add a local MCP JSON-RPC server with a `redact_file` tool for PII redaction workflows (#412).
- **Feat**: Add an interactive terminal review flow for accepting or skipping detected PII redactions (#412).
- **Fix**: Restrict MCP file reads to the server workspace to close CodeQL path-injection findings (#412).
- **Fix**: Add runtime guidance for pydantic_core compatibility failures on macOS 27 (Tahoe) (#413).
- **Fix**: Harden error handling, consent directory permissions, persisted error payloads, broker cache permissions, and domain exception mapping (#425, #437).
- **Fix**: Add JSON output support across plan status, calendar, and broker commands (#437).
- **Perf**: Improve broker cache HMAC handling, YAML metadata parsing, LLM client reuse, and campaign execution threading (#425, #437).
- **CI**: Add macOS test coverage and update pinned GitHub Actions dependencies (#372, #373, #374, #409).
- **Docs**: Expand troubleshooting and exit-code documentation (#425).

## [v0.2.1] – 2026-06-11

- **Security**: Replace pickle with JSON for broker persistent cache to prevent arbitrary code execution (#238).
- **Security**: Fix path traversal via legacy consent token filename, TOCTOU race conditions in consent file verification, and TOCTOU race in encrypted DB open (#283).
- **Security**: Fix doctor command revealing sensitive environment variables, send_reply swallowing KeyboardInterrupt, SQL injection in repository list_replies, and projection.py silently dropping events (#300).
- **Security**: Encrypt existing plaintext DB when SYMERASEME_ENCRYPT_DB=1 (#336).
- **Fix**: Encrypted DB silently discards all writes — use content hash instead of PRAGMA data_version (#344).
- **Fix**: Broker fallback, consent timing, orphan strings, IMAP errors, and doctor redaction tests (#310).
- **Fix**: CliResult envelope, env var redaction, scheduler escaping, and retry docs (#318).
- **Fix**: SIGTERM handler may recursively trigger itself, Windows compatibility gap in secure temp directory creation (#270).
- **Fix**: Orphaned WAL files from encrypted DB temp files not scavenged after crash (#283).
- **Fix**: SIGTERM handler double-calls atexit-registered cleanup, orchestrator deprecation warning fires at import time (#284).
- **Fix**: LLM PII consent check that fails open on unreadable consent file, pin all GitHub Actions workflow steps to full commit SHAs (#328).
- **Fix**: Persistent broker cache not invalidating on YAML edits in subdirectories (#328).
- **Fix**: Skip DB re-encryption on close when no writes occurred (#328).
- **Fix**: Compile JSON Schema once for broker validation instead of per-file (#328).
- **Fix**: Lower default logging level from INFO to WARNING in CLI (#328).
- **Fix**: Add top-level --version flag to CLI (#328).
- **Fix**: Restrict OAuth2 CSRF state file permissions to 0600 (#328).
- **Refactor**: Extract repository layer (campaigns, dashboard, deadlines, events, inbox, manual_tasks, replies, requests) (#271).
- **Refactor**: Extract batch, config, execution, planning, inbox, and exceptions modules from orchestrator (#259, #271).
- **Refactor**: Migrate render_error call sites in services to CliResult(success=False) (#311).
- **Refactor**: Hoist function-local render_error imports to module level (#305).
- **Refactor**: Replace two-query pattern in list_replies with single LEFT JOIN (#284).
- **Refactor**: Limit _prepare_batch to fetch only batch_size rows from database (#284).
- **Refactor**: Build broker ID index from filenames instead of parsing all YAML on cold start (#284).
- **Perf**: Use meta-only YAML parse on cold-cache filter path in load_all_brokers (#312).
- **Perf**: Inbox list fetches envelopes one-by-one — replace with single ranged IMAP fetch (#344).
- **Perf**: PBKDF2 with 600k iterations adds ~0.5s startup overhead for zero security benefit (#336).
- **Feat**: Add web-form fallback adapter for brokers without Playwright support (#260).
- **Feat**: Add doctor command with redaction of sensitive environment variables (#260).
- **Feat**: Add --output json support for several commands (#270).
- **Feat**: Centralize default directory configuration and add writeability checks (#260).
- **Feat**: Remove deprecated top-level CLI shims (execute, tick, status) (#260).
- **Docs**: Add comprehensive AI agent integration support for 10 agents (#229).
- **Docs**: Add scripts/setup-agents.sh for automated agent setup (#229).
- **Chore**: Bump trufflesecurity/trufflehog from 3.95.3 to 3.95.5 (#285).

## [v0.2.0] – 2026-06-01

- Hardened encrypted database storage with per-file salts, safer temporary files, automatic V1-to-V2 migration, and reduced PBKDF2 overhead.
- Improved consent token handling with hashed filenames, atomic `0o600` file creation, and `--consent-file` / `SYMERASEME_CONSENT_FILE` support.
- Fixed batch execution failures, dashboard packaging and permissions, request-event indexing, and campaign dashboard query performance.
- Added profile-aware batch templating, jurisdiction-aware PII scrubber coverage, quieter verbose logging, and faster registry link checks.
- Added Homebrew installation documentation and corrected installation/repository links.
- Refactored scheduler, report generation, service handlers, LLM clients, and registry loading for better maintainability and cold-start performance.

## [v0.1.4] – 2026-05-28

- release: v0.1.4 (#154)

- ci: add check for raw typer.echo error emissions (+3 more) (#153)

- Security fixes: PKCE, DB encryption, PII scrubber, and render_error refactor (+8 more) + merge conflict resolution (#152)

- Separate identity key creation from decryption paths (+2 more) (#139)

- SQL string interpolation fix and 4 more (#129)

- chore(deps): bump actions/checkout from 4 to 6 in /.github/workflows (#122)

- chore(deps): bump actions/setup-python from 5 to 6 in /.github/workflows (#121)

- chore(deps): bump astral-sh/setup-uv from 5 to 7 in /.github/workflows (#120)

- chore(deps): bump actions/github-script from 7 to 9 in /.github/workflows (#119)

- chore(deps): bump peter-evans/create-pull-request from 6 to 8 in /.github/workflows (#123)

- Add CLI help panels, consolidate SMTP, extract render logic, optimize registry loading (+3 more) (#118)

- docs: add terminal demo screenshot to README (#106)

- fix: enable Jinja2 autoescape for defense-in-depth against template injection (#115)

- ci: enforce frozen lockfile in CI and publish workflows (#116)

- test: add integration test suite for CLI-to-event-store path (#117)

- Enable admin bypass protection on main (#107)

- ci: allow manual workflow_dispatch for PyPI publish


## [v0.1.3] – 2026-05-26

- chore(release): bump version to 0.1.3 for PyPI release under new name

- Add GitHub audit report and fix README URLs

- refactor!: rename package from openeraseme to symeraseme

- feat(llm): add generic multi-provider LLM support (#101)


## [v0.1.2] – 2026-05-22

- chore(release): bump version to 0.1.2

- fix: gate no-AAD decryption fallback behind header version check (+8 more) (#100)

- ci: fix TruffleHog secrets-scan failing on push to main

- Consent token files lack restrictive file permissions (+1 more) (#90)

- registry: add 675 new data brokers from research

- fix: update all broker registry entries to use ccpa-deletion template

- fix: rename phantom ccpa-art1798 template to ccpa-deletion in sync script and docs

- docs: update CONTRIBUTING.md integration test description

- fix: add missing __init__.py to llm package

- fix: align __version__ with pyproject.toml (0.1.1)


## [v0.1.1] – 2026-05-21

- chore(release): v0.1.1

- Fix CI failures: remove duplicate broker IDs and fix invalid YAML entries

- Add automated registry maintenance system

- Add metadata fields to all broker entries

- Add 561 new US data broker YAML definitions from state registries

- Security: fix 5 code-scanning alerts (#78)

- Update SECURITY.md (#77)

- chore(pyproject): add project URLs for PyPI sidebar

- style(tests): apply ruff format and remove unused imports

- chore(repo): tighten .gitignore and add audit report


## [v0.1.0] – 2026-05-21

_No conventional commits found._
