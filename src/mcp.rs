//! Model Context Protocol server on stdio: newline-delimited JSON-RPC 2.0.
//!
//! Tools:
//! - `storage_layout`: runtime bytecode (hex) in, the recovered layout out.
//! - `storage_layout_at`: a JSON-RPC endpoint and an address in, the recovered layout out.

use std::io::{self, Write};

use serde_json::{Value, json};

const PROTOCOL: &str = "2025-06-18";
const SUPPORTED: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

enum CallError {
    /// The tool name is unknown: a protocol error.
    UnknownTool(String),
    /// The tool ran and failed: reported to the model as a tool result.
    Tool(String),
}

impl From<&str> for CallError {
    fn from(s: &str) -> Self {
        CallError::Tool(s.to_string())
    }
}

impl From<String> for CallError {
    fn from(s: String) -> Self {
        CallError::Tool(s)
    }
}

fn tools() -> Value {
    let layout_out = "Each variable: slot (32-byte hex), offset (bytes from the least significant end), \
width (bytes), kind (scalar, map, dyn_array, bytes), readers and writers (function selectors).";
    json!([
        {
            "name": "storage_layout",
            "title": "Storage layout from bytecode",
            "description": format!("Recover the storage layout of an EVM contract from its runtime bytecode. No source or ABI needed. {layout_out}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bytecode": {"type": "string", "description": "Runtime bytecode as hex, with or without 0x."},
                    "budget_ms": {"type": "integer", "minimum": 1, "maximum": 10000, "description": "Analysis budget in milliseconds (default 40)."}
                },
                "required": ["bytecode"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        },
        {
            "name": "storage_layout_at",
            "title": "Storage layout of a deployed contract",
            "description": format!("Read a deployed contract's runtime code with eth_getCode and recover its storage layout. For a proxy, pass the implementation address. {layout_out}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "rpc_url": {"type": "string", "description": "JSON-RPC endpoint of the chain."},
                    "address": {"type": "string", "description": "Contract address."},
                    "block": {"type": "string", "description": "Block number or tag (default latest)."},
                    "budget_ms": {"type": "integer", "minimum": 1, "maximum": 10000}
                },
                "required": ["rpc_url", "address"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": true}
        }
    ])
}

fn call(name: &str, args: &Value) -> Result<String, CallError> {
    let budget_ms = args
        .get("budget_ms")
        .and_then(Value::as_u64)
        .unwrap_or(40)
        .clamp(1, 10_000);
    let opts = laymark::Options { budget_ms };
    let code = match name {
        "storage_layout" => {
            let hex = args
                .get("bytecode")
                .and_then(Value::as_str)
                .ok_or("missing bytecode")?;
            laymark::hex_decode(hex.trim()).ok_or("bytecode is not hex")?
        }
        "storage_layout_at" => {
            let url = args
                .get("rpc_url")
                .and_then(Value::as_str)
                .ok_or("missing rpc_url")?;
            let addr = args
                .get("address")
                .and_then(Value::as_str)
                .ok_or("missing address")?;
            let block = args
                .get("block")
                .and_then(Value::as_str)
                .unwrap_or("latest");
            crate::rpc::get_code(url, addr, block)?
        }
        _ => return Err(CallError::UnknownTool(name.to_string())),
    };
    if code.len() > laymark::MAX_CODE_LEN {
        return Err(format!(
            "code is {} bytes, more than the {} laymark reads",
            code.len(),
            laymark::MAX_CODE_LEN
        )
        .into());
    }
    Ok(laymark::recover_json(&code, &opts))
}

fn error(id: Value, code: i64, message: String) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn handle(msg: &Value) -> Option<Value> {
    if !msg.is_object() {
        return Some(error(Value::Null, -32600, "invalid request".into()));
    }
    // Notifications (no id) and responses (no method) get no reply.
    let id = msg.get("id")?.clone();
    let method = msg.get("method")?.as_str().unwrap_or("");
    let result = match method {
        "initialize" => {
            let version = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| SUPPORTED.contains(v))
                .unwrap_or(PROTOCOL);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "laymark", "version": env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = msg
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let args = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            match call(name, &args) {
                Ok(text) => {
                    let vars: Value = serde_json::from_str(&text).unwrap_or(json!([]));
                    json!({"content": [{"type": "text", "text": text}], "structuredContent": {"variables": vars}, "isError": false})
                }
                Err(CallError::Tool(e)) => {
                    json!({"content": [{"type": "text", "text": e}], "isError": true})
                }
                Err(CallError::UnknownTool(t)) => {
                    return Some(error(id, -32602, format!("unknown tool: {t}")));
                }
            }
        }
        _ => return Some(error(id, -32601, format!("method not found: {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub fn serve() {
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut out = io::stdout().lock();
    let mut line = String::new();
    while laymark::read_line_bounded(&mut reader, &mut line).unwrap_or(false) {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(_) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}),
            ),
        };
        if let Some(r) = reply
            && writeln!(out, "{r}").and_then(|_| out.flush()).is_err()
        {
            break;
        }
    }
}
