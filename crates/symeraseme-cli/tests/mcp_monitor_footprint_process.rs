//! Process-level contract for the additive monitoring/footprint MCP tools.
//! The legacy Go fixture stays untouched; the served catalogue is checked for
//! the additive entries and read-only tools must not create or initialize the
//! canonical store.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unique() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

#[test]
fn stdio_tools_list_and_read_only_monitor_footprint_payloads() {
    let root = std::env::temp_dir().join(format!(
        "symeraseme-monitor-process-{}-{}",
        std::process::id(),
        unique()
    ));
    let home = root.join("home");
    let data = root.join("data");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();

    let tools_list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let assets = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"monitor_assets_list","arguments":{}}}"#;
    let overview = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"footprint_overview","arguments":{}}}"#;
    let mut command = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"));
    command
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("SYMERASEME_DATA_DIR", &data);
    if let Some(profile_path) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile_path);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{tools_list}").unwrap();
        writeln!(stdin, "{assets}").unwrap();
        writeln!(stdin, "{overview}").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("mcp stdio process exceeded 15 seconds");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON-RPC line"))
        .collect();
    assert_eq!(lines.len(), 3, "one response per request");
    let tools = lines[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 35);
    for name in [
        "monitor_assets_list",
        "monitor_assets_update",
        "monitor_alerts_list",
        "monitor_alerts_show",
        "monitor_alerts_update",
        "footprint_overview",
        "footprint_profiles_list",
        "footprint_timeline",
    ] {
        assert!(tools.iter().any(|tool| tool["name"] == name), "{name}");
    }

    let assets_payload: serde_json::Value = serde_json::from_str(
        lines[1]["result"]["content"][0]["text"]
            .as_str()
            .expect("assets payload text"),
    )
    .unwrap();
    for key in ["assets", "settings", "monitoring", "notifications"] {
        assert!(assets_payload.get(key).is_some(), "missing {key}");
    }
    assert_eq!(assets_payload["assets"], serde_json::json!([]));
    assert_eq!(assets_payload["settings"]["enabled"], false);
    assert_eq!(assets_payload["monitoring"]["enabled"], false);
    assert_eq!(assets_payload["monitoring"]["unresolved"], 0);

    let footprint_payload: serde_json::Value = serde_json::from_str(
        lines[2]["result"]["content"][0]["text"]
            .as_str()
            .expect("footprint payload text"),
    )
    .unwrap();
    for key in [
        "score",
        "level",
        "summary",
        "top_risks",
        "profiles",
        "activity",
        "timeline",
        "locations",
        "plan",
        "report_html",
    ] {
        assert!(footprint_payload.get(key).is_some(), "missing {key}");
    }
    assert_eq!(footprint_payload["score"], 0);
    assert_eq!(footprint_payload["level"], "low");
    assert!(
        !data.join("symeraseme.db").exists(),
        "read-only process tools created the store"
    );
    fs::remove_dir_all(&root).unwrap();
}
