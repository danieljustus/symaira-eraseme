// The immutable #1296 dashboard override names its clock with the retired
// crate's path; resolve that path to the shim in this test crate.
#[allow(unused_extern_crates)]
extern crate self as chrono;
#[path = "../src/mcp/chrono_shim.rs"]
mod chrono_shim;
pub(crate) use chrono_shim::{DateTime, Utc};

// `tools_list` now shares the Go-compatible HTML escaping with the response
// envelope, so the envelope module has to be compiled in here too.
#[path = "../src/mcp/envelope.rs"]
mod envelope;
#[path = "../src/mcp/tools_list.rs"]
mod tools_list;
// #1296/#1342: the two changed tools are compared through narrow, documented overrides.
#[path = "../../../rust-tests/brokers_paging.rs"]
mod brokers_paging;
#[path = "../../../rust-tests/dashboard_compact.rs"]
mod dashboard_compact;
// #1450: the optional `include_monitoring` dashboard input.
#[path = "../../../rust-tests/dashboard_monitoring.rs"]
mod dashboard_monitoring;
// #1375: the added `manual_tasks_send` entry.
#[path = "../../../rust-tests/manual_tasks_send.rs"]
mod manual_tasks_send;
// #1392: `plan_create`'s added `broker_ids` property.
#[path = "support/post_cutover_1392.rs"]
mod post_cutover_1392;

use tools_list::{ToolsListOutcome, tools_list};

const LIST_REQUEST: &[u8] =
    include_bytes!("../../../tests/fixtures/mcp-contract/mcp-002/tools-list.request.jsonl");
const LIST_RESPONSE: &[u8] =
    include_bytes!("../../../tests/fixtures/mcp-contract/mcp-002/tools-list.response.json");
const INVALID_PARAMS_REQUEST: &[u8] = include_bytes!(
    "../../../tests/fixtures/mcp-contract/mcp-002/tools-list.invalid-params.request.jsonl"
);
const INVALID_PARAMS_RESPONSE: &[u8] = include_bytes!(
    "../../../tests/fixtures/mcp-contract/mcp-002/tools-list.invalid-params.response.json"
);
const NOTIFICATION: &[u8] = include_bytes!(
    "../../../tests/fixtures/mcp-contract/mcp-002/tools-list.notification.request.jsonl"
);

/// Replaces exactly the recorded descriptions of the limited properties.
fn agent_limits(recorded: &[u8]) -> Vec<u8> {
    let mut text = String::from_utf8(recorded.to_vec()).expect("recorded UTF-8");
    for (count, old, new) in [
        (
            1,
            "OAuth2 access token or secret reference; resolved server-side and never returned",
            "OAuth2 access token. A secret reference is refused; stored credentials come from the IMAP_* variables of the server and are used only with IMAP_HOST",
        ),
        (
            2,
            "Output file path",
            "Path of a new file that ends in .html, .json or .csv",
        ),
        (
            1,
            "Output directory for config files",
            "Output directory for config files; existing files are not replaced",
        ),
        (
            1,
            "Project directory path",
            "Project directory path (only with dry_run)",
        ),
        (
            1,
            "Path to symeraseme binary",
            "Path to symeraseme binary (only with dry_run)",
        ),
        (
            1,
            "Virtualenv activate script path",
            "Virtualenv activate script path (only with dry_run)",
        ),
    ] {
        let old = format!("\"{old}\"");
        assert_eq!(text.matches(&old).count(), count, "{old}");
        text = text.replace(&old, &format!("\"{new}\""));
    }
    text.into_bytes()
}

#[test]
fn tools_list_matches_source_bound_response_shape() {
    let ToolsListOutcome::Response(response) = tools_list(LIST_REQUEST) else {
        panic!("tools/list request did not return a response");
    };
    // Recorded bytes, except the compact `get_dashboard_data` and paged
    // `list_brokers` entries (#1296, #1342), the added `manual_tasks_send`
    // (#1375), `plan_create`'s `broker_ids` (#1392) and the descriptions that
    // name the limits of an agent.
    let expected = post_cutover_1392::plan_create_broker_selection(LIST_RESPONSE);
    let expected = agent_limits(&expected);
    let historical =
        manual_tasks_send::with_manual_tasks_send_tool(&brokers_paging::with_paged_brokers_tool(
            &dashboard_monitoring::with_monitoring_dashboard_tool(
                &dashboard_compact::with_compact_dashboard_tool(&expected),
            ),
        ));
    let historical_stem = historical
        .strip_suffix(b"]},\"id\":2}\n")
        .expect("historical response ends with the result tail");
    assert!(
        response.starts_with(historical_stem),
        "historical tool definitions changed byte-for-byte"
    );
    let document = serde_json::from_slice::<serde_json::Value>(&response).expect("response JSON");
    let names = document
        .get("result")
        .and_then(|result| result.get("tools"))
        .and_then(serde_json::Value::as_array)
        .expect("result.tools");
    assert_eq!(names.len(), 35);
    let dashboard = names
        .iter()
        .find(|tool| tool["name"] == "get_dashboard_data")
        .expect("dashboard tool");
    assert_eq!(
        dashboard["inputSchema"]["properties"]["include_monitoring"]["type"],
        "boolean"
    );
    assert!(
        dashboard["description"]
            .as_str()
            .unwrap()
            .contains("include_monitoring")
    );
    assert_eq!(names[0]["name"], "redact_file");
    assert_eq!(names[12]["name"], "manual_tasks_send");
    assert_eq!(names[26]["name"], "grant");
    // #1448-#1461: eight additive monitoring/footprint tools are appended.
    assert_eq!(
        names[27..]
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "monitor_assets_list",
            "monitor_assets_update",
            "monitor_alerts_list",
            "monitor_alerts_show",
            "monitor_alerts_update",
            "footprint_overview",
            "footprint_profiles_list",
            "footprint_timeline",
        ]
    );
    for name in ["monitor_assets_update", "monitor_alerts_update"] {
        let tool = names
            .iter()
            .find(|tool| tool["name"] == name)
            .expect("write tool");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["properties"]["confirm"]["type"], "boolean");
        assert!(
            tool["description"]
                .as_str()
                .unwrap()
                .contains("confirm=true")
        );
    }
    for name in [
        "monitor_assets_list",
        "footprint_overview",
        "footprint_profiles_list",
    ] {
        let tool = names.iter().find(|tool| tool["name"] == name).unwrap();
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert!(
            !tool["description"]
                .as_str()
                .unwrap()
                .contains("network lookup tool"),
            "read tool description must not promise a lookup"
        );
    }
}

#[test]
fn tools_list_rejects_non_object_params() {
    assert_eq!(
        tools_list(INVALID_PARAMS_REQUEST),
        ToolsListOutcome::Response(INVALID_PARAMS_RESPONSE.to_vec())
    );
}

#[test]
fn tools_list_notifications_are_silent() {
    assert_eq!(tools_list(NOTIFICATION), ToolsListOutcome::Notification);
}
