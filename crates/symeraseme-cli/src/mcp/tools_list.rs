//! Transport-independent MCP `tools/list` contract.
//!
//! This slice deliberately stops at one request and response.  MCP-001a's
//! transport parser can call [`tools_list`] after rebasing this file into the
//! shared `mcp` module.

use serde::Serialize;
use serde_json::Value;
use symeraseme_core::jsonorder::go_map_order;

const TOOL_CATALOGUE: &[u8] = include_bytes!("../../../../internal/mcp/tools.json");

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToolsListOutcome {
    Response(Vec<u8>),
    Notification,
    ParseError,
}

#[derive(Serialize)]
struct Response<'a> {
    jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<ToolsResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
    id: &'a Value,
}

#[derive(Serialize)]
struct ToolsResult {
    tools: Vec<Value>,
}

#[derive(Serialize)]
struct RpcError {
    code: i32,
    message: &'static str,
}

/// Handle one JSON-RPC `tools/list` request without transport concerns.
pub(crate) fn tools_list(raw: &[u8]) -> ToolsListOutcome {
    let Ok(request) = serde_json::from_slice::<Value>(raw) else {
        return ToolsListOutcome::ParseError;
    };
    let Some(request) = request.as_object() else {
        return ToolsListOutcome::ParseError;
    };

    let Some(jsonrpc) = request.get("jsonrpc").and_then(Value::as_str) else {
        return invalid_request(request.get("id"));
    };
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return invalid_request(request.get("id"));
    };
    if jsonrpc != "2.0" || method.is_empty() {
        return invalid_request(request.get("id"));
    }
    if method != "tools/list" && method != "list_tools" {
        return invalid_request(request.get("id"));
    }

    let notification = !request.contains_key("id");
    if notification {
        return ToolsListOutcome::Notification;
    }

    let id = request.get("id").expect("contains_key checked");
    if !matches!(id, Value::Null | Value::String(_) | Value::Number(_)) {
        return invalid_request(Some(id));
    }
    if let Some(params) = request.get("params")
        && !params.is_null()
        && !params.is_object()
    {
        return response_error(id, -32602, "invalid params");
    }

    response_tools(id, catalogue_tools())
}

/// The tools the server lists and validates calls against: the embedded
/// catalogue with the post-cutover contract changes applied on top of it.
///
/// The recorded catalogue (`internal/mcp/tools.json`) and the frozen
/// `tools/list` records stay untouched history; each post-cutover change is an
/// explicit, narrow override here (#1296: the compact `get_dashboard_data`;
/// #1342: the paged `list_brokers`).
pub(crate) fn catalogue_tools() -> Vec<Value> {
    let catalogue = serde_json::from_slice::<Catalogue>(TOOL_CATALOGUE)
        .expect("Go MCP catalogue is valid JSON");
    let mut tools = Vec::with_capacity(catalogue.tools.len() + 1);
    for mut tool in catalogue.tools {
        let name = tool.get("name").and_then(Value::as_str).map(str::to_owned);
        match name.as_deref() {
            Some("get_dashboard_data") => tool = compact_dashboard_tool(),
            Some("list_brokers") => tool = paged_brokers_tool(),
            // #1392: plan exactly the brokers named in `broker_ids`.
            Some("plan_create") => tool = with_broker_ids(tool),
            _ => {}
        }
        tools.push(tool);
        // #1375: the one tool added after the Go catalogue was frozen.
        if name.as_deref() == Some("manual_tasks_complete") {
            tools.push(manual_tasks_send_tool());
        }
    }
    tools
}

/// `manual_tasks_send` since #1375: send a due reminder by email.
fn manual_tasks_send_tool() -> Value {
    serde_json::json!({
        "name": "manual_tasks_send",
        "description": "Send the reminder of a pending reminder_due task by email as a reply to the original request, then complete the task. Needs SYMERASEME_SMTP_* and, unless dry_run, a consent token from grant execute.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "task_id": {
                    "type": "integer",
                    "description": "Manual task ID"
                },
                "dry_run": {
                    "type": "boolean",
                    "description": "Return the reminder without sending",
                    "default": false
                },
                "consent_token": {
                    "type": "string",
                    "description": "Consent token value for destructive operations"
                },
                "consent_file": {
                    "type": "string",
                    "description": "Path to consent token file"
                }
            },
            "required": ["task_id"]
        }
    })
}

