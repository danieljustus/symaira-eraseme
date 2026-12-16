//! Narrow, explicit override for #1450: `get_dashboard_data` gains the optional
//! `include_monitoring` input while the compact default response stays
//! byte-stable. The recorded Go records stay untouched history.

#![allow(dead_code)]

/// The #1296 compact entry, pinned independently of the source.
const COMPACT_DASHBOARD_TOOL: &str = r#"{"description":"Return aggregated dashboard data: campaigns, request status counts (totals and by_status), broker status, and recent events. Compact by default: the 20 brokers needing the most attention and no per-campaign request lists. Use limit, summary_only and include_requests to resize.","inputSchema":{"properties":{"include_requests":{"default":false,"description":"Include every request under its campaign (can be very large)","type":"boolean"},"limit":{"default":20,"description":"Most brokers in broker_status, chosen by overdue then pending then total requests; 0 lists every broker","type":"integer"},"summary_only":{"default":false,"description":"Return only totals, by_status and campaign counters: no broker_status, recent_events or requests","type":"boolean"}},"type":"object"},"name":"get_dashboard_data"}"#;

/// `get_dashboard_data` since #1450, pinned independently of the source.
const MONITORING_DASHBOARD_TOOL: &str = r#"{"description":"Return aggregated dashboard data: campaigns, request status counts (totals and by_status), broker status, and recent events. Compact by default: the 20 brokers needing the most attention and no per-campaign request lists. Use limit, summary_only, include_requests and include_monitoring to resize.","inputSchema":{"properties":{"include_monitoring":{"default":false,"description":"Add the local monitoring summary to an explicit non-compact response","type":"boolean"},"include_requests":{"default":false,"description":"Include every request under its campaign (can be very large)","type":"boolean"},"limit":{"default":20,"description":"Most brokers in broker_status, chosen by overdue then pending then total requests; 0 lists every broker","type":"integer"},"summary_only":{"default":false,"description":"Return only totals, by_status and campaign counters: no broker_status, recent_events or requests","type":"boolean"}},"type":"object"},"name":"get_dashboard_data"}"#;

/// The recorded `tools/list` response with the #1296 compact tool replaced by
/// the #1450 monitoring-aware input schema.
pub fn with_monitoring_dashboard_tool(frozen: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(frozen).expect("tools/list is UTF-8");
    assert_eq!(
        text.matches(COMPACT_DASHBOARD_TOOL).count(),
        1,
        "tools/list must carry the compact get_dashboard_data entry exactly once"
    );
    text.replace(COMPACT_DASHBOARD_TOOL, MONITORING_DASHBOARD_TOOL)
        .into_bytes()
}
