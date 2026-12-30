//! The actual stdio process must answer before EOF and keep stdout protocol-only.

#[path = "support/go_source_pin.rs"]
mod go_source_pin;
#[path = "support/post_cutover_1295.rs"]
mod post_cutover_1295;
#[path = "support/post_cutover_1374.rs"]
mod post_cutover_1374;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[cfg(unix)]
#[allow(dead_code)] // The shared IMAP fixture also supports modes unused by this process test.
#[path = "../../symeraseme-core/tests/support/imap_server.rs"]
mod imap_server;

use base64::{Engine, engine::general_purpose::STANDARD};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

#[cfg(unix)]
use imap_server::{ScriptedImapServer, TlsMode};

fn wait_with_output_bounded(mut child: Child, case: &str) -> Output {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait().unwrap().is_some() {
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || sender.send(child.wait_with_output()).ok());
            return receiver
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|_| panic!("{case} stdio output pipe exceeded 15 seconds"))
                .unwrap();
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("{case} stdio process exceeded 15 seconds");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(unix)]
fn local_starttls_server() -> ScriptedImapServer {
    use rcgen::generate_simple_self_signed;
    use rustls::ServerConfig;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use std::sync::Arc;

    let certified = generate_simple_self_signed(vec!["127.0.0.1".to_owned()]).unwrap();
    let certificate: CertificateDer<'static> = certified.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certified.signing_key.serialize_der(),
    ));
    let config = ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![certificate], key)
    .unwrap();
    ScriptedImapServer::new_tls(Arc::new(config), TlsMode::StartTls).unwrap()
}

#[cfg(unix)]
#[test]
fn stdio_poll_inbox_default_dialer_reaches_local_starttls() {
    // Reachability proof only: the process uses native roots, while the source
    // Go MCP process has no equivalent local-root injection for byte parity.
    let server = local_starttls_server();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let nonce = format!("{nonce}-{}", unique_seq());
    let root = std::env::temp_dir().join(format!(
        "symeraseme-mcp003-starttls-{}-{nonce}",
        std::process::id()
    ));
    let home = root.join("home");
    let data = root.join("data");
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();

    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "poll_inbox",
            "arguments": {
                "host": "127.0.0.1",
                "port": server.port,
                "username": "process-proof@example.invalid",
                "since_days": 3650,
                "ssl": false,
                "folders": ["INBOX"]
            }
        }
    });
    // A fresh process gets the default empty in-memory HWM plus this private data dir.
    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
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
        .env("SYMERASEME_DATA_DIR", &data)
        // Without one the poll stops before it connects.
        .env("IMAP_PASSWORD", "unused")
        // An agent reaches only the server that is configured.
        .env("IMAP_HOST", "127.0.0.1")
        .env("IMAP_PORT", server.port.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{request}\n").as_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("poll_inbox stdio process did not finish within 15 seconds");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let response: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(
        stdout.lines().count(),
        1,
        "stdout must contain one MCP frame"
    );
    let message = response["error"]["message"].as_str().unwrap();
    assert_eq!(response["error"]["code"], -32603);
    assert!(message.contains("UnknownIssuer"), "{message}");
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success());

    let transcript = server.get_transcript();
    assert!(transcript.iter().any(|line| line.contains(" CAPABILITY")));
    assert!(transcript.iter().any(|line| line.contains(" STARTTLS")));
    assert!(!transcript.iter().any(|line| line.contains(" LOGIN")));
    assert!(data.join("symeraseme.db").is_file());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stdio_answers_each_request_before_eof_without_stdout_pollution() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/mcp-stream/cases.json"
    ))
    .unwrap();
    let expected =
        post_cutover_1295::server_info_version(fixture["cases"][0]["response"].as_str().unwrap());
    let expected: Vec<_> = expected.lines().collect();
    assert_eq!(expected.len(), 2);

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let nonce = format!("{nonce}-{}", unique_seq());
    let root =
        std::env::temp_dir().join(format!("symeraseme-stdio-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            sender.send(line.unwrap()).unwrap();
        }
    });

    input
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n")
        .unwrap();
    input.flush().unwrap();
    let first = receiver.recv_timeout(Duration::from_secs(5));
    if first.is_err() {
        child.kill().ok();
        panic!("stdio did not answer the first request before EOF");
    }
    input.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"initialize\"}\n").unwrap();
    input.flush().unwrap();
    let second = receiver.recv_timeout(Duration::from_secs(5));
    if second.is_err() {
        child.kill().ok();
        panic!("stdio did not answer the second request before EOF");
    }
    drop(input);
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("stdio did not exit after EOF");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    reader.join().unwrap();
    let stderr = std::io::read_to_string(child.stderr.take().unwrap()).unwrap();
    fs::remove_dir_all(&root).unwrap();

    assert!(status.success(), "stdio exited with {status}: {stderr}");
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
    assert_eq!(first.unwrap(), expected[0]);
    assert_eq!(second.unwrap(), expected[1]);
    assert!(
        receiver.try_recv().is_err(),
        "extra stdout after two responses"
    );
}

