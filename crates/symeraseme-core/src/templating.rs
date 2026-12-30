//! Deterministic rendering of the canonical Jinja templates.
//!
//! The registry sources are embedded directly from the repository.  No runtime
//! filesystem access is used for template lookup: callers can render only one
//! of the eleven names in [`list_template_names`].

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;

use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Object, Value, ValueKind};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, State, UndefinedBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};
use time::OffsetDateTime;

const MAX_NAME_BYTES: usize = 256;
const MAX_ERROR_BYTES: usize = 256;
// These limits keep caller-controlled profile data in the MiB range while
// allowing normal reports and dashboards to contain thousands of records.
const MAX_STRING_BYTES: usize = 64 * 1024;
const MAX_TOTAL_STRING_BYTES: usize = 2 * 1024 * 1024;
const MAX_CONTEXT_BYTES: usize = 4 * 1024 * 1024;
const MAX_COLLECTION_ENTRIES: usize = 4096;
const MAX_TOTAL_COLLECTION_ENTRIES: usize = 65_536;
const MAX_JSON_NODES: usize = 65_536;
const MAX_JSON_DEPTH: usize = 32;
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_COLLECTION_TEXT_BYTES: usize = 1024 * 1024;
// Enough for a dashboard with MAX_COLLECTION_ENTRIES brokers and as many
// campaigns; context, collection and output limits independently bound
// data-driven work.
const MAX_RENDER_FUEL: u64 = 1_000_000;
const MAX_RECURSION_LIMIT: usize = 64;
const TEMPLATE_COUNT: usize = 11;

struct TemplateSpec {
    name: &'static str,
    source: &'static str,
    html: bool,
}

const TEMPLATES: &[TemplateSpec] = &[
    TemplateSpec {
        name: "ccpa-deletion.en.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/ccpa-deletion.en.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "ccpa-opt-out.en.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/ccpa-opt-out.en.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "ccpa-rebuttal-deletion.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/ccpa-rebuttal-deletion.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-art17.de.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-art17.de.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-art17.en.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-art17.en.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-rebuttal-address.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-rebuttal-address.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-rebuttal-identity.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-rebuttal-identity.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-rebuttal-rejected.en.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-rebuttal-rejected.en.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "gdpr-rebuttal-verification.en.md.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/laws/gdpr-rebuttal-verification.en.md.j2"
        )),
        html: false,
    },
    TemplateSpec {
        name: "dashboard.html.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/templates/dashboard.html.j2"
        )),
        html: true,
    },
    TemplateSpec {
        name: "report.html.j2",
        source: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../registry/templates/report.html.j2"
        )),
        html: true,
    },
];

/// Reminder letters for an unanswered request (#1375), by locale. They are
/// rendered with the same engine and limits as the canonical templates but
/// are not part of the eleven public names that `render-template` accepts.
const REMINDER_TEMPLATES: &[(&str, TemplateSpec)] = &[
    (
        "de",
        TemplateSpec {
            name: "gdpr-reminder.de.md.j2",
            source: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../registry/laws/gdpr-reminder.de.md.j2"
            )),
            html: false,
        },
    ),
    (
        "en",
        TemplateSpec {
            name: "gdpr-reminder.en.md.j2",
            source: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../registry/laws/gdpr-reminder.en.md.j2"
            )),
            html: false,
        },
    ),
];

/// A bounded, intentionally opaque rendering error.
///
/// The underlying template-engine error is never exposed because it can
/// contain source excerpts, rendered values, or other caller-provided data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemplateError {
    message: String,
}

impl TemplateError {
    fn new(message: &'static str) -> Self {
        debug_assert!(message.len() <= MAX_ERROR_BYTES);
        Self {
            message: message.to_owned(),
        }
    }

    fn named(message: &'static str, _name: &str) -> Self {
        // Never include a template-engine error, source excerpt, or caller
        // value.  The name is deliberately omitted as well: static messages
        // cannot panic while truncating at a non-UTF-8 boundary.
        Self::new(message)
    }
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for TemplateError {}

/// A serializable frozen timestamp supplied by the caller.
///
/// It is deliberately not obtained from the wall clock.  Templates currently
/// use only `strftime("%Y-%m-%d %H:%M UTC")`, which is rendered in UTC.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct FrozenDateTime(String);

impl FrozenDateTime {
    /// Creates a frozen timestamp from an RFC 3339 value.
    pub fn from_rfc3339(value: impl Into<String>) -> Result<Self, TemplateError> {
        let value = value.into();
        crate::timeutil::parse_rfc3339(&value)
            .map(|_| Self(value))
            .map_err(|_| TemplateError::new("invalid frozen timestamp"))
    }

