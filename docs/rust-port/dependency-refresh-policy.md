# Frozen-capture dependency refresh policy

Decision for #1188: retain strict current-input dependency binding. Candidate
changes to dependency versions, checksums or generator inputs require genuine
new native captures before frozen-reader acceptance. The existing allowance
for the four local release-version labels is unchanged.

## Refresh procedure

1. Freeze a clean candidate commit including the proposed dependency update.
   Dispatch Rust CI on that exact branch with `capture_frozen_oracles=true`.
   The existing producers capture actual Go 1.26.6 service and process results
   on the supported targets: macOS arm64 (`macos-15`), Linux amd64
   (`ubuntu-24.04`) and Linux arm64 (`ubuntu-24.04-arm`). The capture snapshot
   is the candidate plus the retired producer files byte-identical to
   `22615ae`, with the capture workflow and script of the previous snapshot tag
   and only the candidate constant changed; keep it reachable with the tag
   `frozen-go-captures/dependency-refresh-<revision>`.
2. Preserve the raw artifacts and GitHub artifact IDs, ZIP digests, run ID and
   full source revision. Validate every applicable target/family, recorded
   source and generator bytes, native build identity and complete cases before
   selecting the new capture. Historical originals remain retained under
   their original provenance; never relabel an old result as the new commit.
3. Deliberately update the selected fixture and independently reviewed digest
   anchors from verified new bytes. Preserve all existing rejection controls
   and the strict `go_source_pin::assert_current_matches_archive` rule.
4. Verify frozen readers without Go and the full native acceptance matrix on
   the refreshed candidate. A capture/upload may succeed while old readers
   fail; that is preparation, not acceptance. The dependency PR remains
   unmergeable until refreshed readers and exact-head gates pass.

No separation of historical oracle provenance from candidate dependencies,
assertion relaxation, automatic fixture approval, release publication or Go
retirement is authorized by this policy.

## Initial refresh

The first candidate includes the complete lockfile change proposed by
Dependabot PR #1185, including signal-hook 0.4.4 to 0.4.5 and its recorded
Windows dependency-resolution changes. Genuine captures are retained from
Rust CI run `37796278728` and HTTP auxiliary run `37796706488`, both bound to
`411b5c10eb041f0233e0e86710a3dd733b0012e2`. Refreshed candidate native acceptance
remains pending; this document alone is not evidence of executed native tests.

## Publication privacy derivation

The retained native grant captures contain randomly issued local consent
identifiers. All six captures revoke their isolated grants and record an empty
final grant store, but archived issuance and consent-record copies still contain
those identifiers. Publish privacy-derived genuine captures, not raw copies.

`scripts/derive_frozen_grant_privacy.py` consumes the independently reviewed
selection and requires its explicit SHA-256. It replaces only the two random
grant identifiers per native target with same-length public test identifiers,
consistently updating revoke arguments, issuance/list outputs, consent-record
tokens, token-derived filenames and dependent frame digests. Recursive JSON
checks preserve keys, types, case counts, commands, times, modes, source/build
identities and all other behavior-relevant values. Non-grant bytes are unchanged.
It rejects altered input digests and emits original/derived hashes and changed
JSON paths in `privacy-derivation.json`; original capture ZIPs, selected raw bytes
and historical repository fixtures remain unchanged. This publication step does
not approve native replay or relax the strict Cargo-lock/source-binding rule.

The initial derivation starts from capture commit
`411b5c10eb041f0233e0e86710a3dd733b0012e2` and reviewed selection digest
`e5d75af3feeebcc7cff13dbbdf65493bc0c03c38147119412823f0e63314ea31`.
The 202 selected files include 54 privacy-changed grant files and 148 unchanged
files. Independent publication review approved these exact derived bytes and
the twelve reader proposals before integration. The committed sidecar is
`tests/fixtures/go-frozen/refresh-411b5c10/privacy-derivation.json`, SHA-256
`b863b850df548f745ecd68967c52fc0fb4f74cfb4cd53ed59f09fe74ee9b94c0`.
It records each artifact ID, ZIP digest, original member, native target and
original/derived file digest. Raw ZIPs remain retained outside the repository.
Publication privacy approval does not clear the unchanged frozen/native
acceptance gates, which must execute on the integrated candidate.

