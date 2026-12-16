//! Read-only view over the alert JSON objects supplied by the parent module.

use super::model::stable_id;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlertView {
    pub id: String,
    pub asset_id: String,
    pub address: String,
    pub breach: String,
    pub domain: String,
    pub breach_date: String,
    pub classes: Vec<String>,
    pub password_risk: String,
    pub records: i64,
    pub description: String,
    pub sources: Vec<String>,
    pub risk: String,
    pub state: String,
    pub discovered_at: i64,
    pub resolved_at: Option<i64>,
}

impl AlertView {
    pub fn from_value(value: &Value) -> Self {
        let address = string_field(value, "address");
        let breach = string_field(value, "breach");
        let domain = string_field(value, "domain");
        let discovered_at = i64_field(value, "discovered_at");
        let id = {
            let candidate = string_field(value, "id");
            if candidate.is_empty() {
                stable_id(
                    "alert",
                    &[&breach, &domain, &address, &discovered_at.to_string()],
                )
            } else {
                candidate
            }
        };
        Self {
            id,
            asset_id: string_field(value, "asset_id"),
            address,
            breach,
            domain,
            breach_date: string_field(value, "breach_date"),
            classes: string_array(value, "classes"),
            password_risk: string_field(value, "password_risk"),
            records: i64_field(value, "records"),
            description: string_field(value, "description"),
            sources: string_array(value, "sources"),
            risk: string_field(value, "risk"),
            state: {
                let state = string_field(value, "state");
                if state.is_empty() {
                    "unresolved".to_owned()
                } else {
                    state
                }
            },
            discovered_at,
            resolved_at: value.get("resolved_at").and_then(Value::as_i64),
        }
    }

    /// Stable key identifying the breached service, independent of alert state.
    pub fn service_key(&self) -> String {
        let domain = self
            .domain
            .trim()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        let domain = domain.strip_prefix("www.").unwrap_or(&domain);
        if !domain.is_empty() {
            return domain.to_owned();
        }
        let breach = self.breach.trim().to_ascii_lowercase();
        if breach.is_empty() {
            return String::new();
        }
        stable_id("service", &[&breach])
    }

    /// A human-readable service label, never a credential.
    pub fn service_label(&self) -> String {
        if !self.breach.trim().is_empty() {
            return self.breach.trim().to_owned();
        }
        if !self.domain.trim().is_empty() {
            return self.domain.trim().to_owned();
        }
        "unknown service".to_owned()
    }

    /// True when the provider reports an exposed password risk, either in its
    /// own classification or through a credential-bearing breach data class
    /// (for example HIBP's `"Passwords"` with `password_risk="unknown"`).
    pub fn has_exposed_password(&self) -> bool {
        crate::breach::credentials_exposed(&self.classes, &self.password_risk)
    }

    pub fn is_unresolved(&self) -> bool {
        self.state.eq_ignore_ascii_case("unresolved")
    }
}

pub fn parse_alerts(alerts: &[Value]) -> Vec<AlertView> {
    alerts.iter().map(AlertView::from_value).collect()
}

fn string_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn i64_field(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_default()
}

fn string_array(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exposed_password_uses_shared_risk_and_class_rule() {
        let class_only = AlertView::from_value(&json!({
            "classes": ["Email addresses", "Passwords"],
            "password_risk": "unknown"
        }));
        assert!(class_only.has_exposed_password());

        let explicit_risk = AlertView::from_value(&json!({
            "classes": ["Email addresses"],
            "password_risk": "PlainText"
        }));
        assert!(explicit_risk.has_exposed_password());

        let clean = AlertView::from_value(&json!({
            "classes": ["Email addresses"],
            "password_risk": "not_exposed"
        }));
        assert!(!clean.has_exposed_password());
    }
}