    /// Returns the original RFC 3339 representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for FrozenDateTime {
    fn default() -> Self {
        Self("1970-01-01T00:00:00+00:00".to_owned())
    }
}

#[derive(Debug)]
struct FrozenDateTimeObject {
    value: OffsetDateTime,
}

impl Object for FrozenDateTimeObject {
    fn repr(self: &Arc<Self>) -> minijinja::value::ObjectRepr {
        minijinja::value::ObjectRepr::Plain
    }

    fn call_method(
        self: &Arc<Self>,
        _state: &mut State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        if method != "strftime" || args.len() != 1 {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                "unsupported datetime method",
            ));
        }
        let format: String = args[0].clone().into();
        if format != "%Y-%m-%d %H:%M UTC" {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                "unsupported datetime format",
            ));
        }
        Ok(Value::from(crate::timeutil::format_template_utc(
            self.value,
        )))
    }
}

/// An address exposed as the flat profile field used by the canonical sources.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Address {
    pub street: String,
    pub city: String,
    pub postal_code: String,
    pub country: String,
}

/// The language-neutral, serde-serializable context accepted by [`render`].
///
/// `extra` is applied last, exactly as the Go renderer applies its extra
/// variables, so an extra variable may intentionally override any base field.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RenderContext {
    pub full_name: String,
    #[serde(default)]
    pub name_variants: Vec<String>,
    #[serde(default)]
    pub date_of_birth: Option<String>,
    #[serde(default)]
    pub addresses: Vec<Address>,
    #[serde(default)]
    pub email_addresses: Vec<String>,
    #[serde(default)]
    pub phone_numbers: Vec<String>,
    #[serde(default)]
    pub jurisdictions: Vec<String>,
    #[serde(default)]
    pub broker_name: String,
    #[serde(default)]
    pub broker_website: String,
    #[serde(default)]
    pub brokers: Vec<JsonValue>,
    #[serde(default)]
    pub data: JsonValue,
    #[serde(default)]
    pub now: FrozenDateTime,
    #[serde(default)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl Default for RenderContext {
    fn default() -> Self {
        Self {
            full_name: String::new(),
            name_variants: Vec::new(),
            date_of_birth: None,
            addresses: Vec::new(),
            email_addresses: Vec::new(),
            phone_numbers: Vec::new(),
            jurisdictions: Vec::new(),
            broker_name: String::new(),
            broker_website: String::new(),
            brokers: Vec::new(),
            data: JsonValue::Null,
            now: FrozenDateTime::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Returns exactly the eleven canonical public names, in lexical order.
pub fn list_template_names() -> Vec<&'static str> {
    debug_assert_eq!(TEMPLATES.len(), TEMPLATE_COUNT);
    let mut names: Vec<_> = TEMPLATES.iter().map(|template| template.name).collect();
    names.sort_unstable();
    names
}

// MiniJinja 2 used Rust debug quoting inside collections. Preserve it for
// collection-valued extra overrides without changing their map/list behavior.
struct LegacyDebug<'a>(&'a Value);

impl fmt::Debug for LegacyDebug<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(value) = self.0.as_str() {
            return fmt::Debug::fmt(value, f);
        }
        match self.0.kind() {
            ValueKind::Map => {
                let mut map = f.debug_map();
                for key in self.0.try_iter().map_err(|_| fmt::Error)? {
                    let value = self.0.get_item(&key).map_err(|_| fmt::Error)?;
                    map.entry(&LegacyDebug(&key), &LegacyDebug(&value));
                }
                map.finish()
            }
            ValueKind::Seq => {
                let mut list = f.debug_list();
                for value in self.0.try_iter().map_err(|_| fmt::Error)? {
                    list.entry(&LegacyDebug(&value));
                }
                list.finish()
            }
            _ => fmt::Debug::fmt(self.0, f),
        }
    }
}

