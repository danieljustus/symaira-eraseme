# SQLite Event Store Contract

**Status:** pinned · **Schema version:** `2` (PRAGMA user_version) · **Scope:** milestone v1.0.0 (Go port)

The Python/Go names and migration notes below preserve the historical contract,
not an active Go development dependency. The current implementation is Rust;
the Go sources are retained in immutable Git history. Current Rust checks are
listed in §6 and [CONTRIBUTING.md](../CONTRIBUTING.md#testing). Historical
milestone limitations below do not describe the current Rust acceptance state;
see the [migration ledger](migration/go-to-rust.md).

This document specifies the on-disk format of the Symaira EraseMe event
store so the Go port can read and write the same database files used by the
pre-cutover implementation. The archived implementation is available at the
`python-final` tag. The golden fixture
(`tests/fixtures/event-store/golden-campaign.db` + `golden-projection.json`)
is the executable part of this contract: the Go projection must reproduce
the exact JSON from the exact SQLite file.

## 1. Database file

- SQLite 3, one file: `~/.local/share/symeraseme/symeraseme.db`
  (`SYMERASEME_DB_DIR` overrides the directory, `SYMERASEME_DATA_DIR` the
  base). The Go port must accept the same two env vars.
- `PRAGMA user_version = 2` marks the schema version (bumped from 1 to 2 with
  the introduction of `imap_state` for persistent IMAP high-water mark tracking).
  `InitSchema()` runs migrations idempotently and refuses to operate on a newer
  schema version.
- **Timestamps are UTC text** in one of three parseable forms (see
  `core/datetime_utils.py`):
  - `%Y-%m-%dT%H:%M:%S` (no tz — interpreted as UTC)
  - `%Y-%m-%dT%H:%M:%S%z`
  - `%Y-%m-%d %H:%M:%S` (SQLite `datetime('now')` output)
  Rules: stored via `datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%S")` for
  events; column defaults use `datetime('now')` (space separator). Both are
  valid; parsers must accept all three.
- No foreign-key enforcement beyond declaration (`PRAGMA foreign_keys` is
  not enabled by default; the app relies on application logic).

## 2. Tables involved in the event-sourced path

### campaigns

| Column | Type | Notes |
|---|---|---|
| `id` | TEXT PRIMARY KEY | campaign identifier |
| `created_at` | TIMESTAMP NOT NULL | default `datetime('now')` |
| `kind` | TEXT NOT NULL | default `'initial'` |
| `notes` | TEXT | nullable |

### removal_requests

| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PRIMARY KEY AUTOINCREMENT | request id, referenced everywhere |
| `broker_id` | TEXT NOT NULL | registry broker id |
| `channel` | TEXT NOT NULL | default `'email'`; values `email` / `web_form` in practice |
| `campaign_id` | TEXT NOT NULL | FK to campaigns.id |
| `created_at` | TIMESTAMP NOT NULL | default `datetime('now')` |
| `jurisdiction` | TEXT NOT NULL | e.g. `US`, `DE`, `EU` … (closed enum of registry contract) |
| `template_id` | TEXT NOT NULL | default `''`; `ccpa-deletion` / `gdpr-art17` in practice |
| `identity_snapshot_hash` | TEXT NOT NULL | default `''`; sha-256 of the identity snapshot used |

### request_events (the append-only log)

| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER PRIMARY KEY AUTOINCREMENT | **global** event id (not per request) |
| `request_id` | INTEGER NOT NULL | FK to removal_requests.id |
| `occurred_at` | TIMESTAMP NOT NULL | business time of the event (may be backdated) |
| `recorded_at` | TIMESTAMP NOT NULL | ingestion time |
| `event_type` | TEXT NOT NULL | closed append catalogue, §3; historical rows may contain future values |
| `payload_json` | TEXT NOT NULL | `'{}'` default; JSON object of event-specific fields |
| `source` | TEXT NOT NULL | `system` / `inbox` / `user` / `scheduler` |

Ordering rule for replay: `ORDER BY occurred_at ASC, id ASC` — the id
tie-breaker makes same-instant events deterministic.

### request_state (the projection)

| Column | Type | Notes |
|---|---|---|
| `request_id` | INTEGER PRIMARY KEY | FK |
| `current_status` | TEXT NOT NULL | derived, §4 |
| `last_event_id` | INTEGER NOT NULL | max replayed event id |
| `last_event_at` | TIMESTAMP | occurred_at of last event |
| `sent_at` / `acknowledged_at` / `resolved_at` | TIMESTAMP | set by SENT / ACK / CONFIRMED·REJECTED_FINAL |
| `deadline_at` | TIMESTAMP | SENT + payload `expected_response_days` |
| `next_action_at` | TIMESTAMP | used by tick engine; always settable by caller code (never by events themselves) |
| `reminders_sent` | INTEGER NOT NULL | from REMINDER_SENT payload `count` (or 1) |
| `escalation_level` | INTEGER NOT NULL | DEADLINE_REACHED→1, DPA_COMPLAINT_DRAFTED→2 |

The projection is **derived, not authoritative**: `RebuildState` replays
the log and recomputes every column; `UpsertState` writes it;
`append_event_and_project()` writes event+projection atomically in one
transaction. `rebuild_all_states()` rebuilds dirty rows in chunks of 100.
The golden fixture ships with an **empty** `request_state` on purpose.

### imap_state (schema v2)

| Column | Type | Notes |
|---|---|---|
| `host` | TEXT NOT NULL | `<login name>@<IMAP server hostname>`, the hostname alone in rows of the Go version (compound PK) |
| `folder` | TEXT NOT NULL | IMAP folder name (compound PK) |
| `uid_validity` | INTEGER NOT NULL | folder UIDVALIDITY |
| `last_uid` | INTEGER NOT NULL | highest processed UID (default 0) |
| `updated_at` | TIMESTAMP NOT NULL | default `datetime('now')` |

Persists the UID high-water mark for inbox polling. UIDVALIDITY changes trigger a cold re-scan.

## 3. Event type catalogue

Closed set (validation in `core/events.py` `EVENT_TYPES`):

`PLANNED, SENT, SEND_FAILED, BOUNCE, AUTORESPONDER, ACK, VERIFICATION_REQUESTED, VERIFICATION_PROVIDED, HUMAN_ACTION_REQUIRED, CONFIRMATION_LINK_CLICKED, REPLY_DRAFTED, REBUTTAL_SENT, REMINDER_SENT, DEADLINE_REACHED, DPA_COMPLAINT_DRAFTED, DPA_COMPLAINT_FILED, CONFIRMED, REJECTED_FINAL, RE_SCAN_TRIGGERED, NOTE_ADDED`

Payload fields observed/used by the projection (all optional JSON):

- **SENT**: `expected_response_days` (int, default 30 — drives `deadline_at`), `broker_id`
- **REMINDER_SENT**: `count` (int — `reminders_sent = payload.count or 1`)
- **PLANNED**: `campaign_id` (informational)
- **ACK**: `message_id` (informational)
- others: informational `via`, `reason`, `authority`, `broker_id`, `campaign_id`

Unknown event types or sources must be rejected on append (`ValueError`). A
parseable historical row with an unknown `event_type` is retained during
replay: it advances `last_event_id` and `last_event_at`, but makes no status
transition or event-specific state change. This preserves the Go oracle's
forward-compatible fold. Rows that cannot be parsed (for example, malformed
timestamps or payloads) are logged and skipped entirely (see §7).

## 4. Status transition function

| Event | → current_status |
|---|---|
| PLANNED | PLANNED |
| SENT | AWAITING_ACK |
| SEND_FAILED | SEND_FAILED |
| BOUNCE | BOUNCE |
| ACK | ACK |
| AUTORESPONDER | AWAITING_ACK |
| VERIFICATION_REQUESTED | AWAITING_USER_ACTION |
| VERIFICATION_PROVIDED | AWAITING_RESPONSE |
| HUMAN_ACTION_REQUIRED | AWAITING_USER_ACTION |
| CONFIRMED | CONFIRMED |
| REJECTED_FINAL | REJECTED_FINAL |
| CONFIRMATION_LINK_CLICKED | CONFIRMED |
| REBUTTAL_SENT | AWAITING_RESPONSE |
| REMINDER_SENT | AWAITING_ACK |
| DEADLINE_REACHED | OVERDUE |
| DPA_COMPLAINT_DRAFTED | ESCALATED |
| DPA_COMPLAINT_FILED | DPA_FILED |
| RE_SCAN_TRIGGERED | RE_SCAN_DUE |
| NOTE_ADDED | (no change) |

Side effects per event during replay:
- Every parseable row, including an unknown event type, first sets
  `last_event_id` and `last_event_at`.
- SENT → `sent_at = occurred_at`, `deadline_at = occurred_at + expected_response_days` (days)
- ACK → `acknowledged_at = occurred_at`
- CONFIRMED / REJECTED_FINAL → `resolved_at = occurred_at`
- REMINDER_SENT → `reminders_sent = payload.count or 1`
- DEADLINE_REACHED → `escalation_level = 1`
- DPA_COMPLAINT_DRAFTED → `escalation_level = 2`

Replay is a fold left-to-right over `ORDER BY occurred_at ASC, id ASC`;
later events overwrite earlier statuses (no monotonicity check).

## 5. Encryption envelope (highest-risk parity area)

The whole database file may be encrypted at rest when
`SYMERASEME_ENCRYPT_DB` is `1|true|yes`. **The file format is standard
Fernet (AES-128-CBC with PKCS7 padding and HMAC-SHA256 over the Fernet
frame, URL-safe base64 encoded), not raw SQLite**.

Three header versions exist; current write version is **V3**:

| Version | Header | Layout after header |
|---|---|---|
| V1 (legacy, still readable) | `SYMERASEME_ENCv1\n` (17 bytes) | Fernet token only (no salt in file); uses fixed PBKDF2 salt |
| V2 | `SYMERASEME_ENCv2\n` (17 bytes) + 16-byte random salt | Fernet token, key = PBKDF2-HMAC-SHA256(master, salt, 600_000) |
| V3 (current) | `SYMERASEME_ENCv3\n` (17 bytes) + 16-byte random salt | Fernet token, key = HKDF-SHA256(master, salt=salt, info=`symeraseme-db-encryption-v3`) |

Standard Fernet token layout:
- URL-safe base64 encoded string of:
  `Version (0x80, 1 byte) || Timestamp (8 bytes uint64 BE) || IV (16 bytes) || Ciphertext (AES-128-CBC, PKCS7 padded) || HMAC-SHA256 (32 bytes)`
- Key layout (32 bytes):
  `signing_key = key[:16]` (HMAC-SHA256 over frame)
  `encryption_key = key[16:]` (AES-128-CBC)
- Backward compatibility: Go also retains safe read compatibility for
  accidental legacy Go payloads (unencoded AES-256-GCM + outer HMAC), and
  transparently migrates them to standard Fernet V3 on open/write.

Key derivation:
- master key = 32-byte identity master key (keyring/OS keychain, never on
  disk unencrypted).
- V1/V2: `PBKDF2-HMAC-SHA256(password=master, salt=fixed-or-random(16), iterations=600_000, dklen=32)` → URL-safe base64 → Fernet key.
- V3: `HKDF-SHA256(ikm=master, salt=random(16), info="symeraseme-db-encryption-v3", length=32)` → URL-safe base64 → Fernet key.
- V1 has no per-file salt (fixed `symeraseme-db-encryption-v1`); V2/V3 draw `secrets.token_bytes(16)` per write.

Migrations on open (transparent, log only):
- V1 file → `_migrate_v1_to_v2` → `_migrate_v2_to_v3` (or direct V1→V3 in Go)
- V2 file → `_migrate_v2_to_v3`
- Legacy accidental Go V3 file → migrate in place to standard Fernet V3
- `SYMERASEME_ENCRYPT_DB=true` with an existing plaintext database → acquire
  the database lock, checkpoint and close SQLite, then atomically replace the
  canonical file with V3 ciphertext before opening a private decrypted copy.
- `SYMERASEME_ENCRYPT_DB=false` with an existing encrypted database → resolve
  the existing identity key without creating one, authenticate/decrypt the
  envelope, and atomically replace it with plaintext. A missing/wrong key or
  failed replacement leaves the existing canonical data recoverable.

Encrypted-file detection: file begins with the V1 header **or** `V2/V3
magic + salt` prefix. Decrypted copies live below the current user's cache
directory in `symeraseme/database/`, with 0700 directories and 0600 files
(POSIX modes on macOS and Linux).
`SYMERASEME_ENCRYPT_DB=0` → plain SQLite file. Unset → a new database is a plain
SQLite file, an existing one keeps its mode.

Close lifecycle and failure semantics:
- Production stores opened through configured storage hold the sibling database
  lock for their full lifetime in both plaintext and encrypted modes. A mode
  transition therefore cannot replace the canonical database while another
  configured process still has writable SQLite/WAL handles.
- `OpenEncrypted` associates the returned `Store` with its encrypted path.
  Calling `Store.Close()` is therefore the normal safe shutdown path: it
  checkpoints the WAL, closes SQLite, atomically writes the encrypted V3
  replacement, syncs the containing directory after rename, and removes the
  decrypted temp plus its `-wal`/`-shm` siblings.
- `plan execute` writes the encrypted file after every request, not only at
  `Store.Close()`. An interrupted batch therefore remembers what it has sent.
- A process that is stopped before `Store.Close()` leaves its decrypted temp
  behind. Opening an encrypted store removes such temps once they are older
  than 300 seconds and no live process holds their sibling lock, which is
  taken before the temp is created. Changes that were never written to the
  encrypted file are lost with the temp.
- `Store.CloseAt(path)` is the explicit equivalent when the encrypted path is
  supplied by the caller. It is safe to use instead of `Close`; the APIs do
  not recurse or double-close. `Store.Close()` on a plain `Open` store only
  closes SQLite and does not encrypt.
- `FinaliseAll` safely finalizes registrations made by `OpenEncrypted` by
  checkpointing and closing their owning stores before reading their temp
  files. Low-level `RegisterTemp` is only for an already-closed database.
- If checkpoint, close, encryption, atomic replacement, directory sync, or
  cleanup fails, the replacement is not treated as finalized and registered
  recovery state is retained. Plain-file WAL siblings are removed only after
  encryption succeeds; an encryption failure leaves them untouched.

Field-vs-blob scope: encryption is **whole-file**, not per-field. The Go
port implements the standard V3 write path (random salt, HKDF, standard Fernet
token construction). Python↔Go is the corrected interoperability oracle;
Rust interoperability remains gated by Phase 4 and the CRY rows in
`docs/rust-port-contract-matrix.md` and is not claimed by this Go milestone.

## 6. Golden fixture usage

```
tests/fixtures/event-store/
  golden-campaign.db        committed SQLite file, request_state EMPTY
  golden-projection.json    expected rebuilt projections (keyed by request id)
```

The golden fixtures are maintained as committed data. For the current Rust
implementation, run these tests from the repository root:

```bash
cargo test -p symeraseme-core --test sqlite_contract --test projection_contract --locked
```

`crates/symeraseme-core/tests/projection_contract.rs` copies the committed
database and checks the rebuilt JSON bytes and persisted SQLite projections.
Use `make rust-gate` for the complete Rust suite; the focused command is not a
replacement for encryption, native-platform or release acceptance.

Historical Go conformance: `internal/eventstore/conformance_test.go`, retained
in Git history, ran with `go test ./internal/eventstore/...`:
1. copies the golden DB to a temp path, opens it with the Go store, rebuilds
   state per request, and compares **exactly** against `golden-projection.json`;
2. asserts `request_state` is empty before rebuild (projection is derived);
3. asserts the fixture covers CONFIRMED / REJECTED_FINAL / ESCALATED paths +
   deadline derivation + reminder counter + escalation level.

The Go conformance test replays the same file and must produce the same
JSON bytes.

The DB-007 unknown-replay regression uses a temporary database created through
the production Go store path. It inserts the historical unknown row directly
only because append-time validation must reject that value; no hand-authored
committed golden fixture is needed.

## 7. Implicit behaviours (traps for the port)

- `datetime('now')` defaults are UTC but space-separated; the Go parser accepts
  both space- and `T`-separated timestamps.
- Replay ordering uses `(occurred_at, id)`; payload `null`/`''` must be
  treated as `{}`.
- Unparseable timestamps or payloads during replay are logged and skipped by
  the Go projection (never aborting the rebuild).
- A parseable unknown `event_type` is not skipped wholesale: it advances
  `last_event_id` and `last_event_at`, while leaving `current_status` and all
  event-specific fields unchanged. Append-time validation remains strict.
- `next_action_at` is never written by events; it is tick-engine bookkeeping
  and may be any value.
- `request_state.reminders_sent` default is `0`; first REMINDER_SENT with no
  `count` payload sets it to `1`.
- AUTOINCREMENT ids are global across requests; do not assume per-request
  sequencing.
- `SOURCE` validation is on append only; replay ignores sources.
- The `request_state` table also receives `INSERT OR REPLACE` from
  `upsert_state` with **11 named columns in a fixed order** — the Go port
  must match column-for-column (missing `next_action_at` insert would
  reorder silently).
