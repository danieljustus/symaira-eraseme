# Breach notice provider adapters

This document describes the consent-only defensive breach notice provider
adapters in `crates/symeraseme-core/src/breach.rs` and `breach/`. The module
implements the provider seam for breach monitoring (#1449 and #1453). It does
not implement asset management, consent UI, quotas, persistence, alerts, CLI,
MCP or notifications; those remain with the caller and storage layers.

## Privacy and consent boundary

- A lookup is made only when the caller invokes `BreachSource::lookup` for an
  address the user explicitly opted in to and enabled. Constructing a source or
  resolving a HIBP secret reference makes no request.
- Only the address itself is sent to the selected provider. The adapters never
  perform account discovery, credential or password checks, browser automation
  or lookups for phone numbers, cards or IDs.
- Only public breach metadata is returned (`Exposure`). No credentials are
  requested, stored or returned.
- XposedOrNot needs no account or API key. HIBP is optional and is active only
  when the user supplies an explicit secret reference; there is no bundled,
  shared or default paid key usage.
- Tests use offline fixtures and a fake in-memory transport. No live provider
  request is made in CI or by the unit tests.

## Public API

```rust
pub struct Exposure {
    pub breach: String,
    pub domain: String,
    pub breach_date: String,
    pub classes: Vec<String>,
    pub password_risk: String,
    pub records: u64,
    pub description: String,
}

pub trait BreachSource {
    fn name(&self) -> &'static str;
    fn lookup(&self, email: &str) -> Result<Vec<Exposure>, String>;
}
```

`Exposure` derives `Clone`, `Debug`, `Serialize`, `Deserialize`, `PartialEq`
and `Eq`; JSON fields are `snake_case` (`breach`, `domain`, `breach_date`,
`classes`, `password_risk`, `records`, `description`). Dates remain the
provider's string (ISO `YYYY-MM-DD` in documented responses). Missing service
domains, breach dates and password risks are normalized to `"unknown"`.
`records` is `0` when a provider reports no count. Classes are trimmed and
deduplicated case-insensitively in first-seen order.

Additional exported APIs:

- `pub struct XposedOrNot` (`Default`, `new`, `with_transport`,
  `with_transport_and_sleep`) implementing `BreachSource`; `name()` is
  `"xposedornot"` (`XPOSEDORNOT_SOURCE`).
- `pub struct Hibp` with `from_reference(&str) -> Result<Self, String>`,
  `from_reference_with_resolver(&str, &SecretResolver<B>) -> Result<Self, String>`
  (hermetic resolver injection), `from_optional_reference(Option<&str>) ->
  Result<Option<Self>, String>`, builder methods `with_transport` and
  `with_sleep`, redacted `Debug`; `name()` is `"hibp"` (`HIBP_SOURCE`).
- `pub struct MergedExposure { pub exposure: Exposure, pub sources: Vec<String> }`
  serialized flattened with `Exposure` fields plus `sources`; created by
  `merge_exposures(&[(&str, Vec<Exposure>)]) -> Vec<MergedExposure>`.
- `BreachTransport`, `HttpResponse`, `TransportError` and `SleepFn` expose the
  bounded transport seam used for offline tests.

## Providers

### XposedOrNot (default, free, no key)

- Documented endpoints (see <https://xposedornot.com/api_doc> and the
  MIT-licensed API source <https://github.com/XposedOrNot/XposedOrNot-API>):
  - `GET https://api.xposedornot.com/v1/check-email/{email}` returns breach
    names (`status`, `breaks`, `email`).
  - `GET https://api.xposedornot.com/v1/breach-analytics` returns detailed
    per-breach metadata.
- Lookup uses one request to
  `https://api.xposedornot.com/v1/breach-analytics?email=<percent-encoded-address>`,
  because one response carries every required field. The parser also accepts
  the `check-email` shape (`breaks`), mapping unavailable metadata to
  `"unknown"`, `classes: []`, `records: 0` and an empty description.
- Per-breach mapping:
  - `breach` <- `ExposedBreaches.breaches_details[].breach`
  - `domain` <- `.domain` (lowercased; empty/missing -> `"unknown"`)
  - `breach_date` <- `.breached_date` (also accepts `xposed_date`, `breach_date`
    spellings as aliases)
  - `classes` <- `.xposed_data` (semicolon- or comma-separated string, or
    string array)
  - `password_risk` <- `.password_risk` (lowercased; empty/missing -> `"unknown"`)
  - `records` <- `.xposed_records` (number or numeric string)
  - `description` <- `.details` (trimmed)
- Not-found responses yield an empty vector: HTTP 404, an empty
  `breaches_details` array, an empty `breaks` array, or the documented
  `{"status":"error","message":"Not found"}` shape. Other error statuses and
  malformed bodies return fixed opaque errors.
- Documented free limits: 2 requests/second, 25/hour, 100/day per IP. The
  caller owns rolling quota accounting and reserves up to 2 requests per
  lookup; this adapter makes at most 2 requests total including one retry.

### Have I Been Pwned (optional, user-supplied key)

- Documented API v3 endpoint: `GET
  https://haveibeenpwned.com/api/v3/breachedaccount/{account}?truncateResponse=false`
  (see <https://haveibeenpwned.com/API/v3>; account search requires a paid
  subscription, <https://haveibeenpwned.com/Subscription>).
- `hibp-api-key` comes only from an explicit secret reference accepted by the
  existing resolver in `crates/symeraseme-core/src/identity/resolve.rs`:
  `symvault://`, `vault://`, `env://` or `keychain://`. Literal keys and
  unset/unresolvable references fail closed before any transport is called.
  `from_optional_reference(None)` or a blank reference returns `Ok(None)` and
  makes no request.
- Requests always include a non-empty `user-agent`
  (`symaira-eraseme/<crate version>`), `Accept: application/json` and the
  `hibp-api-key` header. The address is percent-encoded in the path.
- The key is held in `Zeroizing<String>`, redacted in `Debug`, sent only in the
  header, never placed in the URL, errors, results, logs or database. Raw
  provider error bodies are discarded; failures are reduced to fixed
  categories (`request rejected` for 401/403, `invalid response`, `rate
  limited`, `transport failed`, `unexpected HTTP status N`).
- Per-breach mapping: `breach` <- `Name` (fallback `Title`), `domain` <-
  `Domain`, `breach_date` <- `BreachDate`, `classes` <- `DataClasses`,
  `records` <- `PwnCount`, `description` <- `Description` with simple HTML tags
  and common entities converted to plain text. HIBP does not report a
  password-risk class, so `password_risk` is `"unknown"`; consumers inspect
  `classes` (for example `"Passwords"`) for password exposure.
- Not-found responses: HTTP 404 or an empty JSON array yield zero exposures.

## Retry, backoff and transport safety

- Both adapters use a bounded HTTPS-only ureq transport with a global and
  connect/response timeout of 20 seconds, a 2 MiB response body cap, and
  redirects disabled (`max_redirects(0)` plus redirect error). Redirect status
  codes are rejected by the adapters; they are never followed.
- One lookup makes at most **2 HTTP requests total**: the initial request and
  one retry when the provider answers HTTP 429.
- On 429 the retry delay is the response `Retry-After` delta-seconds header
  (case-insensitive) when present and valid; otherwise the provider default
  backoff (2 seconds for XposedOrNot, 1 second for HIBP). A `Retry-After` above
  the 30-second safety cap fails fast as `rate limited` without sleeping early
  or issuing a second request.
- A persistent 429 returns a per-lookup error (`breach: <provider>: rate
  limited`) without raw provider text or the address, and does not abort
  processing of other assets in the caller's loop.
- Transport errors are opaque `TransportError` values; request URLs (which
  contain the address) and headers are never included in error text.
- Duplicate breaches within one provider response are collapsed by the same
  normalized `(breach name, domain)` key used by the merge rule.

## Merge rule

`merge_exposures` merges results from all providers by normalized breach name
and domain:

- Key: `(exposure.breach.trim().to_ascii_lowercase(),
  normalize_domain(exposure.domain))`, where empty/`"unknown"` domains are
  `"unknown"`.
- The first occurrence determines output position and providers are processed
  in the caller-supplied order (for example `xposedornot`, then `hibp`).
- `sources` lists each provider name once in first-seen order (for example
  `["xposedornot", "hibp"]` when both report the same breach), so the same
  breach produces one alert with source attribution.
- Later duplicates fill missing metadata (`breach`, `domain`, `breach_date`,
  `password_risk` when `"unknown"`/empty; `description` when empty), union
  `classes` case-insensitively, and take the maximum `records` count.

## Fixture provenance and tests

- Fixtures live in `crates/symeraseme-core/src/breach/fixtures/` with their
  provenance recorded in `fixtures/README.md`. They are documentation-derived
  sample JSON matching the public API field names and response shapes, not
  recorded live responses, and contain no personal data. The cited sources are
  <https://xposedornot.com/api_doc>, <https://github.com/XposedOrNot/XposedOrNot-API>,
  <https://haveibeenpwned.com/API/v3> and <https://haveibeenpwned.com/Subscription>.
- Tests are inline under `breach/` and exercise parsing, not-found shapes,
  opaque errors, key redaction, reference-only HIBP configuration, retry and
  `retry-after` handling, persistent 429 per-lookup failure, redirect
  rejection, request-free construction/configuration, and the cross-provider
  merge with source attribution. Run with:

```bash
cargo test --locked -p symeraseme-core --lib breach
```