fn legacy_round(value: Value, precision: Option<i32>) -> Result<Value, Error> {
    if value.is_integer() {
        return Ok(value);
    }
    let value = f64::try_from(value)?;
    let scale = 10_f64.powi(precision.unwrap_or(0));
    Ok(Value::from((scale * value).round() / scale))
}

fn legacy_collection(value: &Value) -> Result<Value, Error> {
    let mut rendered = BoundedWriter::new(MAX_COLLECTION_TEXT_BYTES);
    fmt::write(&mut rendered, format_args!("{:?}", LegacyDebug(value)))
        .map_err(|_| Error::from(ErrorKind::InvalidOperation))?;
    rendered
        .finish()
        .map(Value::from)
        .map_err(|_| Error::from(ErrorKind::InvalidOperation))
}

/// Renders a canonical template using deterministic caller-provided data.
pub fn render(template_name: &str, context: &RenderContext) -> Result<String, TemplateError> {
    let name = canonical_name(template_name)?;
    let template = TEMPLATES
        .iter()
        .find(|template| template.name == name)
        .ok_or_else(|| TemplateError::new("unknown template"))?;
    render_spec(template, context)
}

/// Renders the reminder letter for `locale` (`de`, otherwise English). The
/// letter-specific values (`original_sent_date`, `original_to`,
/// `reminder_number`) travel in `context.extra`.
pub fn render_reminder(locale: &str, context: &RenderContext) -> Result<String, TemplateError> {
    let template = REMINDER_TEMPLATES
        .iter()
        .find(|(candidate, _)| *candidate == locale)
        .or_else(|| {
            REMINDER_TEMPLATES
                .iter()
                .find(|(candidate, _)| *candidate == "en")
        })
        .map(|(_, template)| template)
        .expect("the English reminder is always embedded");
    render_spec(template, context)
}

fn render_spec(template: &TemplateSpec, context: &RenderContext) -> Result<String, TemplateError> {
    let name = template.name;
    let is_html = template.html;
    validate_context(context)?;

    let mut environment = Environment::new();
    environment.set_syntax(
        SyntaxConfig::builder()
            .keep_trailing_newline(false)
            .trim_blocks(true)
            .lstrip_blocks(true)
            .build()
            .map_err(|_| TemplateError::named("template could not be parsed", name))?,
    );
    environment.set_undefined_behavior(UndefinedBehavior::Lenient);
    environment.set_fuel(Some(MAX_RENDER_FUEL));
    environment.set_recursion_limit(MAX_RECURSION_LIMIT);
    // Keep MiniJinja 2's integer identity and half-away-from-zero rounding.
    environment.add_filter("round", legacy_round);
    environment.set_unknown_method_callback(|_state, value, method, args| {
        if method == "get" && value.kind() == minijinja::value::ValueKind::Map {
            let key = args
                .first()
                .and_then(Value::as_str)
                .ok_or_else(|| Error::new(ErrorKind::InvalidOperation, "invalid map key"))?;
            let result = value.get_attr(key)?;
            if result.is_undefined() {
                return Ok(args.get(1).cloned().unwrap_or_else(|| Value::from(())));
            }
            return Ok(result);
        }
        if method == "replace"
            && value.kind() == minijinja::value::ValueKind::String
            && args.len() == 2
        {
            let source: String = value.clone().into();
            let old: String = args[0].clone().into();
            let new: String = args[1].clone().into();
            return Ok(Value::from(source.replace(&old, &new)));
        }
        Err(Error::from(ErrorKind::UnknownMethod))
    });
    environment.set_auto_escape_callback(|candidate| {
        if candidate.ends_with(".html.j2") {
            AutoEscape::Html
        } else {
            AutoEscape::None
        }
    });
    // ponytail: report joins string event names (map keys), not collections.
    // Probe/port nested collection join parity before adding non-string items.
    environment.set_formatter(|out, state, value| {
        if !matches!(value.kind(), ValueKind::Map | ValueKind::Seq) {
            return minijinja::escape_formatter(out, state, value);
        }
        minijinja::escape_formatter(out, state, &legacy_collection(value)?)
    });

    let variables = Value::from_pairs(context_values(context)?);
    let template = environment
        .template_from_named_str(name, template.source)
        .map_err(|_| TemplateError::named("template could not be parsed", name))?;
    let mut output = BoundedWriter::new(MAX_OUTPUT_BYTES);
    template
        .render_captured_to(variables, &mut output)
        .map_err(|_| TemplateError::named("template could not be rendered", name))?;
    let rendered = output.finish()?;
    if is_html {
        // Go's html/template emits &#39; for apostrophes; MiniJinja emits
        // &#x27;. Keep HTML escaping intact while matching the Go artifact bytes.
        Ok(rendered.replace("&#x27;", "&#39;"))
    } else {
        Ok(rendered)
    }
}