/// `plan_create` since #1392: the recorded entry gains `broker_ids`, and its
/// description says so.
///
/// The entry is edited in place instead of being rewritten, so every other
/// recorded field (types, descriptions, the required list) stays exactly as
/// `internal/mcp/tools.json` recorded it.
fn with_broker_ids(mut tool: Value) -> Value {
    let Some(object) = tool.as_object_mut() else {
        return tool;
    };
    object.insert(
        "description".to_owned(),
        serde_json::json!("Create a removal campaign plan selecting brokers by jurisdiction and law, or plan exactly the brokers named in broker_ids."),
    );
    let Some(properties) = object
        .get_mut("inputSchema")
        .and_then(|schema| schema.get_mut("properties"))
        .and_then(Value::as_object_mut)
    else {
        return tool;
    };
    properties.insert(
        "broker_ids".to_owned(),
        serde_json::json!({
            "type": "array",
            "items": { "type": "string" },
            "description": "Plan exactly these broker ids, in this order. An unknown id is an error; the metadata filters and max_brokers do not apply."
        }),
    );
    tool
}

/// `list_brokers` since #1342: bounded summary pages with an opaque cursor.
fn paged_brokers_tool() -> Value {
    serde_json::json!({
        "name": "list_brokers",
        "description": "Return filtered brokers from the registry. Bounded, paged summary by default; use limit, cursor and detail for full records.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "jurisdiction": {
                    "type": "string",
                    "description": "Filter by jurisdiction (e.g. GDPR, CCPA)"
                },
                "law": {
                    "type": "string",
                    "description": "Filter by specific law"
                },
                "priority": {
                    "type": "string",
                    "description": "Filter by priority level"
                },
                "category": {
                    "type": "string",
                    "description": "Filter by broker category"
                },
                "include_disabled": {
                    "type": "boolean",
                    "description": "Include disabled brokers",
                    "default": false
                },
                "status": {
                    "type": "string",
                    "enum": ["active", "deprecated", "merged", "out-of-business"],
                    "description": "Broker lifecycle status filter (defaults to active)",
                    "default": "active"
                },
                "include_inactive": {
                    "type": "boolean",
                    "description": "Include deprecated, merged, and out-of-business brokers",
                    "default": false
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum brokers per page (1..500, default 50)",
                    "default": 50
                },
                "cursor": {
                    "type": "string",
                    "description": "Opaque continuation cursor returned as next_cursor"
                },
                "detail": {
                    "type": "string",
                    "enum": ["summary", "full"],
                    "description": "summary returns id, name, category, priority and status; full returns complete broker records",
                    "default": "summary"
                }
            }
        }
    })
}

/// `get_dashboard_data` since #1296: compact by default, sized by arguments.
fn compact_dashboard_tool() -> Value {
    serde_json::json!({
        "name": "get_dashboard_data",
        "description": "Return aggregated dashboard data: campaigns, request status counts (totals and by_status), broker status, and recent events. Compact by default: the 20 brokers needing the most attention and no per-campaign request lists. Use limit, summary_only and include_requests to resize.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "limit": {
                    "type": "integer",
                    "description": "Most brokers in broker_status, chosen by overdue then pending then total requests; 0 lists every broker",
                    "default": 20
                },
                "summary_only": {
                    "type": "boolean",
                    "description": "Return only totals, by_status and campaign counters: no broker_status, recent_events or requests",
                    "default": false
                },
                "include_requests": {
                    "type": "boolean",
                    "description": "Include every request under its campaign (can be very large)",
                    "default": false
                }
            }
        }
    })
}

#[derive(serde::Deserialize)]
struct Catalogue {
    tools: Vec<Value>,
}

fn invalid_request(id: Option<&Value>) -> ToolsListOutcome {
    let id = id.unwrap_or(&Value::Null);
    response_error(id, -32600, "invalid request")
}

fn response_tools(id: &Value, tools: Vec<Value>) -> ToolsListOutcome {
    // Go decodes the catalogue into `map[string]any` and re-encodes it, so each
    // tool is emitted with sorted keys rather than in the catalogue's order.
    let tools = tools.into_iter().map(go_map_order).collect();
    ToolsListOutcome::Response(encode_response(&Response {
        jsonrpc: "2.0",
        result: Some(ToolsResult { tools }),
        error: None,
        id,
    }))
}

