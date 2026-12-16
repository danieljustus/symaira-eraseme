//! XposedOrNot breach source (free, no API key).
//!
//! Documented endpoints: `GET https://api.xposedornot.com/v1/check-email/{email}`
//! and `/v1/breach-analytics`. The lookup uses `breach-analytics` because one
//! request returns the full per-breach metadata (`breached_date`/`xposed_date`,
//! `password_risk`, `xposed_data`, `xposed_records`, `details`, `domain`).
//! Responses in the `check-email` shape (`breaks`) are also parsed, with
//! unavailable metadata normalized to `"unknown"`.

use super::http::{self, BreachTransport, SleepFn};
use super::{
    BreachSource, Exposure, dedup_classes, dedup_exposures, normalize_domain, provider_error,
};
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

pub const XPOSEDORNOT_SOURCE: &str = "xposedornot";
const ENDPOINT: &str = "https://api.xposedornot.com/v1/breach-analytics";
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(2);

/// XposedOrNot client. `Default` uses the bounded production HTTPS transport.
pub struct XposedOrNot {
    transport: Arc<dyn BreachTransport>,
    sleep: SleepFn,
}

impl Default for XposedOrNot {
    fn default() -> Self {
        Self {
            transport: Arc::new(http::UreqTransport::default()),
            sleep: http::default_sleep(),
        }
    }
}

impl XposedOrNot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_transport(transport: Arc<dyn BreachTransport>) -> Self {
        Self {
            transport,
            sleep: http::default_sleep(),
        }
    }

    pub fn with_transport_and_sleep(transport: Arc<dyn BreachTransport>, sleep: SleepFn) -> Self {
        Self { transport, sleep }
    }

    fn request_url(email: &str) -> String {
        format!("{ENDPOINT}?email={}", http::encode_component(email))
    }
}

impl BreachSource for XposedOrNot {
    fn name(&self) -> &'static str {
        XPOSEDORNOT_SOURCE
    }

    fn lookup(&self, email: &str) -> Result<Vec<Exposure>, String> {
        if !http::valid_email(email) {
            return Err(provider_error(XPOSEDORNOT_SOURCE, "invalid email address"));
        }
        let url = Self::request_url(email);
        let user_agent = http::user_agent();
        let headers = [
            ("Accept", "application/json"),
            ("User-Agent", user_agent.as_str()),
        ];
        let response = http::get_with_retry(
            self.transport.as_ref(),
            &url,
            &headers,
            XPOSEDORNOT_SOURCE,
            DEFAULT_RETRY_AFTER,
            &self.sleep,
        )?;
        match response.status {
            200 => parse_exposures(&response.body)
                .map_err(|detail| provider_error(XPOSEDORNOT_SOURCE, detail)),
            404 => Ok(Vec::new()),
            status => Err(provider_error(
                XPOSEDORNOT_SOURCE,
                &format!("unexpected HTTP status {status}"),
            )),
        }
    }
}

#[derive(Deserialize)]
struct AnalyticsBody {
    #[serde(
        default,
        rename = "ExposedBreaches",
        alias = "exposed_breaches",
        alias = "exposedBreaches"
    )]
    exposed_breaches: Option<ExposedBreaches>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    breaks: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct ExposedBreaches {
    #[serde(default, alias = "breachesDetails")]
    breaches_details: Option<Vec<BreachDetail>>,
}

#[derive(Deserialize)]
struct BreachDetail {
    #[serde(default)]
    breach: Option<String>,
    #[serde(default, alias = "description")]
    details: Option<String>,
    #[serde(default)]
    domain: Option<String>,
    #[serde(default, alias = "passwordRisk")]
    password_risk: Option<String>,
    #[serde(
        default,
        alias = "xposed_date",
        alias = "xposedDate",
        alias = "breach_date",
        alias = "breachDate"
    )]
    breached_date: Option<String>,
    #[serde(default, alias = "data_classes", alias = "dataClasses")]
    xposed_data: Option<serde_json::Value>,
    #[serde(default, alias = "records")]
    xposed_records: Option<serde_json::Value>,
}

fn parse_exposures(body: &str) -> Result<Vec<Exposure>, &'static str> {
    let parsed: AnalyticsBody = serde_json::from_str(body).map_err(|_| "invalid response")?;

    if let Some(exposed) = parsed.exposed_breaches {
        let details = exposed.breaches_details.unwrap_or_default();
        let exposures = details.iter().map(exposure_from_detail).collect::<Vec<_>>();
        return Ok(dedup_exposures(exposures));
    }

    if let Some(breaks) = parsed.breaks {
        let exposures = breaks
            .iter()
            .filter_map(|name| {
                let name = name.trim();
                if name.is_empty() {
                    None
                } else {
                    Some(Exposure {
                        breach: name.to_owned(),
                        domain: "unknown".to_owned(),
                        breach_date: "unknown".to_owned(),
                        classes: Vec::new(),
                        password_risk: "unknown".to_owned(),
                        records: 0,
                        description: String::new(),
                    })
                }
            })
            .collect::<Vec<_>>();
        return Ok(dedup_exposures(exposures));
    }

    if parsed
        .status
        .as_deref()
        .is_some_and(|status| status.trim().eq_ignore_ascii_case("error"))
    {
        if parsed
            .message
            .as_deref()
            .is_some_and(|message| message.to_ascii_lowercase().contains("not found"))
        {
            return Ok(Vec::new());
        }
        return Err("provider error");
    }

    if parsed
        .status
        .as_deref()
        .is_some_and(|status| status.trim().eq_ignore_ascii_case("success"))
    {
        return Ok(Vec::new());
    }

    Err("invalid response")
}

fn exposure_from_detail(detail: &BreachDetail) -> Exposure {
    let breach = clean_text(detail.breach.as_deref()).unwrap_or_else(|| "unknown".to_owned());
    let domain = normalize_domain(detail.domain.as_deref().unwrap_or(""));
    let breach_date =
        clean_text(detail.breached_date.as_deref()).unwrap_or_else(|| "unknown".to_owned());
    let password_risk = clean_text(detail.password_risk.as_deref())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_owned());
    let description = clean_text(detail.details.as_deref()).unwrap_or_default();
    let classes = parse_classes(detail.xposed_data.as_ref());
    let records = parse_records(detail.xposed_records.as_ref());

    Exposure {
        breach,
        domain,
        breach_date,
        classes,
        password_risk,
        records,
        description,
    }
}

fn clean_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_classes(value: Option<&serde_json::Value>) -> Vec<String> {
    let items: Vec<String> = match value {
        Some(serde_json::Value::String(text)) => {
            text.split([';', ',']).map(str::to_owned).collect()
        }
        Some(serde_json::Value::Array(values)) => values
            .iter()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    dedup_classes(items)
}

fn parse_records(value: Option<&serde_json::Value>) -> u64 {
    match value {
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .or_else(|| {
                number
                    .as_f64()
                    .filter(|value| *value >= 0.0)
                    .map(|value| value as u64)
            })
            .unwrap_or(0),
        Some(serde_json::Value::String(text)) => {
            let cleaned: String = text
                .trim()
                .chars()
                .filter(|character| !matches!(character, ',' | '_' | ' '))
                .collect();
            cleaned.parse::<u64>().unwrap_or(0)
        }
        _ => 0,
    }
}