/// Explicitly named variant of [`render`].
pub fn render_template(
    template_name: &str,
    context: &RenderContext,
) -> Result<String, TemplateError> {
    render(template_name, context)
}

fn canonical_name(input: &str) -> Result<&str, TemplateError> {
    if input.is_empty()
        || input.len() > MAX_NAME_BYTES
        || input.contains('\\')
        || input.starts_with('/')
        || input.chars().any(char::is_control)
    {
        return Err(TemplateError::new("invalid template name"));
    }
    let name = input
        .strip_prefix("laws/")
        .or_else(|| input.strip_prefix("templates/"))
        .unwrap_or(input);
    if name.is_empty()
        || name
            .split('/')
            .any(|component| component.is_empty() || component == "." || component == "..")
    {
        return Err(TemplateError::new("invalid template name"));
    }
    if name != input && (input.matches('/').count() != 1 || name.contains('/')) {
        return Err(TemplateError::new("invalid template name"));
    }
    if TEMPLATES.iter().any(|template| template.name == name) {
        Ok(name)
    } else {
        Err(TemplateError::new("unknown template"))
    }
}

struct BoundedWriter {
    bytes: Vec<u8>,
    limit: usize,
}

impl BoundedWriter {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
        }
    }

    fn finish(self) -> Result<String, TemplateError> {
        String::from_utf8(self.bytes)
            .map_err(|_| TemplateError::new("template produced invalid output"))
    }
}

impl fmt::Write for BoundedWriter {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        self.write_all(value.as_bytes()).map_err(|_| fmt::Error)
    }
}

impl Write for BoundedWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let remaining = self
            .limit
            .checked_sub(self.bytes.len())
            .ok_or_else(|| io::Error::other("template output limit exceeded"))?;
        if bytes.len() > remaining {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "template output limit exceeded",
            ));
        }
        self.bytes
            .try_reserve(bytes.len())
            .map_err(|_| io::Error::other("template output unavailable"))?;
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct ValidationBudget {
    total_string_bytes: usize,
    context_bytes: usize,
    collection_entries: usize,
    json_nodes: usize,
}

impl ValidationBudget {
    fn add_context_bytes(&mut self, amount: usize) -> Result<(), TemplateError> {
        self.context_bytes = self
            .context_bytes
            .checked_add(amount)
            .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
        if self.context_bytes > MAX_CONTEXT_BYTES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        Ok(())
    }

    fn add_string(&mut self, value: &str) -> Result<(), TemplateError> {
        if value.len() > MAX_STRING_BYTES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        self.total_string_bytes = self
            .total_string_bytes
            .checked_add(value.len())
            .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
        if self.total_string_bytes > MAX_TOTAL_STRING_BYTES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        self.add_context_bytes(value.len())
    }

    fn add_collection(&mut self, length: usize) -> Result<(), TemplateError> {
        if length > MAX_COLLECTION_ENTRIES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        self.collection_entries = self
            .collection_entries
            .checked_add(length)
            .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
        if self.collection_entries > MAX_TOTAL_COLLECTION_ENTRIES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        let overhead = length
            .checked_mul(std::mem::size_of::<usize>())
            .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
        self.add_context_bytes(overhead)
    }

