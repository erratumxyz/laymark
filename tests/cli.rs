//! The binary: the README example and the MCP server.
#![cfg(feature = "cli")]

use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_laymark");

fn root(path: &str) -> String {
    format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn example_table_matches() {
    let out = Command::new(BIN)
        .args(["--table", &format!("@{}", root("examples/Packed.hex"))])
        .output()
        .unwrap();
    assert!(out.status.success());
    let want = std::fs::read_to_string(root("examples/Packed.table")).unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), want);
}

fn run_with_stdin(args: &[&str], input: &str) -> std::process::Output {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn bad_input_fails() {
    for args in [
        vec!["0xzz"],
        vec!["--budget-ms", "0", "0x00"],
        vec!["--nope"],
        vec!["--serve", "--table"],
        vec!["--serve", "0x00"],
        vec!["--steps", "0", "0x00"],
    ] {
        let out = Command::new(BIN).args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    let huge = "00".repeat(laymark::MAX_CODE_LEN + 1);
    let out = run_with_stdin(&["-"], &huge);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn stdin_and_serve() {
    let code = std::fs::read_to_string(root("examples/Packed.hex")).unwrap();
    let one = run_with_stdin(&["-"], &code);
    assert!(one.status.success());
    let served = run_with_stdin(
        &["--serve"],
        &format!("{}\nzz\n{}\n", code.trim(), code.trim()),
    );
    let lines: Vec<serde_json::Value> = std::str::from_utf8(&served.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1]["error"], "input is not hex");
    assert_eq!(lines[0], lines[2]);
    // The variables are what the CLI prints, and nothing was cut short.
    let cli: serde_json::Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_eq!(lines[0]["variables"], cli);
    assert_eq!(lines[0]["truncated"], false);
}

#[test]
fn rpc_errors_hide_the_url_key() {
    let out = Command::new(BIN)
        .args([
            "--rpc",
            "http://user:PW@127.0.0.1:1/KEY?apikey=KEY2",
            "0x1111111111111111111111111111111111111111",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("127.0.0.1:1"), "{err}");
    assert!(!err.contains("PW") && !err.contains("KEY"), "{err}");
}

#[test]
fn mcp_round_trip() {
    let code = std::fs::read_to_string(root("examples/Packed.hex")).unwrap();
    let mut child = Command::new(BIN)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "test", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "storage_layout", "arguments": {"bytecode": code.trim()}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "nope", "arguments": {}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {"name": "storage_layout", "arguments": {"bytecode": "zz"}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 6, "result": {}}),
        serde_json::json!([1, 2]),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for r in &requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let replies: Vec<serde_json::Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        replies.len(),
        6,
        "a notification or a response gets no reply"
    );
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "storage_layout"));
    let vars = replies[2]["result"]["structuredContent"]["variables"]
        .as_array()
        .unwrap();
    assert_eq!(vars.len(), 6);
    assert_eq!(vars[4]["kind"], "map");
    assert_eq!(replies[3]["error"]["code"], -32602);
    assert_eq!(replies[4]["result"]["isError"], true);
    assert_eq!(replies[5]["error"]["code"], -32600);
}

#[test]
fn mcp_keeps_known_protocol_versions_only() {
    let init = |v: &str| {
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": v}})
        .to_string()
            + "\n"
    };
    for (asked, got) in [("2025-03-26", "2025-03-26"), ("1999-01-01", "2025-06-18")] {
        let out = run_with_stdin(&["mcp"], &init(asked));
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["result"]["protocolVersion"], got);
    }
}
