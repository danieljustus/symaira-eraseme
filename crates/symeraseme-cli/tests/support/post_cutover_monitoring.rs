//! Narrow, explicit override for the post-cutover additions `footprint` and
//! `monitor` to the frozen root `--help` output.
//!
//! The recorded Go surface stays untouched history. Only the two added command
//! rows are inserted at their alphabetical positions; all other bytes remain
//! exactly as recorded (after the shared wording/description overrides).

#![allow(dead_code)]

const DASHBOARD_ROW: &str = "  generate-dashboard Generate an HTML dashboard file\n";
const FOOTPRINT_ROW: &str = "  footprint          Local digital footprint commands\n";
const PLAN_ROW: &str = "  plan               plan commands\n";
const MONITOR_ROW: &str = "  monitor            Local monitoring commands\n";

/// Inserts the `footprint` and `monitor` rows into the root help text.
pub fn root_help(recorded: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(recorded).expect("recorded root help is UTF-8");
    assert_eq!(
        text.matches(DASHBOARD_ROW).count(),
        1,
        "the root help must carry the generate-dashboard row exactly once"
    );
    assert_eq!(
        text.matches(PLAN_ROW).count(),
        1,
        "the root help must carry the plan row exactly once"
    );
    text.replace(DASHBOARD_ROW, &format!("{FOOTPRINT_ROW}{DASHBOARD_ROW}"))
        .replace(PLAN_ROW, &format!("{MONITOR_ROW}{PLAN_ROW}"))
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_footprint_and_monitor_once() {
        let input = format!("{DASHBOARD_ROW}{PLAN_ROW}").into_bytes();
        let output = String::from_utf8(root_help(&input)).unwrap();
        assert_eq!(
            output,
            format!("{FOOTPRINT_ROW}{DASHBOARD_ROW}{MONITOR_ROW}{PLAN_ROW}")
        );
    }
}
