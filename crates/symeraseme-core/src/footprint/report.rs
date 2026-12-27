//! Offline HTML report generation and address/username redaction.

use super::model::{Activity, CATEGORIES, Location, PlanStep, Profile, TimelineEvent, is_web_url};
use super::score::ScoreOutput;
use regex::{Regex, RegexBuilder};
use std::collections::BTreeMap;

pub struct ReportData {
    pub score: ScoreOutput,
    pub profiles: Vec<Profile>,
    pub activities: Vec<Activity>,
    pub timeline: Vec<TimelineEvent>,
    pub locations: Vec<Location>,
    pub plan: Vec<PlanStep>,
    pub alert_addresses: Vec<String>,
    pub now: i64,
}

struct Redactor {
    emails: Vec<String>,
    username_patterns: Vec<Regex>,
    email_pattern: Regex,
}

impl Redactor {
    fn new(data: &ReportData) -> Self {
        let mut emails = data.alert_addresses.clone();
        emails.extend(
            data.profiles
                .iter()
                .map(|profile| profile.username.clone())
                .filter(|value| value.contains('@')),
        );
        emails.sort();
        emails.dedup();
        let mut usernames = data
            .profiles
            .iter()
            .map(|profile| profile.username.trim().to_owned())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();
        usernames.sort();
        usernames.dedup();
        let username_patterns = usernames
            .into_iter()
            .filter_map(|username| {
                let mut pattern = String::new();
                if username.chars().next().is_some_and(is_word_char) {
                    pattern.push_str(r"\b");
                }
                pattern.push_str(&regex::escape(&username));
                if username.chars().last().is_some_and(is_word_char) {
                    pattern.push_str(r"\b");
                }
                RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .build()
                    .ok()
            })
            .collect();
        let email_pattern = Regex::new(
            r"[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)+",
        )
        .expect("built-in email pattern");
        Self {
            emails,
            username_patterns,
            email_pattern,
        }
    }

    fn apply(&self, value: &str) -> String {
        let mut output = value.to_owned();
        for email in &self.emails {
            if !email.is_empty() && output.contains(email) {
                output = output.replace(email, "[REDACTED-EMAIL]");
            }
        }
        output = self
            .email_pattern
            .replace_all(&output, "[REDACTED-EMAIL]")
            .into_owned();
        for pattern in &self.username_patterns {
            output = pattern
                .replace_all(&output, "[REDACTED-USERNAME]")
                .into_owned();
        }
        output
    }
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

struct Renderer<'a> {
    redactor: Option<&'a Redactor>,
    redacted_labels: BTreeMap<String, String>,
}

impl Renderer<'_> {
    fn text(&self, value: &str) -> String {
        let raw = match self.redactor {
            Some(redactor) => redactor.apply(value),
            None => value.to_owned(),
        };
        escape_html(&raw)
    }

    fn link(&self, address: &str) -> String {
        let text = self.text(address.trim());
        if is_web_url(address) {
            format!("<a href=\"{text}\">{text}</a>")
        } else {
            text
        }
    }

    fn profile_label(&self, profile: &Profile) -> String {
        if let Some(label) = self.redacted_labels.get(&profile.id) {
            return label.clone();
        }
        let identity = if profile.username.trim().is_empty() {
            profile.public_name.trim().to_owned()
        } else {
            profile.username.trim().to_owned()
        };
        let label = if identity.is_empty() {
            profile.platform.clone()
        } else {
            format!("{} ({})", profile.platform, identity)
        };
        self.text(&label)
    }
}

pub fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn category_counts(profiles: &[Profile]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for profile in profiles {
        *counts.entry(profile.category.clone()).or_insert(0) += 1;
    }
    counts
}

fn category_label(category: &str) -> String {
    let mut label = category.replace('_', " ");
    if let Some(first) = label.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    label
}