## Capture product version override (#1330)

Maintainer decision (2026-11-23): since #1295 the Rust MCP `initialize` result
reports `serverInfo.version` as the workspace version, while the retired Go
server reports `"dev"`. The frozen readers handle this through the explicit
`post_cutover_1295` transform; the retired live comparators that a capture
snapshot runs do not. A capture snapshot therefore changes exactly one product
literal: `version: env!("CARGO_PKG_VERSION"),` in
`crates/symeraseme-cli/src/mcp/protocol.rs` becomes `version: "dev",`. The
capture workflow's identity check derives the expected file from the candidate
by that single replacement and rejects any other product difference. Go
observations are unchanged, the product candidate keeps its real version, and
the frozen readers keep checking the real product. This override is not an
assertion relaxation for any other field.

## Capture comparator override (#1335)

Maintainer decision (2026-11-27): chrono is replaced with `time`, so the
candidate's `Cargo.lock` no longer contains chrono. Three retired live
comparators that a capture snapshot restores from `22615ae` still call chrono
and would not compile: `crates/symeraseme-cli/tests/plan_execute_live_process.rs`,
`crates/symeraseme-cli/tests/mcp_http_headers_process.rs` and
`crates/symeraseme-core/tests/campaign_smtp.rs`. For a candidate without chrono
in `Cargo.lock`, the snapshot ports only those chrono calls to `time`.
`scripts/capture_overrides.json` lists every edit as an exact `old`/`new` pair
with its occurrence count in the `22615ae` file; nothing else in those files may
differ, and the Go observations are unchanged.

The same table is the single source for every check:
`scripts/derive_capture_snapshot.py` writes the ported files and, on the first
chrono-free snapshot, inserts the matching check into the predecessor capture
workflow (later snapshots inherit it); the workflow's identity check reads the
table from the candidate commit; `scripts/import_capture_refresh.py` accepts an
`archived_generators` digest change for the files of the table only from the
`22615ae` entry, or the entry with the edits of the predecessor's candidate, to
the ported entry; and
`go_source_pin::assert_retired_generator_matches_archive` accepts exactly the
`22615ae` bytes or those bytes with the table applied. No other assertion is
relaxed.

Since 2026-12-30 the table also carries two contract changes that came after Go
and that the frozen readers already expected. Without them a snapshot stops at
its first comparator (run `52725150990`, candidate `17b5910b`):

- #1484: `plan_execute_live_process.rs` expects the product's own text where Go
  said that `email_sender` is required.
- #1477: `triage_native_process.rs` expects the letter where Go printed only
  `success`. The frozen reader still compares the whole letter.

A later change of a text that a retired comparator checks needs an entry here in
the same commit. Running the comparators once on a Mac before the tag is pushed
shows a missing entry without hosted runners.

## Lock-binding decision (#1263)

The strict whole-`Cargo.lock` binding in `go_source_pin::assert_current_matches_archive`
is retained after Go retirement. Narrowing to a named input set was evaluated and
not adopted: the Rust producers import dependencies whose versions can shape
recorded bytes, and no provable reachability closure exists. Full record and
reviewer checklist: `docs/rust-port/decisions/1263-lock-binding.md`.

## Supported-target binding (#1282)