fn response_error(id: &Value, code: i32, message: &'static str) -> ToolsListOutcome {
    ToolsListOutcome::Response(encode_response(&Response {
        jsonrpc: "2.0",
        result: None,
        error: Some(RpcError { code, message }),
        id,
    }))
}

fn encode_response(response: &Response<'_>) -> Vec<u8> {
    let mut output = serde_json::to_vec(response).expect("MCP response is serializable");
    output.push(b'\n');
    super::envelope::go_escape_json_strings(&output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response_bytes(raw: &str) -> Vec<u8> {
        match tools_list(raw.as_bytes()) {
            ToolsListOutcome::Response(bytes) => bytes,
            other => panic!("expected response, got {other:?}"),
        }
    }

    fn expected_error(id: &str, code: i32, message: &str) -> Vec<u8> {
        format!(
            "{{\"jsonrpc\":\"2.0\",\"error\":{{\"code\":{code},\"message\":\"{message}\"}},\"id\":{id}}}\n"
        )
        .into_bytes()
    }

    #[test]
    fn non_json_and_non_object_payloads_are_parse_errors() {
        assert_eq!(tools_list(b"not json"), ToolsListOutcome::ParseError);
        assert_eq!(tools_list(b"[1,2]"), ToolsListOutcome::ParseError);
    }

    #[test]
    fn invalid_envelopes_are_invalid_requests_carrying_the_supplied_id() {
        for (name, request, id) in [
            ("missing jsonrpc", r#"{"id":1,"method":"tools/list"}"#, "1"),
            ("missing method", r#"{"jsonrpc":"2.0","id":1}"#, "1"),
            (
                "empty method",
                r#"{"jsonrpc":"2.0","id":1,"method":""}"#,
                "1",
            ),
            (
                "unknown method",
                r#"{"jsonrpc":"2.0","id":1,"method":"other"}"#,
                "1",
            ),
            (
                "wrong protocol",
                r#"{"jsonrpc":"1.0","id":1,"method":"tools/list"}"#,
                "1",
            ),
            (
                "non-scalar id",
                r#"{"jsonrpc":"2.0","id":true,"method":"tools/list"}"#,
                "true",
            ),
            ("absent id", r#"{"jsonrpc":"2.0","method":"other"}"#, "null"),
        ] {
            assert_eq!(
                response_bytes(request),
                expected_error(id, -32600, "invalid request"),
                "{name}"
            );
        }
    }

    #[test]
    fn non_object_params_are_invalid_params() {
        assert_eq!(
            response_bytes(r#"{"jsonrpc":"2.0","id":6,"method":"tools/list","params":[]}"#),
            expected_error("6", -32602, "invalid params")
        );
    }

    #[test]
    fn notifications_are_silent_and_the_list_tools_alias_is_accepted() {
        assert_eq!(
            tools_list(br#"{"jsonrpc":"2.0","method":"tools/list","params":{}}"#),
            ToolsListOutcome::Notification
        );
        let alias: serde_json::Value = serde_json::from_slice(&response_bytes(
            r#"{"jsonrpc":"2.0","id":7,"method":"list_tools"}"#,
        ))
        .expect("alias response is JSON");
        assert_eq!(alias["id"], 7);
        assert_eq!(
            alias["result"]["tools"].as_array().expect("tools").len(),
            27
        );
    }

    #[test]
    fn go_html_escaping_applies_to_string_ids() {
        let response = response_bytes(
            "{\"jsonrpc\":\"2.0\",\"id\":\"<>&\\u2028\\u2029\",\"method\":\"tools/list\"}",
        );
        let text = String::from_utf8(response).expect("response is UTF-8");
        assert!(text.contains("\\u003c"), "expected '<' escaped: {text}");
        assert!(text.contains("\\u003e"), "expected '>' escaped: {text}");
        assert!(text.contains("\\u0026"), "expected '&' escaped: {text}");
        assert!(
            text.contains("\\u2028") && text.contains("\\u2029"),
            "expected U+2028/U+2029 escaped: {text}"
        );
        let document: serde_json::Value =
            serde_json::from_str(text.trim_end()).expect("response JSON");
        assert_eq!(document["id"], "<>&\u{2028}\u{2029}");
    }
}