    fn add_json(&mut self, value: &JsonValue, depth: usize) -> Result<(), TemplateError> {
        if depth > MAX_JSON_DEPTH {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        self.json_nodes = self
            .json_nodes
            .checked_add(1)
            .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
        if self.json_nodes > MAX_JSON_NODES {
            return Err(TemplateError::new("render context exceeds limit"));
        }
        match value {
            JsonValue::Null | JsonValue::Bool(_) => self.add_context_bytes(1),
            JsonValue::Number(_) => self.add_context_bytes(32),
            JsonValue::String(value) => self.add_string(value),
            JsonValue::Array(values) => {
                self.add_collection(values.len())?;
                let child_depth = depth
                    .checked_add(1)
                    .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
                for value in values {
                    self.add_json(value, child_depth)?;
                }
                Ok(())
            }
            JsonValue::Object(values) => {
                self.add_collection(values.len())?;
                let child_depth = depth
                    .checked_add(1)
                    .ok_or_else(|| TemplateError::new("render context exceeds limit"))?;
                for (key, value) in values {
                    self.add_string(key)?;
                    self.add_json(value, child_depth)?;
                }
                Ok(())
            }
        }
    }
}

impl RenderContext {
    /// Go's text/template writes `<no value>` for the missing name.
    pub fn without_profile() -> Self {
        Self {
            full_name: "<no value>".to_owned(),
            ..Self::default()
        }
    }
}

impl From<&crate::identity::Profile> for RenderContext {
    fn from(profile: &crate::identity::Profile) -> Self {
        Self {
            full_name: profile.full_name.clone(),
            name_variants: profile.name_variants.clone(),
            date_of_birth: profile.date_of_birth.clone(),
            addresses: profile
                .addresses
                .iter()
                .map(|address| Address {
                    street: address.street.clone(),
                    city: address.city.clone(),
                    postal_code: address.postal_code.clone(),
                    country: address.country.clone(),
                })
                .collect(),
            email_addresses: profile.email_addresses.clone(),
            phone_numbers: profile.phone_numbers.clone(),
            jurisdictions: profile.jurisdictions.clone(),
            ..Self::default()
        }
    }
}

fn validate_context(context: &RenderContext) -> Result<(), TemplateError> {
    let mut budget = ValidationBudget::default();
    budget.add_string(&context.full_name)?;

    budget.add_collection(context.name_variants.len())?;
    for value in &context.name_variants {
        budget.add_string(value)?;
    }
    if let Some(value) = &context.date_of_birth {
        budget.add_string(value)?;
    }

    budget.add_collection(context.addresses.len())?;
    for address in &context.addresses {
        budget.add_string(&address.street)?;
        budget.add_string(&address.city)?;
        budget.add_string(&address.postal_code)?;
        budget.add_string(&address.country)?;
    }

    budget.add_collection(context.email_addresses.len())?;
    for value in &context.email_addresses {
        budget.add_string(value)?;
    }
    budget.add_collection(context.phone_numbers.len())?;
    for value in &context.phone_numbers {
        budget.add_string(value)?;
    }
    budget.add_collection(context.jurisdictions.len())?;
    for value in &context.jurisdictions {
        budget.add_string(value)?;
    }

    budget.add_string(&context.broker_name)?;
    budget.add_string(&context.broker_website)?;

    budget.add_collection(context.brokers.len())?;
    for value in &context.brokers {
        budget.add_json(value, 0)?;
    }

    if !context.data.is_null() && !context.data.is_object() {
        return Err(TemplateError::new("invalid render context"));
    }
    budget.add_json(&context.data, 0)?;

    budget.add_string(context.now.as_str())?;
    crate::timeutil::parse_rfc3339(context.now.as_str())
        .map_err(|_| TemplateError::new("invalid frozen timestamp"))?;

    budget.add_collection(context.extra.len())?;
    for (key, value) in &context.extra {
        budget.add_string(key)?;
        budget.add_json(value, 0)?;
    }
    Ok(())
}

fn context_values(context: &RenderContext) -> Result<BTreeMap<String, Value>, TemplateError> {
    let serialized =
        serde_json::to_value(context).map_err(|_| TemplateError::new("invalid render context"))?;
    let JsonValue::Object(mut object) = serialized else {
        return Err(TemplateError::new("invalid render context"));
    };
    let extra = match object.remove("extra") {
        Some(JsonValue::Object(extra)) => extra,
        _ => Map::new(),
    };
    let now = object
        .get("now")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| TemplateError::new("invalid frozen timestamp"))?;
    let now = crate::timeutil::parse_rfc3339(now)
        .map_err(|_| TemplateError::new("invalid frozen timestamp"))?;

    let mut values = BTreeMap::new();
    for (key, value) in object {
        values.insert(key, json_value(value)?);
    }
    values.insert(
        "now".to_owned(),
        Value::from_object(FrozenDateTimeObject { value: now }),
    );
    for (key, value) in extra {
        values.insert(key, json_value(value)?);
    }
    Ok(values)
}

