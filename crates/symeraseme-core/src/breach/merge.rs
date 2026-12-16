//! Provider merge rule: one entry per (breach name, domain) with source
//! attribution.

use super::{Exposure, dedup_classes, exposure_key, normalize_domain};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An exposure merged across providers. Serializes with the flattened
/// [`Exposure`] fields plus a `sources` array.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MergedExposure {
    #[serde(flatten)]
    pub exposure: Exposure,
    pub sources: Vec<String>,
}

/// Merge provider results by normalized breach name and domain.
///
/// The first occurrence keeps its position and fills missing metadata from
/// later duplicates. Classes are unioned, records take the maximum, and each
/// provider name is listed once in first-seen order.
pub fn merge_exposures(results: &[(&str, Vec<Exposure>)]) -> Vec<MergedExposure> {
    let mut merged: Vec<MergedExposure> = Vec::new();
    let mut positions: BTreeMap<(String, String), usize> = BTreeMap::new();

    for (source, exposures) in results {
        let source = source.trim();
        for exposure in exposures {
            let key = exposure_key(exposure);
            if let Some(&position) = positions.get(&key) {
                merge_into(&mut merged[position], exposure);
                add_source(&mut merged[position].sources, source);
            } else {
                let mut clean = exposure.clone();
                clean.breach = clean.breach.trim().to_owned();
                clean.domain = normalize_domain(&clean.domain);
                clean.breach_date = clean.breach_date.trim().to_owned();
                clean.password_risk = clean.password_risk.trim().to_ascii_lowercase();
                clean.description = clean.description.trim().to_owned();
                clean.classes = dedup_classes(clean.classes.iter().cloned());
                let mut sources = Vec::new();
                add_source(&mut sources, source);
                positions.insert(key, merged.len());
                merged.push(MergedExposure {
                    exposure: clean,
                    sources,
                });
            }
        }
    }

    merged
}

fn add_source(sources: &mut Vec<String>, source: &str) {
    if source.is_empty() {
        return;
    }
    if !sources
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(source))
    {
        sources.push(source.to_owned());
    }
}

fn is_unknown(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown")
}

fn merge_into(target: &mut MergedExposure, incoming: &Exposure) {
    let exposure = &mut target.exposure;
    if is_unknown(&exposure.breach) && !is_unknown(&incoming.breach) {
        exposure.breach = incoming.breach.trim().to_owned();
    }
    if is_unknown(&exposure.domain) {
        let domain = normalize_domain(&incoming.domain);
        if !is_unknown(&domain) {
            exposure.domain = domain;
        }
    }
    if is_unknown(&exposure.breach_date) && !is_unknown(&incoming.breach_date) {
        exposure.breach_date = incoming.breach_date.trim().to_owned();
    }
    if is_unknown(&exposure.password_risk) && !is_unknown(&incoming.password_risk) {
        exposure.password_risk = incoming.password_risk.trim().to_ascii_lowercase();
    }
    if exposure.description.trim().is_empty() && !incoming.description.trim().is_empty() {
        exposure.description = incoming.description.trim().to_owned();
    }
    exposure.records = exposure.records.max(incoming.records);
    let classes = exposure
        .classes
        .iter()
        .cloned()
        .chain(incoming.classes.iter().cloned());
    exposure.classes = dedup_classes(classes);
}
