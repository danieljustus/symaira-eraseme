//! Ordered action plan generated from footprint findings.

use super::alerts::parse_alerts;
use super::model::{PlanStep, Profile};
use super::platforms;
use super::score::factor_counts;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selector {
    Always,
    AlertReview,
    PasswordAlerts,
    AllProfiles,
    PublicName,
    PublicPhoto,
    ExactLocation,
    PublicProfileUrl,
    SharedDisplayName,
}

pub struct StepDef {
    pub id: &'static str,
    pub text: &'static str,
    pub factors: &'static [&'static str],
    selector: Selector,
}

/// Ordered step catalogue. Every score factor maps to at least one step.
pub const STEP_CATALOGUE: [StepDef; 11] = [
    StepDef {
        id: "review_breach_alerts",
        text: "Review breach alerts and confirm which exposed services affect you.",
        factors: &["unresolved_password_alerts"],
        selector: Selector::AlertReview,
    },
    StepDef {
        id: "respond_exposed_credentials",
        text: "Change passwords and enable two-factor authentication for affected services.",
        factors: &["unresolved_password_alerts"],
        selector: Selector::PasswordAlerts,
    },
    StepDef {
        id: "restrict_location_sharing",
        text: "Restrict location sharing on the listed profiles.",
        factors: &["exact_locations"],
        selector: Selector::ExactLocation,
    },
    StepDef {
        id: "hide_replace_profile_photos",
        text: "Hide or replace profile photos on the listed profiles.",
        factors: &["public_photos"],
        selector: Selector::PublicPhoto,
    },
    StepDef {
        id: "reduce_name_visibility",
        text: "Reduce name visibility on the listed profiles.",
        factors: &["public_names"],
        selector: Selector::PublicName,
    },
    StepDef {
        id: "restrict_profile_visibility",
        text: "Restrict profile visibility to trusted people on the listed profiles.",
        factors: &["public_profiles"],
        selector: Selector::AllProfiles,
    },
    StepDef {
        id: "limit_public_profile_urls",
        text: "Limit who can see your public profile URLs.",
        factors: &["public_profile_urls"],
        selector: Selector::PublicProfileUrl,
    },
    StepDef {
        id: "change_linked_usernames",
        text: "Change usernames or display names that link accounts across services.",
        factors: &["shared_display_names"],
        selector: Selector::SharedDisplayName,
    },
    StepDef {
        id: "hygiene_macos_ios_app_permissions",
        text: "Review app permissions on macOS (System Settings > Privacy & Security) and iOS (Settings > Privacy & Security).",
        factors: &[],
        selector: Selector::Always,
    },
    StepDef {
        id: "hygiene_browser_tracker_protection",
        text: "Enable browser tracker protection in your browser's privacy settings.",
        factors: &[],
        selector: Selector::Always,
    },
    StepDef {
        id: "hygiene_cookie_cleanup",
        text: "Clean up cookies and site data in your browser.",
        factors: &[],
        selector: Selector::Always,
    },
];

/// Step ids mapped to a scoring factor.
#[cfg(test)]
pub fn steps_for_factor(factor_id: &str) -> Vec<&'static str> {
    STEP_CATALOGUE
        .iter()
        .filter(|step| step.factors.contains(&factor_id))
        .map(|step| step.id)
        .collect()
}

fn active_profiles(profiles: &[Profile]) -> Vec<&Profile> {
    profiles
        .iter()
        .filter(|profile| profile.state != "dismissed")
        .collect()
}

fn shared_display_profile_ids(profiles: &[&Profile]) -> BTreeSet<String> {
    let mut groups: HashMap<String, usize> = HashMap::new();
    for profile in profiles {
        let display = profile.display_name.trim().to_ascii_lowercase();
        if !display.is_empty() {
            *groups.entry(display).or_insert(0) += 1;
        }
    }
    profiles
        .iter()
        .filter(|profile| {
            let display = profile.display_name.trim().to_ascii_lowercase();
            !display.is_empty() && groups.get(&display).copied().unwrap_or(0) >= 2
        })
        .map(|profile| profile.id.clone())
        .collect()
}

fn profile_label(profile: &Profile) -> String {
    let platform = platforms::find(&profile.platform)
        .map(|platform| platform.display_name.clone())
        .unwrap_or_else(|| profile.platform.clone());
    let identity = if !profile.username.trim().is_empty() {
        profile.username.trim()
    } else if !profile.public_name.trim().is_empty() {
        profile.public_name.trim()
    } else {
        ""
    };
    if identity.is_empty() {
        platform
    } else {
        format!("{platform} ({identity})")
    }
}

