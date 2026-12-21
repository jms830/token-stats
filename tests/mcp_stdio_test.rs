//! End-to-end piped stdio JSON-RPC 2.0 integration tests for `ccstat mcp`.

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::TempDir;

#[test]
fn test_ccstat_mcp_stdio_roundtrip() {
    let dir = TempDir::new().unwrap();
    let codex_sessions = dir.path().join("codex-sessions");
    std::fs::create_dir_all(&codex_sessions).unwrap();

    // Seed an isolated Codex rollout event so ccstat_quota and ccstat_alerts observe live data offline.
    let reset_epoch = (Utc::now() + Duration::minutes(40)).timestamp();
    let obs_ts = Utc::now().to_rfc3339();
    std::fs::write(
        codex_sessions.join("rollout-test.jsonl"),
        format!(
            "{{\"timestamp\":\"{obs_ts}\",\"payload\":{{\"rate_limits\":{{\"limit_id\":\"codex\",\"primary\":{{\"used_percent\":10.0,\"window_minutes\":300,\"resets_at\":{reset_epoch}}},\"plan_type\":\"pro\"}}}}}}\n"
        ),
    )
    .unwrap();

    let cfg_path = dir.path().join("quota.toml");
    let cache_path = dir.path().join("cache.json");
    let alerts_state_path = dir.path().join("alerts-state.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
cache_ttl_secs = 60
cache_path = "{}"

[codex]
enabled = true
sessions_dir = "{}"

[antigravity]
enabled = false

[zai]
enabled = false

[cliproxy]
enabled = false

[claude]
enabled = false

[omp]
enabled = false

[alerts]
cooldown_secs = 1800
state_path = "{}"
"#,
            cache_path.display(),
            codex_sessions.display(),
            alerts_state_path.display(),
        ),
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_ccstat"))
        .arg("mcp")
        .arg("--config")
        .arg(&cfg_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ccstat mcp");

    let requests = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "integration-test", "version": "0.1.0" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "ccstat_quota",
                "arguments": { "provider": "codex", "no_cache": true }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "ccstat_alerts",
                "arguments": { "deduplicate": true }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "ccstat_usage_summary",
                "arguments": { "days": 2, "provider": "claude" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "ccstat_usage_summary",
                "arguments": { "days": 999 }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "resources/list"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "resources/read",
            "params": { "uri": "ui://ccstat/quota" }
        }),
    ];

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        for req in &requests {
            writeln!(stdin, "{req}").unwrap();
        }
        stdin.flush().unwrap();
    }
    drop(child.stdin.take());

    let output = child.wait_with_output().expect("wait for ccstat mcp");
    assert!(
        output.status.success(),
        "ccstat mcp exited non-zero ({}): stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("valid utf8 stdout");
    let lines: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("each stdout line must be JSON-RPC"))
        .collect();

    // 9 messages including 1 notification -> 8 responses
    assert_eq!(lines.len(), 8, "unexpected stdout lines: {stdout}");

    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "ccstat-mcp");
    assert!(lines[0]["result"]["capabilities"]["resources"].is_object());

    assert_eq!(lines[1]["id"], 2);
    let tools = lines[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    assert_eq!(tools[0]["_meta"]["ui"]["resourceUri"], "ui://ccstat/quota");

    assert_eq!(lines[2]["id"], 3);
    assert_eq!(
        lines[2]["result"]["structuredContent"]["buckets"][0]["provider"],
        "codex"
    );
    assert_eq!(
        lines[2]["result"]["structuredContent"]["buckets"][0]["pacing"]["state"],
        "push_hard"
    );

    assert_eq!(lines[3]["id"], 4);
    assert_eq!(lines[3]["result"]["structuredContent"]["alert_count"], 1);

    assert_eq!(lines[4]["id"], 5);
    assert_eq!(lines[4]["result"]["structuredContent"]["days"], 2);
    assert_eq!(lines[4]["result"]["isError"], false);

    assert_eq!(lines[5]["id"], 6);
    assert_eq!(lines[5]["error"]["code"], -32602);

    assert_eq!(lines[6]["id"], 7);
    assert_eq!(
        lines[6]["result"]["resources"][0]["uri"],
        "ui://ccstat/quota"
    );

    assert_eq!(lines[7]["id"], 8);
    assert_eq!(
        lines[7]["result"]["contents"][0]["mimeType"],
        "text/html;profile=mcp-app"
    );
    let html = lines[7]["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(html.contains("codex"));
    assert!(html.contains("t3code://new"));
}
