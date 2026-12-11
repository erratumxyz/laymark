//! Model Context Protocol server on stdio: newline-delimited JSON-RPC 2.0.
//!
//! Tools:
//! - `storage_layout`: runtime bytecode (hex) in, the recovered layout out.
//! - `storage_layout_at`: a JSON-RPC endpoint and an address in, the recovered layout out.

use std::io::{self, Write};

use laymark::{Line, Options};
use serde_json::{Value, json};

use crate::analyze::{self, Chain, Surface};
use crate::rpc;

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
width (bytes), kind (scalar, map, dyn_array, bytes), readers and writers. Readers and writers are \
4-byte function selectors (0x-prefixed hex) without names: laymark has no ABI, so look a selector up in \
a signature database to name the function. The result also has truncated (true when the analysis budget \
ran out, so the layout may be incomplete) and, when there is something to know, note (the code looks \
like a proxy, or has no storage variables). An empty variables list is never silent: read note.";
    let budget = "Analysis budget in milliseconds, 1 to 10000 (default 2000). A larger budget finds more \
on big contracts and gives steadier output; truncated says when it ran out.";
    json!([
        {
            "name": "storage_layout",
            "title": "Storage layout from bytecode",
            "description": format!("Recover the storage layout of an EVM contract from its runtime bytecode. No source or ABI needed. {layout_out}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bytecode": {"type": "string", "description": "Runtime bytecode as hex, with or without 0x."},
                    "budget_ms": {"type": "integer", "minimum": 1, "maximum": 10000, "description": budget}
                },
                "required": ["bytecode"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        },
        {
            "name": "storage_layout_at",
            "title": "Storage layout of a deployed contract",
            "description": format!("Read a deployed contract's runtime code with eth_getCode and recover its storage layout. A proxy's own layout is nearly empty: the result then says so in note and names the implementation, and follow_proxy reads the implementation and analyses that. {layout_out}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "rpc_url": {"type": "string", "description": "JSON-RPC endpoint of the chain. An endpoint on a private or loopback address is refused: that is a server-side setting (LAYMARK_ALLOW_PRIVATE_RPC in the server's environment), and a tool call cannot change it."},
                    "address": {"type": "string", "description": "Contract address."},
                    "block": {"type": "string", "description": "Block number (decimal or 0x hex) or tag: latest, earliest, pending, safe, finalized (default latest)."},
                    "budget_ms": {"type": "integer", "minimum": 1, "maximum": 10000, "description": budget},
                    "follow_proxy": {"type": "boolean", "description": "If the address is a proxy (EIP-1167 clone, EIP-1967, EIP-1822, beacon, EIP-7702), read its implementation from the chain and analyse that instead (default false)."}
                },
                "required": ["rpc_url", "address"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": true}
        }
    ])
}

fn bad(name: &str, why: impl std::fmt::Display) -> String {
    format!("invalid argument \"{name}\": {why}")
}

fn string<'a>(args: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(v) => Err(bad(name, format_args!("expected a string, got {v}"))),
    }
}

fn required<'a>(args: &'a Value, name: &str) -> Result<&'a str, String> {
    string(args, name)?.ok_or_else(|| format!("missing argument \"{name}\""))
}

fn boolean(args: &Value, name: &str) -> Result<bool, String> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(v) => Err(bad(name, format_args!("expected true or false, got {v}"))),
    }
}

fn budget_ms(args: &Value) -> Result<u64, String> {
    match args.get("budget_ms") {
        None | Some(Value::Null) => Ok(analyze::SINGLE_BUDGET_MS),
        Some(v) => match v.as_u64() {
            Some(n) if (1..=10_000).contains(&n) => Ok(n),
            _ => Err(bad(
                "budget_ms",
                format_args!("{v} is not an integer from 1 to 10000"),
            )),
        },
    }
}

fn call(name: &str, args: &Value) -> Result<(Value, String), CallError> {
    if !matches!(name, "storage_layout" | "storage_layout_at") {
        return Err(CallError::UnknownTool(name.to_string()));
    }
    let opts = Options::new().with_budget_ms(budget_ms(args)?);
    let report = match name {
        "storage_layout" => {
            let hex = required(args, "bytecode")?;
            let code = laymark::hex_decode(hex.trim()).ok_or_else(|| {
                bad(
                    "bytecode",
                    "it is not hex (0x-prefixed or bare, an even number of digits)",
                )
            })?;
            analyze::analyze(code, &opts, None, false, Surface::Mcp)?
        }
        "storage_layout_at" => {
            let url = required(args, "rpc_url")?;
            let addr = required(args, "address")?;
            let block = string(args, "block")?.unwrap_or("latest");
            let follow = boolean(args, "follow_proxy")?;
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(bad("rpc_url", "it must start with http:// or https://").into());
            }
            let address = rpc::parse_address(addr).map_err(|e| bad("address", e))?;
            let block = rpc::normalize_block(block).map_err(|e| bad("block", e))?;
            let code = rpc::get_code(url, addr, &block)?;
            let chain = Chain {
                url,
                address,
                block: &block,
            };
            analyze::analyze(code, &opts, Some(&chain), follow, Surface::Mcp)?
        }
        _ => return Err(CallError::UnknownTool(name.to_string())),
    };
    let mut notes = report.notes;
    if report.truncated {
        notes.push(format!(
            "the analysis hit its {} ms budget before it finished, so the layout may be incomplete; \
pass a larger budget_ms",
            opts.budget_ms
        ));
    }
    let answer = analyze::Answer {
        variables: &report.variables,
        truncated: report.truncated,
        note: (!notes.is_empty()).then(|| notes.join("; ")),
    };
    // The text is the same JSON as the structured content, in a reader-friendly field order.
    let text = serde_json::to_string(&answer).expect("serializes");
    let out = serde_json::to_value(&answer).expect("serializes");
    Ok((out, text))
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
                Ok((structured, text)) => {
                    json!({"content": [{"type": "text", "text": text}], "structuredContent": structured, "isError": false})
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
    loop {
        let status = match laymark::read_line_bounded(&mut reader, &mut line) {
            Ok(Line::Eof) | Err(_) => break,
            Ok(s) => s,
        };
        if line.trim().is_empty() && status == Line::Complete {
            continue;
        }
        let parsed = if status == Line::TooLong {
            Err(())
        } else {
            serde_json::from_str::<Value>(&line).map_err(|_| ())
        };
        let reply = match parsed {
            Ok(msg) => handle(&msg),
            Err(()) => Some(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_without_budget_ms_gets_two_seconds() {
        assert_eq!(budget_ms(&json!({})), Ok(2000));
        assert_eq!(budget_ms(&json!({"budget_ms": null})), Ok(2000));
    }

    #[test]
    fn budget_ms_overrides_the_default() {
        assert_eq!(budget_ms(&json!({"budget_ms": 40})), Ok(40));
        assert_eq!(budget_ms(&json!({"budget_ms": 10000})), Ok(10000));
        assert!(budget_ms(&json!({"budget_ms": 0})).is_err());
        assert!(budget_ms(&json!({"budget_ms": 10001})).is_err());
    }
}