#[test]
fn malformed_stdio_process_matches_go_errors() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../rust-tests/parity/oracle/mcp-stdio-errors/cases.json"
    ))
    .unwrap();
    assert_eq!(fixture["source_revision"], "4e582f28");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
            .args(["mcp", "--stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(case["input"].as_str().unwrap().as_bytes())
            .unwrap();
        let output = wait_with_output_bounded(child, name);
        assert_eq!(
            output.status.code(),
            case["exit_code"].as_i64().map(|n| n as i32),
            "{name}: exit"
        );
        assert_eq!(
            output.stdout,
            post_cutover_1295::server_info_version(case["stdout"].as_str().unwrap()).as_bytes(),
            "{name}: stdout"
        );
        assert_eq!(
            output.stderr,
            case["stderr"].as_str().unwrap().as_bytes(),
            "{name}: stderr"
        );
    }
}

#[test]
fn stdio_process_matches_go_initialize_id_and_params_corpus() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/initialize_cases.json"
    ))
    .unwrap();
    assert_eq!(
        fixture["source_revision"],
        "a51c7f3c65218924ce1d505ad8389b2216f08c92"
    );
    assert_eq!(
        fixture["source_path"],
        "internal/mcp/server.go:180-207,377-389"
    );
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 78);
    let parse_errors = cases
        .iter()
        .filter(|case| case["parse_error"].as_bool().unwrap_or(false))
        .count();
    assert_eq!(parse_errors, 6, "pinned Go parse-error corpus size");
    assert_eq!(
        cases.len() - parse_errors,
        72,
        "pinned Go request corpus size"
    );

    let mut input = Vec::new();
    let mut expected = Vec::new();
    let mut request_count = 0;
    for case in cases {
        if case["parse_error"].as_bool().unwrap_or(false) {
            continue;
        }
        let request = case["request"]
            .as_str()
            .map(|value| value.as_bytes().to_vec())
            .or_else(|| {
                case["request_b64"]
                    .as_str()
                    .map(|value| STANDARD.decode(value).unwrap())
            })
            .expect("fixture request");
        input.extend_from_slice(&request);
        request_count += 1;
        if let Some(response) = case["response"].as_str() {
            expected.extend_from_slice(post_cutover_1295::server_info_version(response).as_bytes());
        }
    }
    assert_eq!(request_count, 72, "selected Go request corpus size");

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let nonce = format!("{nonce}-{}", unique_seq());
    let root =
        std::env::temp_dir().join(format!("symeraseme-mcp008-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (writer_tx, writer_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = stdin;
        let _ = writer_tx.send(stdin.write_all(&input));
    });
    let (stdout_tx, stdout_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut stdout = stdout;
        let _ = stdout_tx.send(stdout.read_to_end(&mut bytes).map(|_| bytes));
    });
    let (stderr_tx, stderr_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut stderr = stderr;
        let _ = stderr_tx.send(stderr.read_to_end(&mut bytes).map(|_| bytes));
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            fs::remove_dir_all(&root).ok();
            panic!("stdio did not finish the bounded initialize corpus");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let remaining = || deadline.saturating_duration_since(Instant::now());
    writer_rx
        .recv_timeout(remaining())
        .expect("bounded stdin write did not finish")
        .unwrap();
    let stdout = stdout_rx
        .recv_timeout(remaining())
        .expect("bounded stdout drain did not finish")
        .unwrap();
    let stderr = stderr_rx
        .recv_timeout(remaining())
        .expect("bounded stderr drain did not finish")
        .unwrap();
    fs::remove_dir_all(&root).unwrap();

    assert!(
        status.success(),
        "stdio exited with {}: {}",
        status,
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(stdout, expected, "response bytes diverged from Go corpus");
    assert!(
        stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
}

#[test]
fn stdio_process_matches_go_envelope_param_and_call_id_corpus() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/mcp-envelope/cases.json"
    ))
    .unwrap();
    assert_eq!(
        fixture["source_revision"],
        "a51c7f3c65218924ce1d505ad8389b2216f08c92"
    );
    assert_eq!(
        fixture["source_path"],
        "internal/mcp/server.go:180-251,377-389"
    );
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 20);

    let mut input = Vec::new();
    let mut expected = Vec::new();
    for case in cases {
        input.extend_from_slice(case["request"].as_str().unwrap().as_bytes());
        input.push(b'\n');
        if let Some(response) = case["response"].as_str() {
            expected.extend_from_slice(response.as_bytes());
        }
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let nonce = format!("{nonce}-{}", unique_seq());
    let root = std::env::temp_dir().join(format!(
        "symeraseme-mcp008-envelope-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let output = wait_with_output_bounded(child, "MCP envelope corpus");
    fs::remove_dir_all(&root).unwrap();

    assert!(
        output.status.success(),
        "stdio exited with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.stdout, expected,
        "response bytes diverged from Go corpus"
    );
    assert!(
        output.stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[cfg(unix)]
fn scheduler_tools_match_source_bound_go_with_private_crontab() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/mcp-003-scheduler/cases.json"
    ))
    .expect("scheduler oracle fixture");
    assert_eq!(
        fixture["source_revision"],
        "0d34c46348932b076086730f2adf72a23bef533a"
    );
    assert_eq!(
        fixture["source_files"],
        serde_json::json!([
            {
                "path": "internal/mcp/contract_handler.go",
                "sha256": "7cb51f367fe003621f691ae5dcdab731a88a01fa99ba6dc6403ddaff89edeef8"
            },
            {
                "path": "internal/scheduler/scheduler.go",
                "sha256": "46b18551267d75eeeeb675f1f6af00e3201c63e3db64307a174ccc5f327c3138"
            }
        ])
    );
    let source_bytes = [
        "internal/mcp/contract_handler.go",
        "internal/scheduler/scheduler.go",
    ]
    .map(|path| go_source_pin::current_source(ROOT, path));
    for (source, bytes) in fixture["source_files"]
        .as_array()
        .expect("source file metadata")
        .iter()
        .zip(source_bytes)
    {
        let actual_hash: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            actual_hash,
            source["sha256"].as_str().expect("source file hash"),
            "Go oracle source drift: {}",
            source["path"].as_str().expect("source file path")
        );
    }
    let cases = fixture["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 4);

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let nonce = format!("{nonce}-{}", unique_seq());
    let root = std::env::temp_dir().join(format!(
        "symeraseme-mcp-scheduler-{}-{nonce}",
        std::process::id()
    ));
    let home = root.join("home");
    let data = root.join("data");
    let tmp = root.join("tmp");
    let bin = root.join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let canonical_root = fs::canonicalize(&root).unwrap();
    let state = root.join("crontab");
    fs::write(&state, "# user schedule\n").unwrap();
    let fake_crontab = String::from(
        "#!/bin/sh\ncase \"$1\" in\n  -l)\n    [ -f \"$SCHEDULER_CRONTAB_STATE\" ] || exit 1\n    while IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$SCHEDULER_CRONTAB_STATE\"\n    ;;\n  *)\n    while IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$1\" > \"$SCHEDULER_CRONTAB_STATE\"\n    ;;\nesac\n",
    );
    fs::write(bin.join("crontab"), fake_crontab).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(bin.join("crontab"), fs::Permissions::from_mode(0o700)).unwrap();
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env_clear()
        .env("PATH", &bin)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("TMPDIR", &tmp)
        .env("SYMERASEME_DATA_DIR", &data)
        .env("SCHEDULER_CRONTAB_STATE", &state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        for case in cases {
            input
                .write_all(case["request"].as_str().unwrap().as_bytes())
                .unwrap();
            input.write_all(b"\n").unwrap();
        }
    }
    let output = wait_with_output_bounded(child, "scheduler install/status");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = String::from_utf8(output.stdout)
        .unwrap()
        .replace(canonical_root.to_string_lossy().as_ref(), "<SCHEDULE_ROOT>")
        .replace(root.to_string_lossy().as_ref(), "<SCHEDULE_ROOT>");
    // Post-cutover contract change #1374: only the daily tick, with its
    // wrappers under `<data_dir>/schedules`.
    let expected = cases
        .iter()
        .map(|case| {
            let response = case["response"].as_str().unwrap();
            if case["request"]
                .as_str()
                .unwrap()
                .contains("\"name\":\"schedule_install\"")
            {
                post_cutover_1374::mcp_install_response(
                    response,
                    "<SCHEDULE_ROOT>",
                    "<SCHEDULE_ROOT>/data/schedules",
                )
            } else {
                response.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .concat();
    assert_eq!(actual, expected);
    assert_eq!(fixture["side_effects"]["crontab_after_install"], true);

    let mut actual_files: Vec<_> = fs::read_dir(data.join("schedules"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    actual_files.sort();
    let expected_files = post_cutover_1374::cron_install_file_names(
        &fixture["side_effects"]["files_after_install"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
    );
    assert_eq!(actual_files, expected_files);
    assert_eq!(
        fs::read_to_string(state).unwrap(),
        fixture["side_effects"]["crontab_after_uninstall"]
    );
    fs::remove_dir_all(root).unwrap();

    let native_cases = fixture["native_install_cases"].as_array().unwrap();
    assert_eq!(native_cases.len(), 2);
    for case in native_cases {
        run_native_scheduler_case(case);
    }
}

#[test]
#[cfg(unix)]
fn scheduler_uninstall_and_status_stdio_match_source_bound_go() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/mcp-003-scheduler/cases.json"
    ))
    .expect("scheduler oracle fixture");
    assert_eq!(
        fixture["source_revision"],
        "0d34c46348932b076086730f2adf72a23bef533a"
    );
    let source_checks = [
        (
            go_source_pin::current_source(ROOT, "internal/mcp/contract_handler.go"),
            "7cb51f367fe003621f691ae5dcdab731a88a01fa99ba6dc6403ddaff89edeef8",
        ),
        (
            go_source_pin::current_source(ROOT, "internal/scheduler/scheduler.go"),
            "46b18551267d75eeeeb675f1f6af00e3201c63e3db64307a174ccc5f327c3138",
        ),
    ];
    for (index, (source, expected)) in source_checks.into_iter().enumerate() {
        assert_eq!(fixture["source_files"][index]["sha256"], expected);
        let digest: String = Sha256::digest(source)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(digest, expected, "Go scheduler oracle source drift");
    }

    let cases = fixture["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 4);
    let selected = [&cases[1], &cases[2], &cases[3]];
    assert_eq!(
        selected
            .iter()
            .map(|case| case["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "schedule_status_reports_the_installed_cron_block",
            "schedule_uninstall_removes_only_the_managed_cron_block",
            "schedule_status_reports_the_uninstalled_cron_block",
        ]
    );

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let nonce = format!("{nonce}-{}", unique_seq());
    let root = std::env::temp_dir().join(format!(
        "symeraseme-mcp-schedule-uninstall-{}-{nonce}",
        std::process::id()
    ));
    let home = root.join("home");
    let data = root.join("data");
    let tmp = root.join("tmp");
    let bin = root.join("bin");
    fs::create_dir(&root).unwrap();
    for dir in [&home, &data, &tmp, &bin] {
        fs::create_dir_all(dir).unwrap();
    }
    let state = root.join("crontab");
    fs::write(
        &state,
        "# user schedule\n# Symaira EraseMe scheduled tasks\n# owned entries\n# End Symaira EraseMe scheduled tasks\n",
    )
    .unwrap();
    fs::write(
        bin.join("crontab"),
        "#!/bin/sh\ncase \"$1\" in\n  -l)\n    [ -f \"$SCHEDULER_CRONTAB_STATE\" ] || exit 1\n    while IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$SCHEDULER_CRONTAB_STATE\"\n    ;;\n  *)\n    while IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$1\" > \"$SCHEDULER_CRONTAB_STATE\"\n    ;;\nesac\n",
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(bin.join("crontab"), fs::Permissions::from_mode(0o700)).unwrap();
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env_clear()
        .env("PATH", &bin)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("TMPDIR", &tmp)
        .env("SYMERASEME_DATA_DIR", &data)
        .env("SCHEDULER_CRONTAB_STATE", &state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        for case in selected {
            input
                .write_all(case["request"].as_str().unwrap().as_bytes())
                .unwrap();
            input.write_all(b"\n").unwrap();
        }
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            fs::remove_dir_all(&root).ok();
            panic!("schedule uninstall/status stdio replay exceeded 15 seconds");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let actual = String::from_utf8(output.stdout)
        .unwrap()
        .replace(root.to_string_lossy().as_ref(), "<SCHEDULE_ROOT>");
    let expected = selected
        .iter()
        .map(|case| case["response"].as_str().unwrap())
        .collect::<Vec<_>>()
        .concat();
    assert_eq!(actual, expected);
    assert_eq!(fs::read_to_string(state).unwrap(), "# user schedule\n");
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
fn run_native_scheduler_case(case: &serde_json::Value) {
    let request: serde_json::Value =
        serde_json::from_str(case["request"].as_str().unwrap()).unwrap();
    let platform = request["params"]["arguments"]["platform"].as_str().unwrap();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let nonce = format!("{nonce}-{}", unique_seq());
    let root = std::env::temp_dir().join(format!(
        "symeraseme-mcp-scheduler-{platform}-{}-{nonce}",
        std::process::id()
    ));
    let home = root.join("home");
    let data = root.join("data");
    let tmp = root.join("tmp");
    let bin = root.join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let canonical_root = fs::canonicalize(&root).unwrap();
    let command = if platform == "launchd" {
        "launchctl"
    } else {
        "systemctl"
    };
    fs::write(bin.join(command), "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(bin.join(command), fs::Permissions::from_mode(0o700)).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .current_dir(&root)
        .env_clear()
        .env("PATH", &bin)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("TMPDIR", &tmp)
        .env("SYMERASEME_DATA_DIR", &data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{}\n", case["request"].as_str().unwrap()).as_bytes())
        .unwrap();
    let output = wait_with_output_bounded(child, platform);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let actual = String::from_utf8(output.stdout)
        .unwrap()
        .replace(canonical_root.to_string_lossy().as_ref(), "<SCHEDULE_ROOT>")
        .replace(root.to_string_lossy().as_ref(), "<SCHEDULE_ROOT>");
    // Post-cutover contract change #1374: only the daily tick, with its
    // files under `<data_dir>/schedules`.
    let recorded = case["response"].as_str().unwrap();
    let expected = if case["request"]
        .as_str()
        .unwrap()
        .contains("\"name\":\"schedule_install\"")
    {
        post_cutover_1374::mcp_install_response(
            recorded,
            "<SCHEDULE_ROOT>",
            "<SCHEDULE_ROOT>/data/schedules",
        )
    } else {
        recorded.to_owned()
    };
    assert_eq!(actual, expected, "{}", case["name"]);

    let native_units = match platform {
        "launchd" => home.join("Library/LaunchAgents"),
        "systemd" => home.join("config/systemd/user"),
        _ => unreachable!(),
    };
    assert!(native_units.is_dir(), "{}", case["name"]);
    assert!(
        fs::read_dir(native_units).unwrap().next().is_some(),
        "{}",
        case["name"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn campaign_tools_match_source_bound_go_with_private_profile_store_and_consent() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mcp-contract/mcp-003-campaign/cases.json"
    ))
    .expect("campaign oracle fixture");
    assert_eq!(
        fixture["source_revision"],
        "0d34c46348932b076086730f2adf72a23bef533a"
    );
    assert_eq!(
        fixture["source_files"],
        serde_json::json!([
            {"path":"internal/mcp/contract_handler.go","sha256":"7cb51f367fe003621f691ae5dcdab731a88a01fa99ba6dc6403ddaff89edeef8"},
            {"path":"internal/campaign/campaign.go","sha256":"9ac7626cf372c64a1c229919603b3b6b77212eca688232d5c74d244424dcc49a"},
            {"path":"internal/campaign/planning.go","sha256":"ee3599dd7bf23acbc36848e47776fc37379ef41abf73d2a2400f52176c945bfd"},
            {"path":"internal/campaign/execution.go","sha256":"eb68d2e1ae49b4908407c26849c4f69d212dd115caae451ca3bcb4f54febaf7c"},
            {"path":"internal/campaign/webform.go","sha256":"2ba434e161ccd6ed64b8f883e44c1e211ee2c9c45a23a936bda9c7511746a398"},
            {"path":"internal/identity/profile.go","sha256":"c637ff49dd7bdd278e11b4ca874e6115e18a982da4bf36631bb7053e259b25bf"},
            {"path":"internal/identity/gate.go","sha256":"2f995708ea3106b5809fdc675252ec2569ba55c89b94638966b7b5f5e1d7399a"}
        ])
    );
    let source_bytes = [
        "internal/mcp/contract_handler.go",
        "internal/campaign/campaign.go",
        "internal/campaign/planning.go",
        "internal/campaign/execution.go",
        "internal/campaign/webform.go",
        "internal/identity/profile.go",
        "internal/identity/gate.go",
    ]
    .map(|path| go_source_pin::current_source(ROOT, path));
    for (source, bytes) in fixture["source_files"]
        .as_array()
        .expect("source file metadata")
        .iter()
        .zip(source_bytes)
    {
        let actual_hash: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            actual_hash,
            source["sha256"].as_str().expect("source file hash"),
            "Go oracle source drift: {}",
            source["path"].as_str().expect("source file path")
        );
    }
    assert_eq!(
        fixture["seed"],
        "tests/fixtures/mcp-contract/mcp-003-campaign/seed.sql"
    );
    let cases = fixture["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 5);

    for case in cases {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let nonce = format!("{nonce}-{}", unique_seq());
        let root = std::env::temp_dir().join(format!(
            "symeraseme-mcp-campaign-{}-{nonce}",
            std::process::id()
        ));
        let home = root.join("home");
        let data = root.join("data");
        let tmp = root.join("tmp");
        let bin = root.join("bin");
        let xdg = root.join("xdg");
        for directory in [&home, &data, &tmp, &bin, &xdg] {
            fs::create_dir_all(directory).unwrap();
        }
        if let Some(profile) = case["existing_profile"].as_str() {
            let path = root.join(profile);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"not-an-encrypted-profile").unwrap();
        }
        if case["seed"].as_bool().unwrap_or(false) {
            let store = symeraseme_core::storage::Store::open(data.join("symeraseme.db"))
                .expect("private seeded store");
            store
                .connection()
                .execute_batch(include_str!(
                    "../../../tests/fixtures/mcp-contract/mcp-003-campaign/seed.sql"
                ))
                .expect("campaign fixture seed");
            store.close().expect("close seeded store");
        }
        let token = if case["issue_consent"].as_bool().unwrap_or(false) {
            symeraseme_core::identity::ConsentStore::new(&data)
                .issue_token("execute", 600)
                .expect("private execute consent")
        } else {
            String::new()
        };
        let request = case["request"]
            .as_str()
            .expect("fixture request")
            .replace("$CONSENT_TOKEN", &token);
        let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
            .args(["mcp", "--stdio"])
            .current_dir(&root)
            .env_clear()
            .env("PATH", &bin)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("XDG_CONFIG_HOME", &xdg)
            .env("XDG_DATA_HOME", root.join("xdg-data"))
            .env("XDG_STATE_HOME", root.join("xdg-state"))
            .env("XDG_CACHE_HOME", root.join("xdg-cache"))
            .env("TMPDIR", &tmp)
            .env("SYMERASEME_DATA_DIR", &data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{request}\n").as_bytes())
            .unwrap();
        let output = wait_with_output_bounded(child, case["name"].as_str().unwrap());
        assert!(
            output.status.success(),
            "{}: {}",
            case["name"],
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stderr.is_empty(),
            "{}: {}",
            case["name"],
            String::from_utf8_lossy(&output.stderr)
        );
        let actual = String::from_utf8(output.stdout)
            .unwrap()
            .replace(root.to_string_lossy().as_ref(), "<CAMPAIGN_ROOT>");
        assert_eq!(
            actual,
            case["response"].as_str().expect("fixture response"),
            "{}",
            case["name"]
        );
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn malformed_stdio_exits_before_stdin_eof() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_symeraseme-rust"))
        .args(["mcp", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"nope").unwrap();
    input.flush().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("malformed stdio waited for EOF");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(1));
    assert_eq!(
        std::io::read_to_string(child.stderr.take().unwrap()).unwrap(),
        "invalid character 'o' in literal null (expecting 'u')\n"
    );
}

/// Per-process sequence: macOS clocks tick in microseconds, so pid+nanos alone
/// collides when parallel tests create their directories at the same instant.
fn unique_seq() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