fn select_profiles<'a>(
    selector: Selector,
    profiles: &[&'a Profile],
    shared_ids: &BTreeSet<String>,
) -> Vec<&'a Profile> {
    match selector {
        Selector::Always | Selector::AlertReview | Selector::PasswordAlerts => Vec::new(),
        Selector::AllProfiles => profiles.to_vec(),
        Selector::PublicName => profiles
            .iter()
            .copied()
            .filter(|profile| !profile.public_name.trim().is_empty())
            .collect(),
        Selector::PublicPhoto => profiles
            .iter()
            .copied()
            .filter(|profile| !profile.public_photo_url.trim().is_empty())
            .collect(),
        Selector::ExactLocation => profiles
            .iter()
            .copied()
            .filter(|profile| {
                profile
                    .location
                    .as_ref()
                    .is_some_and(|location| location.precision == "exact")
            })
            .collect(),
        Selector::PublicProfileUrl => profiles
            .iter()
            .copied()
            .filter(|profile| !profile.public_profile_url.trim().is_empty())
            .collect(),
        Selector::SharedDisplayName => profiles
            .iter()
            .copied()
            .filter(|profile| shared_ids.contains(&profile.id))
            .collect(),
    }
}

fn privacy_links(selected: &[&Profile]) -> Result<Vec<String>, String> {
    let registry = platforms::load()?;
    let mut links = BTreeSet::new();
    for profile in selected {
        if let Some(platform) = registry
            .iter()
            .find(|platform| platform.id == profile.platform)
        {
            links.insert(platform.privacy_settings_url.clone());
        }
    }
    Ok(links.into_iter().collect())
}

/// Generates the ordered plan from current findings and stored task state.
/// Steps whose finding was fixed or dismissed disappear automatically.
pub fn generate_plan(
    profiles: &[Profile],
    alerts: &[Value],
    done_map: &HashMap<String, i64>,
) -> Result<Vec<PlanStep>, String> {
    // Validate the registry before deriving any links.
    platforms::load()?;
    let active = active_profiles(profiles);
    let shared_ids = shared_display_profile_ids(&active);
    let counts = factor_counts(profiles, alerts);
    let parsed_alerts = parse_alerts(alerts);
    let unresolved_password_services = {
        let mut services = BTreeSet::new();
        for alert in &parsed_alerts {
            if alert.is_unresolved() && alert.has_exposed_password() {
                services.insert(alert.service_label());
            }
        }
        services.into_iter().collect::<Vec<_>>()
    };

    let mut steps = Vec::new();
    for def in &STEP_CATALOGUE {
        let factor_triggered = def.factors.iter().any(|factor| counts.count(factor) > 0);
        let active_step = match def.selector {
            Selector::Always => true,
            Selector::AlertReview => factor_triggered || !parsed_alerts.is_empty(),
            Selector::PasswordAlerts => factor_triggered,
            _ => factor_triggered,
        };
        if !active_step {
            continue;
        }
        let selected = select_profiles(def.selector, &active, &shared_ids);
        if def.selector != Selector::Always
            && def.selector != Selector::AlertReview
            && def.selector != Selector::PasswordAlerts
            && selected.is_empty()
        {
            continue;
        }
        let links = privacy_links(&selected)?;
        let mut text = def.text.to_owned();
        match def.selector {
            Selector::AlertReview => {
                text.push_str(&format!(" Active alerts: {}.", parsed_alerts.len()));
            }
            Selector::PasswordAlerts => {
                if !unresolved_password_services.is_empty() {
                    text.push_str(&format!(
                        " Affected services: {}.",
                        unresolved_password_services.join(", ")
                    ));
                }
            }
            Selector::Always => {}
            _ => {
                let labels = selected
                    .iter()
                    .map(|profile| profile_label(profile))
                    .collect::<Vec<_>>();
                if !labels.is_empty() {
                    text.push_str(&format!(" Review: {}.", labels.join(", ")));
                }
            }
        }
        let owner = format!("footprint:{}", def.id);
        let done = done_map.get(&owner).copied().unwrap_or(0) > 0;
        steps.push(PlanStep {
            id: def.id.to_owned(),
            text,
            links,
            done,
        });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::{STEP_CATALOGUE, steps_for_factor};
    use crate::footprint::score::FACTOR_DEFS;

    #[test]
    fn every_score_factor_maps_to_a_plan_step() {
        for factor in FACTOR_DEFS {
            assert!(
                !steps_for_factor(factor.id).is_empty(),
                "factor {} has no plan step",
                factor.id
            );
        }
        let mut ids = std::collections::HashSet::new();
        for step in STEP_CATALOGUE {
            assert!(ids.insert(step.id), "duplicate step id {}", step.id);
        }
    }
}
