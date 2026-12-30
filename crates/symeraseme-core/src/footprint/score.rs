//! Deterministic footprint risk score, documented factor weights and the
//! optional model-written summary of redacted findings.

use super::alerts::parse_alerts;
use super::model::Profile;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactorDef {
    pub id: &'static str,
    pub label: &'static str,
    pub weight: i64,
    pub max_points: i64,
    pub unit: &'static str,
}

/// Documented score factors. The total is clamped to 100.
pub const FACTOR_DEFS: [FactorDef; 7] = [
    FactorDef {
        id: "unresolved_password_alerts",
        label: "Unresolved breach alerts with exposed passwords",
        weight: 25,
        max_points: 50,
        unit: "per alert",
    },
    FactorDef {
        id: "public_profiles",
        label: "Public profiles",
        weight: 5,
        max_points: 20,
        unit: "per profile",
    },
    FactorDef {
        id: "public_names",
        label: "Public names",
        weight: 5,
        max_points: 15,
        unit: "per profile with public name",
    },
    FactorDef {
        id: "public_photos",
        label: "Public photos",
        weight: 5,
        max_points: 15,
        unit: "per profile with public photo",
    },
    FactorDef {
        id: "exact_locations",
        label: "Precise locations",
        weight: 10,
        max_points: 20,
        unit: "per profile with exact location",
    },
    FactorDef {
        id: "shared_display_names",
        label: "Display names that link accounts",
        weight: 5,
        max_points: 10,
        unit: "per linked profile",
    },
    FactorDef {
        id: "public_profile_urls",
        label: "Public profile URLs",
        weight: 1,
        max_points: 5,
        unit: "per public profile URL",
    },
];

/// Level thresholds (inclusive upper bounds for the first three levels).
pub const LEVEL_LOW_MAX: i64 = 24;
pub const LEVEL_MEDIUM_MAX: i64 = 49;
pub const LEVEL_HIGH_MAX: i64 = 74;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactorCounts {
    pub unresolved_password_alerts: i64,
    pub public_profiles: i64,
    pub public_names: i64,
    pub public_photos: i64,
    pub exact_locations: i64,
    pub shared_display_names: i64,
    pub public_profile_urls: i64,
}

impl FactorCounts {
    pub fn count(&self, factor_id: &str) -> i64 {
        match factor_id {
            "unresolved_password_alerts" => self.unresolved_password_alerts,
            "public_profiles" => self.public_profiles,
            "public_names" => self.public_names,
            "public_photos" => self.public_photos,
            "exact_locations" => self.exact_locations,
            "shared_display_names" => self.shared_display_names,
            "public_profile_urls" => self.public_profile_urls,
            _ => 0,
        }
    }
}

pub fn factor_counts(profiles: &[Profile], alerts: &[Value]) -> FactorCounts {
    let active: Vec<&Profile> = profiles
        .iter()
        .filter(|profile| profile.state != "dismissed")
        .collect();
    let parsed_alerts = parse_alerts(alerts);
    let unresolved_password_alerts = parsed_alerts
        .iter()
        .filter(|alert| alert.is_unresolved() && alert.has_exposed_password())
        .count() as i64;
    let public_profiles = active.len() as i64;
    let public_names = active
        .iter()
        .filter(|profile| !profile.public_name.trim().is_empty())
        .count() as i64;
    let public_photos = active
        .iter()
        .filter(|profile| !profile.public_photo_url.trim().is_empty())
        .count() as i64;
    let exact_locations = active
        .iter()
        .filter(|profile| {
            profile
                .location
                .as_ref()
                .is_some_and(|location| location.precision == "exact")
        })
        .count() as i64;
    let mut display_groups: HashMap<String, usize> = HashMap::new();
    for profile in &active {
        let display = profile.display_name.trim().to_ascii_lowercase();
        if !display.is_empty() {
            *display_groups.entry(display).or_insert(0) += 1;
        }
    }
    let shared_display_names = active
        .iter()
        .filter(|profile| {
            let display = profile.display_name.trim().to_ascii_lowercase();
            !display.is_empty() && display_groups.get(&display).copied().unwrap_or(0) >= 2
        })
        .count() as i64;
    let public_profile_urls = active
        .iter()
        .filter(|profile| !profile.public_profile_url.trim().is_empty())
        .count() as i64;
    FactorCounts {
        unresolved_password_alerts,
        public_profiles,
        public_names,
        public_photos,
        exact_locations,
        shared_display_names,
        public_profile_urls,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactorScore {
    pub id: &'static str,
    pub label: &'static str,
    pub weight: i64,
    pub count: i64,
    pub points: i64,
}

impl FactorScore {
    pub fn to_value(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "label": self.label,
            "weight": self.weight,
            "count": self.count,
            "points": self.points,
        })
    }
}