Maintainer decision (2026-11-06): dependency refreshes bind to the supported
targets only, macOS arm64, Linux amd64 and Linux arm64 (#1274). Windows and
macOS Intel are no longer supported, and the product source no longer builds
for Windows after #1281.

- Every existing Windows and macOS Intel record stays unchanged as historical
  evidence under its original provenance. Readers no longer require new
  records for those targets; the latest refresh carries the three supported
  targets only, and an unsupported host has no record and cannot receive a
  cached answer.
- The strict whole-`Cargo.lock` binding (#1263) and every rejection control
  are unchanged for the supported targets.
- `refresh-433622f6` is the last six-target refresh. `refresh-fc446060` is the
  first three-target refresh: capture snapshot
  `fc446060e4346a5896b2c80f5788a5a92be58992` (tag
  `frozen-go-captures/dependency-refresh-fc446060`) for product candidate
  `640b26152d4961decc510f5de2c60d46636a35c8`. Its lockfile drops the unused
  Windows-only `schannel`/`windows-sys` edges and moves `rusqlite` 0.40.2 to
  0.41.1 (`libsqlite3-sys` 0.39.1, RUSTSEC-2026-0459, #1291) through corekit
  `b72cbc5`. Capture run `42726667101`; artifacts `13723637089` (macOS arm64),
  `13723482097` (Linux amd64) and `13722148769` (Linux arm64) match their API
  digests and yield the 48 records of the predecessor's three-target
  inventory, imported byte for byte. Against the earlier, never merged capture
  `c129252f` (run `42198638836`) the records differ only in source revision,
  build info, the `Cargo.lock` digest, timestamps (HTTP `Date`, SMTP headers,
  elapsed times) and Go map order in one provider list.

- `refresh-2a7a5c1f` captures candidate `84b375d5a79a52a9aa3f126c0c39845b3debbd5f`
  at snapshot `2a7a5c1fe6ca1fcf7ffa73ad659eaacba1e7b5ca` (tag
  `frozen-go-captures/dependency-refresh-2a7a5c1f`), run `42865070685`;
  artifacts `13787482743` (macOS arm64), `13786888468` (Linux amd64),
  and `13786663104` (Linux arm64). The Go module pseudo-version change in
  embedded build info is permitted source-revision volatility: Go derives it
  from the revision, commit time, and nearest reachable tag (`v0.15.1` was
  tagged after the preceding capture).

- `refresh-a8eda4f7` captures candidate `7bd59fdec75f1b37d4559f21c9a828d1f6cd8793`
  at snapshot `a8eda4f77ce938c32d18dbad7d45de148b7d0482` (tag
  `frozen-go-captures/dependency-refresh-a8eda4f7`), run `45187451089`;
  artifacts `14824592142` (macOS arm64), `14824297614` (Linux amd64), and
  `14823123888` (Linux arm64). It is the first snapshot with the #1330
  version override. Its workflow installs Rust 1.98.1 next to 1.98.0 because
  the candidate's native host agent is built with `rustc +1.98.1` (#1334). The
  48 records match the predecessor's inventory and differ only in source
  revision, temporary build paths, the `Cargo.lock` digest, HTTP `Date`
  headers, ephemeral SMTP ports, elapsed times and Go map order in one provider
  list.

- `refresh-5f5b27a2` captures candidate `5f5b27a2802395596dbb59b0362bc7fd71ed9b4a`
  at snapshot `17c7d69658eeb22c4ac96a3c0d4facfb6a372274` (tag
  `frozen-go-captures/dependency-refresh-5f5b27a2`), final run `45943116789`;
  the initial dispatch `45932990438` was cancelled after its macOS runner
  stayed queued and its Linux jobs were superseded. Artifacts `15173993674`
  (macOS arm64, `sha256:fc5c42b3101ec662e74d85dd7a1e93e09206bc2e5b396137a4cced1e58266360`),
  `15173656654` (Linux amd64,
  `sha256:835e5618662d8a7dc3a062fcf7909eca6d3c9219da2ed2aaed728d75f74de15a`),
  and `15173696597` (Linux arm64,
  `sha256:2301c547bdbadcec30f031e964d19c8c425846733761852dab24aba07e36c6d4`)
  match their GitHub API digests. The snapshot keeps the #1330 version override
  and the #1334 Rust 1.98.1 install; only the candidate constant changes. The
  48 records match the predecessor's three-target inventory and source/generator
  file sets and differ only in source revision (including the embedded Go
  pseudo-version and `vcs.revision`/`vcs.time`), temporary Go build paths, the
  `Cargo.lock` digest and bytes, HTTP `Date` headers, ephemeral SMTP ports and
  derived raw-response/stdin bytes, elapsed times, and Go map order in one
  provider list.

- `refresh-711fd570` captures candidate `711fd570cfd31e093cf80b53520f8692196131c2`
  (CoreKit crates v0.28.0, the cargo minor-patch group from #1346 and keyring
  4.2.0 for #1352) at snapshot `09d8269371cbd3111c8b6584a402caa8ff6ce6df`
  (tag `frozen-go-captures/dependency-refresh-711fd570`), run `46044225920`;
  artifacts `15221059287` (macOS arm64,
  `sha256:7fd0b75d66203f9fab8258734ce49906358cbe23aa7c95918191ae60d3f7e99e`),
  `15222320066` (Linux amd64,
  `sha256:83dee43d894f231b7322918b2f5d4a9181f872a78d567f02a54223352be24579`)
  and `15221608520` (Linux arm64,
  `sha256:65b4f1b79ad79dde7ee6bc8731db03a95751704efe6a1a0f111a3148ec6f3c33`)
  match their GitHub API digests. It is the first refresh prepared with
  `scripts/derive_capture_snapshot.py` and `scripts/import_capture_refresh.py`
  (#1345); the import report accepted only the documented volatile categories
  for all 48 records. An earlier snapshot for candidate `a44d3ac8`, which also
  replaced chrono (#1335), failed in run `46041520634` because three retired
  comparators that must stay byte-identical to `22615ae` still use chrono; its
  tag stays reachable as `frozen-go-captures/dependency-refresh-a44d3ac8`.
  The superseded CoreKit v0.27.0 snapshot `c9970318` (run `45921428609`) is
  kept as `frozen-go-captures/dependency-refresh-f09d6aa5`.

- `refresh-8dc0b7bb` captures candidate `8dc0b7bb91a60cab2409fa7c998875b6dcfbeef1`
  (chrono replaced with `time` 0.3.55, #1335) at snapshot
  `e0a4c294542b09f53ef8e8b7cd1585c574a8c365` (tag
  `frozen-go-captures/dependency-refresh-8dc0b7bb`), run `46067295620`;
  artifacts `15231198614` (macOS arm64,
  `sha256:6261b3cbecee6b4fa0d33baaf3657a0d2c50fd65448ba12637343721f3db4e22`),
  `15231766315` (Linux amd64,
  `sha256:48d39abf580a67ff24bd5821e0032e271955b2d914e1a57fc654f9b592be4eb8`)
  and `15232105319` (Linux arm64,
  `sha256:f20312416f12aea89d0c129df00cc89ea8d9bee61edb0d1d861d6dfb2ca5b38d`)
  match their GitHub API digests. It is the first snapshot with the #1335
  comparator override. The import report accepted the documented volatile
  categories for all 48 records plus 15 `archived_generators` digests of the
  three ported comparators, each moved from its `22615ae` entry to the entry
  of the reviewed edits.

- `refresh-9bc878c3` captures candidate `9bc878c3a90cbd684c93288258be833418bd4b55`
  (CoreKit crates v0.28.2 from Dependabot #1379) at snapshot
  `f5d1c740e71727e855fd34aee645d673c96a07ab` (tag
  `frozen-go-captures/dependency-refresh-9bc878c3`), run `46495888397`;
  artifacts `15417213145` (macOS arm64,
  `sha256:90991864ace4e276843e593e63d353b62c689747ba63dfc67825821cc44964bc`),
  `15414852499` (Linux amd64,
  `sha256:42fc67bfeed8ca059e60eb8b96e3ffe3dffd00e5142b49005e26b2526a25c955`)
  and `15413832912` (Linux arm64,
  `sha256:383cb2f873d8ad0605553a27a7a8f733b6c10730b2422c99db4e4a45fbb67455`)
  match their GitHub API digests. It is the first refresh whose predecessor
  (`refresh-8dc0b7bb`) already carries the #1335 comparator override;
  `derive_capture_snapshot.retired_paths` now accepts those ported producer
  bytes. The import report accepted only the documented volatile categories
  for all 48 records. The first snapshot for candidate `facfce74`
  (`9fbbff41`, run `46491151425`, tag
  `frozen-go-captures/dependency-refresh-facfce74`) failed with E0063: #1375
  had added a field to `EmailMessage`, which the retired comparator
  `campaign_smtp.rs` builds with its Go-era fields; the reply header now
  travels beside the struct.

- `refresh-3d56b7d0` captures candidate `3d56b7d08a7a0b053cd34859e2d186908d3a227e`
  (Dependabot #1390: `http` 1.6.0, `rustls` 0.23.47, `sha2` 0.11.3) at snapshot
  `4bfe4efc11bd7e45c83707463302ba95f0d1da77` (tag
  `frozen-go-captures/dependency-refresh-3d56b7d0`), run `47110515357`;
  artifacts `15722680663` (macOS arm64,
  `sha256:5eec76085d9945ce4bf7a9a38af31a9ebcfd984d7c5dd9b22e10fc4562244b79`),
  `15722395976` (Linux amd64,
  `sha256:59d4f05681b7dd68431e08e9896be496325a11e1c3bbed0440e118e4eba98b6b`)
  and `15722545823` (Linux arm64,
  `sha256:f7733891d36baef43a3c3f20597801b44dbf5db9561189401778b9075d30f2ab`)
  match their GitHub API digests. The candidate is the Dependabot head itself,
  based directly on `main` at `c2606c3f`. The import report accepted only the
  documented volatile categories for all 48 records, with the same per-category
  counts as `refresh-9bc878c3`.

- `refresh-84dc536c` captures candidate `84dc536cfb3df7a242ae13c719655b9ddb7172c7`
  (CoreKit crates v0.29.0 from Dependabot #1395 with the completed lockfile and
  `nix` 0.32.0, the version CoreKit's `symaira-core-fs` requires, so the
  workspace keeps a single `nix`) at snapshot
  `ca2932aca9dffaceda4aeaf2b70b60e82a92dc18` (tag
  `frozen-go-captures/dependency-refresh-84dc536c`), run `47131420424`;
  artifacts `15747232077` (macOS arm64), `15740820813` (Linux amd64) and
  `15739145372` (Linux arm64) match their GitHub API digests (recorded in the
  import report). The import report accepted only the documented volatile
  categories for all 48 records.

- `refresh-f10876af` captures candidate `f10876af26a435b08c553cbdb360a6af43cacf2f`
  (rustls 0.23.48 with the aws-lc-rs provider, #1420, and serde_json 1.0.157
  for RUSTSEC-2026-0649/0650, #1422) at snapshot
  `fb48b22b640c120037f8cf688f5ec49f91dee910` (tag
  `frozen-go-captures/dependency-refresh-f10876af`), run `47807540603`;
  artifacts `16056382052` (macOS arm64,
  `sha256:96d9c0c43f97119a05a664239ea39eec75a9bdfd3c6353f9a1c3cdff625d119d`),
  `16052814867` (Linux amd64,
  `sha256:f8f5b48500b39b7471eb4e54b36e2ed29553a297a16b3c84aab9eb0fc226ce5c`)
  and `16054516469` (Linux arm64,
  `sha256:59dfab63b20c82dce822b06bf51bcc2cfcbe0dc28bc084d5f5ed4f0d8599352a`)
  match their GitHub API digests. It is the first snapshot of the 1.100.1
  capture toolchain generation (#1423). The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-98bbc187` captures candidate `98bbc1870e89f0a1bb3313ea1caf50d013984e1a`
  (CoreKit crates v0.31.0 and rcgen 0.14.11) at snapshot
  `16c49f3ecae7ecb233265be77eeb376449c6f930` (tag
  `frozen-go-captures/dependency-refresh-98bbc187`), run `47882380677`;
  artifacts `16097181137` (macOS arm64,
  `sha256:d121779d77eacf3c5b84d70d945bc8833f157c57861009fc03c2af494621af97`),
  `16089305354` (Linux amd64,
  `sha256:80de26571c9aace46088277ce7c0cb4681a08f3ed1ec261b6361c3990a60a34e`)
  and `16086859714` (Linux arm64,
  `sha256:df9667f4c7c59a1380a6e1454c94381f138f484406ac78239f1a008d08504e2a`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-cbb18d50` captures candidate `cbb18d50085e2e6f6011681c5fe44cffa102f425`
  (hyper 1.13.1 and rcgen 0.14.12, Dependabot #1428) at snapshot
  `0ae903afd4e23ecac34f4af4dac5bcffc43b6813` (tag
  `frozen-go-captures/dependency-refresh-cbb18d50`), run `47929788939`;
  artifacts `16110085519` (macOS arm64,
  `sha256:756671de52be9a089909027ca34a0e78febca898abc14e677308a243154a2f57`),
  `16109446742` (Linux amd64,
  `sha256:42a81027971176d2c4f95c5fd091bd7457cf72f3974f83b613fb60704676acce`)
  and `16110355290` (Linux arm64,
  `sha256:8fc5b111d7fe687472541dab66ed27cf55b5de1e36c1fbd5c2d5e379bf202bd2`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-41043aff` captures candidate `41043aff737720d66daebc819d736a7b8e63e922`
  (CoreKit crates v0.31.2 and serde 1.0.230 for the withdrawn 1.0.229) at
  snapshot `c116cabf4a41c71cd28048dd940f9ac422073ecf` (tag
  `frozen-go-captures/dependency-refresh-41043aff`), run `48295014273`;
  artifacts `16280676148` (macOS arm64,
  `sha256:8b8e445e148529bdbf899e7767c9811c88c31f3d0b1b63d766b33a56d6197856`),
  `16280250279` (Linux amd64,
  `sha256:c1bbe29c5be501e1d150f4fc4eec83c76102c428ccea33f259a8d1f1cc5a9197`)
  and `16280585980` (Linux arm64,
  `sha256:6cfbffde127300fae3508e89a9c0244318cb71cdf7ac35020a411772cd747add`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records; the independent review
  found zero residual differences after masking source revision (including the
  embedded Go pseudo-version and `vcs.*`), the `Cargo.lock` digest, temporary
  build paths, HTTP `Date` headers and their raw-response bytes, ephemeral SMTP
  ports and their stdin bytes, elapsed times and the five-provider map order.
- `refresh-2c4e0ca8` captures candidate `2c4e0ca8cf4692640db09b3b82e2038662ecb6c6`
  (CoreKit crates v0.31.3 from Dependabot #1439, the cargo minor-patch group
  from #1442 and pin-project-lite 0.2.19 for the yanked 0.2.17, #1432) at
  snapshot `b3c3b01e94e3beec53213adc78c02dc6afae0f42` (tag
  `frozen-go-captures/dependency-refresh-2c4e0ca8`), run `49648369716`; the
  macOS job of attempt 1 was not acquired by a hosted runner and attempt 2
  captured it. Artifacts `16935057111` (macOS arm64,
  `sha256:69b85a8994920e18997f910229ab660f3f7492b8a7e421794d5a9578c26b9398`),
  `16930839995` (Linux amd64,
  `sha256:7f8ec6a8fb3dabd372ac5804aca6c089f4c4cb57d3daafa69d3a2d1e3f953006`)
  and `16930622896` (Linux arm64,
  `sha256:57827a03be0454480cbb88eb134be27f65ae77caf67c97e764fdfd338ad06059`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-93c7bb6e` captures candidate `93c7bb6e5fb74285842b97fb2f6842de17673ff9`
  (CoreKit crates v0.31.4 from Dependabot #1445; the release changes no Rust
  source) at snapshot `68ea247af36d61f6356242feb6ee7590ebbfeafc` (tag
  `frozen-go-captures/dependency-refresh-93c7bb6e`), run `51133035327`;
  artifacts `17580890431` (macOS arm64,
  `sha256:70b509ecbacce0456128d7665aafcad24a1c613d19da913281a0f021bba276f5`),
  `17577734250` (Linux amd64,
  `sha256:59e8197e9bb0ec27150f80e668fc14cd88ec38970500e9182b37b8263b10d303`)
  and `17578133600` (Linux arm64,
  `sha256:e8164c311c4292a7c20dd2552b7970a5a3ee8a5aeb4130e71e3390a8d44c10ac`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-29110de6` captures candidate `29110de64138f5bbcde28c4c9439ef71490f43a3`
  (zbus 5.19.1 for RUSTSEC-2026-0724) at snapshot
  `36aad37729890573e780b82590e78ced5855b9d3` (tag
  `frozen-go-captures/dependency-refresh-29110de6`), run `52238672440`; the
  macOS job of attempt 1 was not acquired by a hosted runner and attempt 2
  captured it. Artifacts `18029026290` (macOS arm64,
  `sha256:ef4e8542191475d9ce7b53cf0db7d167cde2dd0d51d000b60bf604e7fd2ca3a4`),
  `18027561157` (Linux amd64,
  `sha256:b72d45c223fc19a4c14debd990de0f84767f6f43c6013d7aa5bac18ceb2c7d33`)
  and `18026654215` (Linux arm64,
  `sha256:c638b8d86446d43ca686add537ac8415fde5d1be9d91d1e23bbee783aa8e4d59`)
  match their GitHub API digests. The import report accepted only the
  documented volatile categories for all 48 records.
- `refresh-b712c8fb` captures candidate `b712c8fbfe0cbc54904dfd64b4e3d3912e2d41c4`
  (zbus 5.19.2 and zvariant 5.15.2 for RUSTSEC-2026-0740/0741, and Dependabot
  #1496: hyper-util 0.1.23, flate2 1.2.0, signal-hook 0.4.7) at snapshot
  `890150305a623a952473243782b2fdc41b816e70` (tag
  `frozen-go-captures/dependency-refresh-b712c8fb`), run `52731935187`;
  artifacts `18233825428` (macOS arm64,
  `sha256:2f2d7583905bca7b4c9130f0d25edc33bd9e19854ea0d70daa10849afa6bc293`),
  `18232573304` (Linux amd64,
  `sha256:8f0a0dbdb33fe77a2116e94632d3bfc79a3cde2ee7c5e28789a04af1fce5e63c`)
  and `18231479946` (Linux arm64,
  `sha256:59ae3f49290351f72d98c745b71a2ecbf70e2afb5f9495ea51ccd30e0386adce`)
  match their GitHub API digests. It is the first refresh with the #1477 and
  #1484 comparator edits and with a changed support file in use:
  `interrupted_read.rs` (#1489). The import report accepted 15 such generator
  digests (six plan, six triage and three HTTP wire records) and otherwise only
  the documented volatile categories for all 48 records.

## Capture toolchain generation (#1423)

The capture snapshot keeps the predecessor's build toolchain (`cargo +1.98.0`
through `refresh-84dc536c`) while it satisfies the candidate's `rust-version`.
Since the Rust 1.100.1 pin the candidate declares `rust-version = "1.100"`, so
1.98.0 can no longer build it. `scripts/derive_capture_snapshot.py` then
retargets exactly the build toolchain to the candidate's `rust-toolchain.toml`
channel: the workflow's `cargo +<toolchain>` commands, its install line (the
build toolchain plus the native host agent's `+<toolchain>`, #1334) and the
capture script's single `'+<toolchain>'` argument. Nothing else in either file
changes; Go 1.26.6 observations, the strict `Cargo.lock` binding and every
import check are unchanged. A predecessor whose toolchain still satisfies the
candidate derives byte-identically, as the replayed `refresh-a8eda4f7` →
`refresh-5f5b27a2` pair shows.

## Automated refresh preparation (#1345)

The mechanical preparation is scripted; no binding is relaxed. Both scripts
are standard-library Python and run under `python3 -I`. They produce a proposal
for a human reviewer, not acceptance evidence, and never push, dispatch CI,
merge, publish a release or change an assertion.

1. `scripts/derive_capture_snapshot.py --candidate <sha> --predecessor-tag
   frozen-go-captures/dependency-refresh-<id> --scratch-worktree <worktree>`
   builds the snapshot commit with Git plumbing in a clean, separate worktree.
   It restores the retired producer files from `22615ae` using the predecessor
   snapshot's own producer set, copies the predecessor capture workflow and
   script with only the workflow's candidate constant changed, and applies the
   single #1330 product literal. It verifies that the resulting tree differs
   from the candidate only in those paths, that protected candidate inputs
   (including all of `Cargo.lock`) are unchanged, and then prints the snapshot
   SHA, the tag and the exact local-tag/push/workflow-dispatch commands.
   `--create-tag` creates the annotated local tag only. The predecessor tag
   must be from the #1330/#1334 generation. The coordinator still reviews the
   tag, pushes it, dispatches `frozen-http-aux-capture.yml` (historically
   Rust CI with `capture_frozen_oracles=true`) and preserves raw artifacts.
   Example:
   `python3 -I scripts/derive_capture_snapshot.py --candidate 5f5b27a2... --predecessor-tag frozen-go-captures/dependency-refresh-a8eda4f7 --scratch-worktree /path/to/clean-worktree --json`
2. `scripts/import_capture_refresh.py --run-id <id> --artifacts-dir <dir>
   --digests-json <api.json> --candidate <sha> --predecessor-refresh <id>
   --import-root <separate-worktree> --report <report.json>` verifies each
   downloaded ZIP against the coordinator's `gh api` digest JSON (`sha256:`
   hex), requires exactly the three supported targets, checks capture identity
   and per-record provenance, requires the predecessor's complete 48-record
   inventory, and compares each record against its predecessor with typed
   JSON-path rules. Only source revision (including the Go pseudo-version and
   `vcs.revision`/`vcs.time`), temporary build paths, the `Cargo.lock` digest
   and bytes with both checked against the candidate commit, the digest of a
   test support file in use with both sides checked against the two candidate
   commits, the entries of `scripts/capture_overrides.json`, HTTP `Date`
   headers and their re-digested raw-response bytes, ephemeral SMTP ports and
   their re-digested stdin bytes, elapsed times, and the one provider-list map
   order may differ. Every other path, added key, missing case or digest
   mismatch stops with a nonzero exit and a report naming the offending paths.
   Verified records are copied byte for byte into
   `tests/fixtures/go-frozen/refresh-<candidate-sha8>/`, the seven reader
   revision anchors, fixture paths and digest anchors are regenerated from
   those bytes in the supplied import worktree, and a machine-readable report
   records artifacts, accepted categories, fixtures and readers. The tool
   refuses to write into the source checkout.
   The digest manifest shape is
   `{"run_id": "<id>", "artifacts": [{"id": "<api id>", "name": "<artifact name>", "target": "darwin/arm64|linux/amd64|linux/arm64", "digest": "sha256:<hex>"}, ...]}`.
   Example:
   `python3 -I scripts/import_capture_refresh.py --run-id 45943116789 --artifacts-dir /path/to/downloads --digests-json /path/to/artifact-digests.json --candidate 5f5b27a2... --predecessor-refresh a8eda4f7 --import-root /path/to/import-worktree --report /path/to/report.json`
3. Review the generated import diff and report before committing it. The
   strict `go_source_pin::assert_current_matches_archive` whole-`Cargo.lock`
   binding, all rejection controls, frozen-reader gates, native acceptance
   matrix and exact-head requirements are unchanged and must still pass on the
   integrated candidate. Tests replay both tools against the genuine
   `refresh-a8eda4f7` → `refresh-5f5b27a2` pair and assert that the committed
   fixture and reader bytes are reproduced exactly.
4. The importer does not touch `scripts/prepare-frozen-history.py`. In the
   same commit, append the new snapshot SHA to its `REVISIONS`, move the
   predecessor snapshot into the `historical` set of
   `tests/test_prepare_frozen_history.py` and raise the expected revision
   count by one. Otherwise a fresh CI checkout cannot fetch the snapshot the
   readers now pin, and that test fails.