fn json_value(value: JsonValue) -> Result<Value, TemplateError> {
    match value {
        JsonValue::Null => Ok(Value::from(())),
        JsonValue::Bool(value) => Ok(Value::from(value)),
        JsonValue::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(Value::from(value))
            } else if let Some(value) = value.as_u64() {
                Ok(Value::from(value))
            } else if let Some(value) = value.as_i128() {
                Ok(Value::from(value))
            } else if let Some(value) = value.as_u128() {
                Ok(Value::from(value))
            } else if matches!(value.to_string().as_bytes(), bytes if bytes.contains(&b'.') || bytes.contains(&b'e') || bytes.contains(&b'E'))
                && value.as_f64().is_some_and(f64::is_finite)
            {
                let value = value
                    .as_f64()
                    .ok_or_else(|| TemplateError::new("invalid render context"))?;
                Ok(Value::from(value))
            } else {
                Err(TemplateError::new("invalid render context"))
            }
        }
        JsonValue::String(value) => Ok(Value::from(value)),
        JsonValue::Array(values) => values
            .into_iter()
            .map(json_value)
            .collect::<Result<Value, TemplateError>>(),
        JsonValue::Object(values) => values
            .into_iter()
            .map(|(key, value)| Ok((Value::from(key), json_value(value)?)))
            .collect::<Result<Vec<_>, TemplateError>>()
            .map(Value::from_pairs),
    }
}

/// Internal source inventory used by the drift-contract tests.
#[doc(hidden)]
pub fn embedded_template_sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    TEMPLATES
        .iter()
        .map(|template| (template.name, template.source))
}

/// The embedded reminder sources, for the same drift check.
#[doc(hidden)]
pub fn embedded_reminder_sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    REMINDER_TEMPLATES
        .iter()
        .map(|(_, template)| (template.name, template.source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_round_preserves_integer_kinds_and_precision() {
        let mut environment = Environment::new();
        environment.add_filter("round", legacy_round);
        for (source, value, expected) in [
            ("{{ value|round }}", Value::from(12), "12"),
            (
                "{{ value|round }}",
                Value::from(u64::MAX),
                "18446744073709551615",
            ),
            ("{{ value|round }}", Value::from(12.5), "13.0"),
            ("{{ value|round }}", Value::from(-12.5), "-13.0"),
            ("{{ value|round(2) }}", Value::from(1.125), "1.13"),
            ("{{ value|round(-1) }}", Value::from(125.0), "130.0"),
        ] {
            let rendered = environment
                .template_from_str(source)
                .unwrap()
                .render(minijinja::context!(value => value))
                .unwrap();
            assert_eq!(rendered, expected);
        }
        for integer in [
            Value::from(i64::MIN),
            Value::from(u64::MAX),
            Value::from(i128::MAX),
            Value::from(u128::MAX),
        ] {
            let rounded = legacy_round(integer.clone(), Some(2)).unwrap();
            assert!(rounded.is_integer());
            assert_eq!(rounded, integer);
        }
        for invalid in [Value::from("12.5"), Value::from(true), Value::from(())] {
            assert!(legacy_round(invalid, None).is_err());
        }
    }

    #[test]
    fn legacy_collection_is_bounded_before_escaping_or_copying() {
        let sentinel = "collection security sentinel";
        let item = format!("{sentinel}{}", "\"<".repeat(24_000));
        let value: Value = (0..20).map(|_| Value::from(item.clone())).collect();
        let error = legacy_collection(&value).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidOperation);
        assert!(!error.to_string().contains(sentinel));
    }

    #[test]
    fn source_inventory_is_exactly_eleven_sorted_names() {
        assert_eq!(TEMPLATES.len(), TEMPLATE_COUNT);
        let names = list_template_names();
        assert_eq!(names.len(), TEMPLATE_COUNT);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            names
                .iter()
                .all(|name| TEMPLATES.iter().any(|template| template.name == *name))
        );
    }

    #[test]
    fn invalid_names_never_reach_the_template_engine() {
        let context = RenderContext::default();
        for name in [
            "../report.html.j2",
            "/report.html.j2",
            "templates/../report.html.j2",
            "report\\html.j2",
            "report\0.html.j2",
        ] {
            let error = render(name, &context).expect_err("invalid name must fail");
            assert!(!error.to_string().contains('\0'));
        }
    }
}