pub fn score_from_counts(counts: &FactorCounts) -> (i64, &'static str, Vec<FactorScore>) {
    let mut factors = Vec::with_capacity(FACTOR_DEFS.len());
    let mut total = 0i64;
    for def in FACTOR_DEFS {
        let count = counts.count(def.id).max(0);
        let points = (count.saturating_mul(def.weight)).min(def.max_points);
        total = total.saturating_add(points);
        factors.push(FactorScore {
            id: def.id,
            label: def.label,
            weight: def.weight,
            count,
            points,
        });
    }
    let score = total.clamp(0, 100);
    let level = level_for(score);
    (score, level, factors)
}

pub fn level_for(score: i64) -> &'static str {
    if score <= LEVEL_LOW_MAX {
        "low"
    } else if score <= LEVEL_MEDIUM_MAX {
        "medium"
    } else if score <= LEVEL_HIGH_MAX {
        "high"
    } else {
        "critical"
    }
}

pub fn top_risks(factors: &[FactorScore]) -> Vec<String> {
    let mut contributing: Vec<(usize, &FactorScore)> = factors
        .iter()
        .enumerate()
        .filter(|(_, factor)| factor.points > 0)
        .collect();
    contributing.sort_by(|left, right| {
        right
            .1
            .points
            .cmp(&left.1.points)
            .then_with(|| left.0.cmp(&right.0))
    });
    contributing
        .into_iter()
        .take(5)
        .map(|(_, factor)| risk_template(factor))
        .collect()
}

fn risk_template(factor: &FactorScore) -> String {
    let count = factor.count;
    match factor.id {
        "unresolved_password_alerts" => format!(
            "{count} unresolved breach alert(s) with exposed passwords. Change those passwords and enable two-factor authentication."
        ),
        "public_profiles" => format!("{count} public profile(s) expose your online identity."),
        "public_names" => format!("Your real name is visible on {count} profile(s)."),
        "public_photos" => format!("{count} profile(s) show a public photo of you."),
        "exact_locations" => format!("{count} profile(s) reveal your precise location."),
        "shared_display_names" => {
            format!("A shared display name links {count} profile(s) across services.")
        }
        "public_profile_urls" => {
            format!("{count} public profile URL(s) are directly reachable.")
        }
        _ => factor.label.to_owned(),
    }
}

pub fn template_summary(score: i64, level: &str, risks: &[String]) -> String {
    if risks.is_empty() {
        format!(
            "Your footprint risk is {level} (score {score} of 100). No exposure risk factors were found."
        )
    } else {
        format!(
            "Your footprint risk is {level} (score {score} of 100). {}",
            risks.join(" ")
        )
    }
}

/// Redacted findings, the only thing a summary model gets to see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedactedFindings {
    pub score: i64,
    pub level: String,
    pub factors: Vec<(String, i64, i64)>,
    pub top_risks: Vec<String>,
    pub profile_count: i64,
    pub profiles_by_category: BTreeMap<String, i64>,
}

impl RedactedFindings {
    pub fn prompt(&self) -> String {
        let mut prompt = String::new();
        prompt.push_str("Summarize this redacted digital footprint risk assessment in two or three plain sentences. Do not invent facts and do not ask for personal data.\n");
        prompt.push_str(&format!("Score: {}/100 ({})\n", self.score, self.level));
        prompt.push_str(&format!("Active profiles: {}\n", self.profile_count));
        prompt.push_str("Contributing factors:\n");
        for (label, count, points) in &self.factors {
            prompt.push_str(&format!("- {label}: count {count}, {points} points\n"));
        }
        prompt.push_str("Top risks:\n");
        for risk in &self.top_risks {
            prompt.push_str(&format!("- {risk}\n"));
        }
        prompt.push_str("Profiles by category:\n");
        for (category, count) in &self.profiles_by_category {
            prompt.push_str(&format!("- {category}: {count}\n"));
        }
        prompt
    }
}

pub fn redacted_findings(
    score: i64,
    level: &str,
    factors: &[FactorScore],
    risks: &[String],
    profiles: &[Profile],
) -> RedactedFindings {
    let active: Vec<&Profile> = profiles
        .iter()
        .filter(|profile| profile.state != "dismissed")
        .collect();
    let mut profiles_by_category: BTreeMap<String, i64> = BTreeMap::new();
    for profile in &active {
        *profiles_by_category
            .entry(profile.category.clone())
            .or_insert(0) += 1;
    }
    RedactedFindings {
        score,
        level: level.to_owned(),
        factors: factors
            .iter()
            .filter(|factor| factor.points > 0)
            .map(|factor| (factor.label.to_owned(), factor.count, factor.points))
            .collect(),
        top_risks: risks.to_vec(),
        profile_count: active.len() as i64,
        profiles_by_category,
    }
}