/// Renders the complete offline HTML report. With `redact` set, alert email
/// addresses and profile usernames are masked before HTML escaping.
pub fn render_report(data: &ReportData, redact: bool) -> String {
    let redactor = if redact {
        Some(Redactor::new(data))
    } else {
        None
    };
    let mut redacted_labels = BTreeMap::new();
    if let Some(redactor) = &redactor {
        for profile in &data.profiles {
            let identity = if profile.username.trim().is_empty() {
                profile.public_name.trim()
            } else {
                profile.username.trim()
            };
            let label = if identity.is_empty() {
                profile.platform.clone()
            } else {
                format!("{} ({})", profile.platform, identity)
            };
            redacted_labels.insert(profile.id.clone(), escape_html(&redactor.apply(&label)));
        }
    }
    let renderer = Renderer {
        redactor: redactor.as_ref(),
        redacted_labels,
    };
    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Symaira EraseMe Footprint Report</title>\n<style>body{font-family:system-ui,-apple-system,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;line-height:1.5;color:#1b1f24}h2{border-bottom:1px solid #d0d7de;padding-bottom:.25rem;margin-top:2rem}.score{font-size:2rem;font-weight:700}.muted{color:#57606a}ul{padding-left:1.25rem}code{background:#f6f8fa;padding:.1rem .3rem;border-radius:4px}</style>\n</head>\n<body>\n");
    html.push_str("<header><h1>Digital Footprint Report</h1>");
    html.push_str(&format!(
        "<p class=\"muted\">Generated at Unix time {}.</p></header>\n",
        data.now
    ));

    html.push_str("<section id=\"score\"><h2>Risk score</h2>");
    html.push_str(&format!(
        "<p class=\"score\">{} / 100 &mdash; {}</p>\n",
        data.score.score,
        renderer.text(data.score.level)
    ));
    html.push_str(&format!(
        "<p id=\"summary\">{}</p>\n",
        renderer.text(&data.score.summary)
    ));
    if !data.score.factors.is_empty() {
        html.push_str("<ul class=\"factors\">");
        for factor in &data.score.factors {
            html.push_str(&format!(
                "<li>{}: {} point(s) (count {})</li>",
                renderer.text(factor.label),
                factor.points,
                factor.count
            ));
        }
        html.push_str("</ul>\n");
    }
    html.push_str("</section>\n");

    html.push_str("<section id=\"top-risks\"><h2>Top risks</h2>");
    if data.score.top_risks.is_empty() {
        html.push_str("<p>No exposure risks detected.</p>\n");
    } else {
        html.push_str("<ul>");
        for risk in &data.score.top_risks {
            html.push_str(&format!("<li>{}</li>", renderer.text(risk)));
        }
        html.push_str("</ul>\n");
    }
    html.push_str("</section>\n");

    let counts = category_counts(&data.profiles);
    html.push_str("<section id=\"profiles\"><h2>Profiles by category</h2>");
    if data.profiles.is_empty() {
        html.push_str("<p>No profiles recorded.</p>\n");
    } else {
        let mut ordered = CATEGORIES.to_vec();
        for category in counts.keys() {
            if !ordered.contains(&category.as_str()) {
                ordered.push(category.as_str());
            }
        }
        for category in ordered {
            let Some(count) = counts.get(category) else {
                continue;
            };
            if *count == 0 {
                continue;
            }
            html.push_str(&format!(
                "<h3>{} ({})</h3>\n<ul>",
                renderer.text(&category_label(category)),
                count
            ));
            for profile in data
                .profiles
                .iter()
                .filter(|profile| profile.category == category)
            {
                html.push_str("<li>");
                html.push_str(&format!(
                    "<strong>{}</strong>",
                    renderer.profile_label(profile)
                ));
                html.push_str(&format!(
                    " &mdash; state: {}",
                    renderer.text(&profile.state)
                ));
                if !profile.username.trim().is_empty() {
                    html.push_str(&format!(
                        ", username: {}",
                        renderer.text(profile.username.trim())
                    ));
                }
                if !profile.url.trim().is_empty() {
                    html.push_str(&format!(", profile: {}", renderer.link(&profile.url)));
                }
                if !profile.public_name.trim().is_empty() {
                    html.push_str(&format!(
                        ", public name: {}",
                        renderer.text(profile.public_name.trim())
                    ));
                }
                if !profile.public_photo_url.trim().is_empty() {
                    html.push_str(&format!(
                        ", photo: {}",
                        renderer.link(&profile.public_photo_url)
                    ));
                }
                if let Some(location) = &profile.location {
                    html.push_str(&format!(
                        ", location: {} ({}, {:.4}, {:.4})",
                        renderer.text(location.label.trim()),
                        renderer.text(&location.precision),
                        location.latitude,
                        location.longitude
                    ));
                }
                if !profile.display_name.trim().is_empty() {
                    html.push_str(&format!(
                        ", display name: {}",
                        renderer.text(profile.display_name.trim())
                    ));
                }
                if !profile.public_profile_url.trim().is_empty() {
                    html.push_str(&format!(
                        ", public profile: {}",
                        renderer.link(&profile.public_profile_url)
                    ));
                }
                html.push_str("</li>");
            }
            html.push_str("</ul>\n");
        }
        html.push_str(&format!(
            "<p class=\"muted\">Profiles by category: {}</p>\n",
            renderer.text(&format_category_counts(&counts))
        ));
    }
    html.push_str("</section>\n");

    html.push_str("<section id=\"activity\"><h2>Active footprint</h2>");
    if data.activities.is_empty() {
        html.push_str("<p>No profile activity recorded.</p>\n");
    } else {
        html.push_str("<ol>");
        for activity in &data.activities {
            html.push_str(&format!(
                "<li><strong>{}</strong> &mdash; {} at Unix time {}</li>",
                renderer.text(activity.title.trim()),
                renderer.text(&activity.kind),
                activity.timestamp
            ));
        }
        html.push_str("</ol>\n");
    }
    html.push_str("</section>\n");

    html.push_str("<section id=\"timeline\"><h2>Timeline</h2>");
    if data.timeline.is_empty() {
        html.push_str("<p>No timeline events recorded.</p>\n");
    } else {
        html.push_str("<ol>");
        for event in &data.timeline {
            html.push_str(&format!(
                "<li><strong>{}</strong> &mdash; {} at Unix time {}</li>",
                renderer.text(event.title.trim()),
                renderer.text(&event.kind),
                event.timestamp
            ));
        }
        html.push_str("</ol>\n");
    }
    html.push_str("</section>\n");

    html.push_str("<section id=\"locations\"><h2>Locations</h2>");
    if data.locations.is_empty() {
        html.push_str("<p>No locations recorded.</p>\n");
    } else {
        html.push_str("<ul>");
        for location in &data.locations {
            html.push_str(&format!(
                "<li>{} &mdash; {}, {:.4}, {:.4}</li>",
                renderer.text(location.label.trim()),
                renderer.text(&location.precision),
                location.latitude,
                location.longitude
            ));
        }
        html.push_str("</ul>\n");
    }
    html.push_str("</section>\n");

    html.push_str("<section id=\"plan\"><h2>Action plan</h2>");
    if data.plan.is_empty() {
        html.push_str("<p>No action steps needed.</p>\n");
    } else {
        html.push_str("<ol class=\"plan\">");
        for step in &data.plan {
            html.push_str(&format!(
                "<li data-step=\"{}\"><span class=\"done\">[{}]</span> {}",
                renderer.text(&step.id),
                if step.done { "x" } else { " " },
                renderer.text(&step.text)
            ));
            if !step.links.is_empty() {
                html.push_str(" <span class=\"links\">");
                for link in &step.links {
                    html.push_str(&format!("{} ", renderer.link(link)));
                }
                html.push_str("</span>");
            }
            html.push_str("</li>");
        }
        html.push_str("</ol>\n");
    }
    html.push_str("</section>\n</body>\n</html>\n");
    html
}

fn format_category_counts(counts: &BTreeMap<String, usize>) -> String {
    counts
        .iter()
        .map(|(category, count)| format!("{}: {}", category_label(category), count))
        .collect::<Vec<_>>()
        .join(", ")
}