/// Pluggable summary generator. Only redacted findings are passed to it.
pub trait SummaryGenerator {
    fn generate(&self, prompt: &str) -> Result<String, String>;
}

/// Adapter over the existing LLM provider layer. `ollama` runs the model on
/// this machine. `agent` starts a program on this machine that sends the
/// redacted findings to its own model provider. No other provider is accepted.
pub struct LocalSummaryGenerator {
    provider: String,
    model: String,
}

impl LocalSummaryGenerator {
    pub fn from_env() -> Result<Self, String> {
        let provider = std::env::var("SYMERASEME_FOOTPRINT_SUMMARY_PROVIDER")
            .unwrap_or_else(|_| "ollama".to_owned())
            .trim()
            .to_ascii_lowercase();
        if provider != "ollama" && provider != "agent" {
            return Err(format!(
                "footprint summary only uses ollama or agent, got {provider:?}"
            ));
        }
        let model = std::env::var("SYMERASEME_FOOTPRINT_SUMMARY_MODEL").unwrap_or_default();
        Ok(Self { provider, model })
    }
}

impl SummaryGenerator for LocalSummaryGenerator {
    fn generate(&self, prompt: &str) -> Result<String, String> {
        let options = crate::llm::CreateOptions {
            provider: self.provider.clone(),
            model: self.model.clone(),
            ..crate::llm::CreateOptions::default()
        };
        let client = crate::llm::create(&options, &|key| std::env::var(key).ok())
            .map_err(|error| error.to_string())?;
        let classify_options = crate::llm::ClassifyOptions {
            max_tokens: 200,
            temperature: 0.2,
            cache_key: "footprint-summary".to_owned(),
        };
        let (text, _usage) = client
            .classify(
                "You write concise privacy risk summaries from redacted findings only.",
                prompt,
                &classify_options,
            )
            .map_err(|error| error.to_string())?;
        let trimmed = text.trim().to_owned();
        if trimmed.is_empty() {
            return Err("summary was empty".to_owned());
        }
        Ok(trimmed)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScoreOutput {
    pub score: i64,
    pub level: &'static str,
    pub summary: String,
    pub top_risks: Vec<String>,
    pub factors: Vec<FactorScore>,
    pub summary_source: &'static str,
}

impl ScoreOutput {
    pub fn to_value(&self) -> Value {
        serde_json::json!({
            "score": self.score,
            "level": self.level,
            "summary": self.summary,
            "top_risks": self.top_risks,
            "factors": self.factors.iter().map(FactorScore::to_value).collect::<Vec<_>>(),
            "summary_source": self.summary_source,
        })
    }
}

/// Scores with an explicit optional generator; the generator is never called
/// when `enabled` is false.
pub fn score_output_with_generator(
    profiles: &[Profile],
    alerts: &[Value],
    enabled: bool,
    generator: Option<&dyn SummaryGenerator>,
) -> ScoreOutput {
    let counts = factor_counts(profiles, alerts);
    let (score, level, factors) = score_from_counts(&counts);
    let risks = top_risks(&factors);
    let mut summary = template_summary(score, level, &risks);
    let mut summary_source = "template";
    if enabled && let Some(generator) = generator {
        let findings = redacted_findings(score, level, &factors, &risks, profiles);
        if let Ok(generated) = generator.generate(&findings.prompt()) {
            let generated = generated.trim().to_owned();
            if !generated.is_empty() {
                summary = generated;
                // Kept for readers of the JSON; `agent` may use a remote model.
                summary_source = "local_llm";
            }
        }
    }
    ScoreOutput {
        score,
        level,
        summary,
        top_risks: risks,
        factors,
        summary_source,
    }
}

/// Production entry: off by default; when enabled only `ollama` or `agent` is
/// asked and any failure falls back to the deterministic template.
pub fn score_output_enabled(profiles: &[Profile], alerts: &[Value], enabled: bool) -> ScoreOutput {
    let generator = if enabled {
        LocalSummaryGenerator::from_env().ok()
    } else {
        None
    };
    let reference = generator
        .as_ref()
        .map(|value| value as &dyn SummaryGenerator);
    score_output_with_generator(profiles, alerts, enabled, reference)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeGenerator {
        calls: RefCell<Vec<String>>,
        response: String,
    }

    impl SummaryGenerator for FakeGenerator {
        fn generate(&self, prompt: &str) -> Result<String, String> {
            self.calls.borrow_mut().push(prompt.to_owned());
            Ok(self.response.clone())
        }
    }

    fn counts(values: [i64; 7]) -> FactorCounts {
        FactorCounts {
            unresolved_password_alerts: values[0],
            public_profiles: values[1],
            public_names: values[2],
            public_photos: values[3],
            exact_locations: values[4],
            shared_display_names: values[5],
            public_profile_urls: values[6],
        }
    }

    #[test]
    fn score_is_deterministic_and_lists_contributors() {
        let input = counts([2, 3, 1, 1, 1, 2, 4]);
        let first = score_from_counts(&input);
        let second = score_from_counts(&input);
        assert_eq!(first, second);
        assert_eq!(first.0, 50 + 15 + 5 + 5 + 10 + 10 + 4);
        assert_eq!(first.1, "critical");
        let values = first
            .2
            .iter()
            .map(FactorScore::to_value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 7);
        assert_eq!(values[0]["points"], 50);
        assert_eq!(values[0]["id"], "unresolved_password_alerts");
    }

    #[test]
    fn level_boundaries_are_covered_by_fixtures() {
        let fixtures = [
            (counts([0, 0, 0, 0, 0, 0, 0]), 0, "low"),
            (counts([0, 0, 0, 0, 2, 0, 4]), 24, "low"),
            (counts([1, 0, 0, 0, 0, 0, 0]), 25, "medium"),
            (counts([1, 0, 0, 0, 2, 0, 4]), 49, "medium"),
            (counts([2, 0, 0, 0, 0, 0, 0]), 50, "high"),
            (counts([2, 0, 0, 0, 2, 0, 4]), 74, "high"),
            (counts([2, 0, 1, 0, 2, 0, 0]), 75, "critical"),
            (counts([2, 4, 3, 3, 0, 0, 0]), 100, "critical"),
        ];
        for (input, expected_score, expected_level) in fixtures {
            let (score, level, _) = score_from_counts(&input);
            assert_eq!(score, expected_score, "{input:?}");
            assert_eq!(level, expected_level, "{input:?}");
        }
    }

    #[test]
    fn top_risks_are_plain_language_and_ordered_by_points() {
        let (_, _, factors) = score_from_counts(&counts([1, 0, 0, 0, 2, 0, 0]));
        let risks = top_risks(&factors);
        assert_eq!(risks.len(), 2);
        assert!(risks[0].contains("password"));
        assert!(risks[1].contains("location"));
    }

    #[test]
    fn summary_disabled_makes_no_llm_call() {
        let generator = FakeGenerator {
            calls: RefCell::new(Vec::new()),
            response: "LLM summary".to_owned(),
        };
        let profiles = Vec::new();
        let output = score_output_with_generator(&profiles, &[], false, Some(&generator));
        assert_eq!(generator.calls.borrow().len(), 0);
        assert_eq!(output.summary_source, "template");
        assert!(!output.summary.contains("LLM summary"));
    }

    #[test]
    fn summary_enabled_sends_only_redacted_findings() {
        let generator = FakeGenerator {
            calls: RefCell::new(Vec::new()),
            response: "Local summary".to_owned(),
        };
        let profiles = vec![Profile {
            id: "p1".to_owned(),
            platform: "instagram".to_owned(),
            category: "social_media".to_owned(),
            username: "alice_secret".to_owned(),
            url: "https://instagram.com/alice_secret".to_owned(),
            state: "confirmed".to_owned(),
            source: "user".to_owned(),
            service_key: String::new(),
            public_name: "Alice Example".to_owned(),
            public_photo_url: "https://example.com/alice.jpg".to_owned(),
            location: None,
            display_name: "alice_secret".to_owned(),
            public_profile_url: "https://instagram.com/alice_secret".to_owned(),
            created_at: 1,
            updated_at: 1,
        }];
        let alerts = vec![serde_json::json!({
            "id": "a1",
            "address": "alice@example.com",
            "breadth": "nope",
            "breach": "ExampleBreach",
            "domain": "example.com",
            "password_risk": "PlainText",
            "state": "unresolved",
            "discovered_at": 10
        })];
        let output = score_output_with_generator(&profiles, &alerts, true, Some(&generator));
        assert_eq!(generator.calls.borrow().len(), 1);
        let prompt = &generator.calls.borrow()[0];
        assert!(!prompt.contains("alice_secret"));
        assert!(!prompt.contains("alice@example.com"));
        assert!(!prompt.contains("Alice Example"));
        assert!(prompt.contains("Contributing factors"));
        assert!(prompt.contains("Score:"));
        assert_eq!(output.summary, "Local summary");
        assert_eq!(output.summary_source, "local_llm");
    }
}
