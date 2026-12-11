//! Proxies, empty accounts and budgets through the binary, against a mock JSON-RPC node.
#![cfg(feature = "cli")]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_laymark");

const USDC_PROXY: &str = "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48";
const USDC_IMPL: &str = "0x43506849d7c04f9138d1a2050bbf3a0c054402dd";
const POOL_CLONE: &str = "0xcdac0d6c6c59727a65f871236188350531885c43";
const POOL_IMPL: &str = "0xa4e46b4f701c62e14df11b48dce76a7d793cd6d7";
const COMET_PROXY: &str = "0xc3d688b66703497daa19211eedff47f25384cdc3";
const ROUTER: &str = "0x7a250d5630b4cf539739df2c5dacb4c659f2488d";
const WALLET: &str = "0x000000000000000000000000000000000000dead";
/// `tests/fixtures/needs_long_budget.hex`, served by the mock chain.
const SLOW: &str = "0x5555555555555555555555555555555555555555";
const DELEGATED: &str = "0x2222222222222222222222222222222222222222";
const OPENZEPPELIN_SLOT: &str =
    "0x7050c9e0f4ca769c69bd3a8ef740bc37934f8e2c036e5a723fd8ee048ed3f8c3";
const EIP1967_SLOT: &str = "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc";

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{name}", env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .trim()
        .to_string()
}

fn word(address: &str) -> String {
    format!("0x{:0>64}", address.trim_start_matches("0x"))
}

/// A chain served over HTTP: code by address, storage by (address, slot), call answers by
/// (address, data). Anything else is empty.
#[derive(Default)]
struct Chain {
    code: HashMap<String, String>,
    storage: HashMap<(String, String), String>,
    calls: HashMap<(String, String), String>,
}

impl Chain {
    fn answer(&self, req: &Value) -> Value {
        let p = &req["params"];
        let low = |v: &Value| v.as_str().unwrap_or("").to_lowercase();
        let result = match req["method"].as_str().unwrap_or("") {
            "eth_getCode" => self
                .code
                .get(&low(&p[0]))
                .cloned()
                .unwrap_or_else(|| "0x".into()),
            "eth_getStorageAt" => self
                .storage
                .get(&(low(&p[0]), low(&p[1])))
                .cloned()
                .unwrap_or_else(|| word("0")),
            "eth_call" => self
                .calls
                .get(&(low(&p[0]["to"]), low(&p[0]["data"])))
                .cloned()
                .unwrap_or_else(|| word("0")),
            m => {
                return json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32601, "message": format!("no {m}")}});
            }
        };
        json!({"jsonrpc": "2.0", "id": req["id"], "result": result})
    }

    /// Serves the chain on a free local port and returns its URL. The thread ends with the test
    /// process.
    fn serve(self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let chain = std::sync::Arc::new(self);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let chain = chain.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut len = 0usize;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap();
                        }
                    }
                    let mut body = vec![0; len];
                    reader.read_exact(&mut body).unwrap();
                    let req: Value = serde_json::from_slice(&body).unwrap();
                    let out = chain.answer(&req).to_string();
                    let mut stream = stream;
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                        out.len()
                    );
                });
            }
        });
        url
    }
}

/// The chain the proxy tests share: USDC (a pre-EIP-1967 OpenZeppelin proxy and its
/// implementation), an Aerodrome pool clone, a Compound Comet proxy, the Uniswap V2 router, a
/// wallet, and a wallet that delegates under EIP-7702.
fn chain() -> String {
    let mut c = Chain::default();
    let mut put = |address: &str, hex: String| {
        c.code.insert(address.to_string(), format!("0x{hex}"));
    };
    put(USDC_PROXY, fixture("tests/fixtures/proxy_usdc.hex"));
    put(USDC_IMPL, fixture("tests/fixtures/usdc_implementation.hex"));
    put(
        POOL_CLONE,
        fixture("tests/fixtures/clone_aerodrome_pool.hex"),
    );
    // Stand in for the pool's implementation with the packed example, which is small.
    put(POOL_IMPL, fixture("examples/Packed.hex"));
    put(
        COMET_PROXY,
        fixture("tests/fixtures/proxy_eip1967_comet.hex"),
    );
    put(ROUTER, fixture("tests/fixtures/uniswap_v2_router.hex"));
    put(SLOW, fixture("tests/fixtures/needs_long_budget.hex"));
    put(DELEGATED, format!("ef0100{}", &POOL_CLONE[2..]));
    c.storage.insert(
        (USDC_PROXY.into(), OPENZEPPELIN_SLOT.into()),
        word(USDC_IMPL),
    );
    c.storage
        .insert((COMET_PROXY.into(), EIP1967_SLOT.into()), word(POOL_IMPL));
    c.serve()
}

fn laymark(rpc: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(BIN);
    if let Some(url) = rpc {
        cmd.args(["--rpc", url]);
    }
    cmd.args(args)
        .env("LAYMARK_ALLOW_PRIVATE_RPC", "1")
        .output()
        .unwrap()
}

fn stdout_json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn usdc_proxy_says_so_and_follows_to_the_implementation() {
    let url = chain();
    // Before: an empty answer with exit 0 and no message. Now the stdout is still a valid empty
    // array, and stderr says where the code is.
    let out = laymark(Some(&url), &[USDC_PROXY]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out), json!([]));
    let err = stderr(&out);
    assert!(
        err.contains("looks like an OpenZeppelin (pre-EIP-1967) proxy")
            && err.contains(&format!("implementation {USDC_IMPL}"))
            && err.contains("--follow-proxy"),
        "{err}"
    );
    // --follow-proxy analyses the implementation instead, with a step budget so the run is
    // repeatable.
    let args = [USDC_PROXY, "--follow-proxy", "--steps", "3000000"];
    let followed = laymark(Some(&url), &args);
    assert_eq!(followed.status.code(), Some(0), "{}", stderr(&followed));
    let vars = stdout_json(&followed);
    assert!(vars.as_array().unwrap().len() > 10, "{vars}");
    assert!(stderr(&followed).contains(&format!("to its implementation {USDC_IMPL}")));
    assert_eq!(
        followed.stdout,
        laymark(Some(&url), &args).stdout,
        "byte-stable"
    );
}

#[test]
fn eip1167_clone_is_parsed_and_followed() {
    let url = chain();
    let out = laymark(Some(&url), &[POOL_CLONE]);
    assert_eq!(stdout_json(&out), json!([]));
    let err = stderr(&out);
    assert!(
        err.contains("looks like an EIP-1167 minimal proxy")
            && err.contains(&format!("implementation {POOL_IMPL}")),
        "{err}"
    );
    // Following reads the implementation's code: here the packed example.
    let followed = laymark(Some(&url), &["--table", POOL_CLONE, "--follow-proxy"]);
    let want = fixture("examples/Packed.table");
    assert_eq!(
        String::from_utf8_lossy(&followed.stdout).trim(),
        want.trim()
    );
}

#[test]
fn eip1967_proxy_reads_its_slot() {
    let url = chain();
    let out = laymark(Some(&url), &[COMET_PROXY]);
    let err = stderr(&out);
    assert!(
        err.contains("looks like an EIP-1967 proxy")
            && err.contains(&format!("implementation {POOL_IMPL}")),
        "{err}"
    );
}

#[test]
fn a_code_only_proxy_names_where_the_implementation_is() {
    // No chain to read: a clone still gives its implementation, a slot proxy names the slot.
    let clone = fixture("tests/fixtures/clone_aerodrome_pool.hex");
    let err = stderr(&laymark(None, &[&clone]));
    assert!(
        err.contains(&format!("implementation {POOL_IMPL}"))
            && err.contains("analyse that contract's code"),
        "{err}"
    );
    let usdc = fixture("tests/fixtures/proxy_usdc.hex");
    let err = stderr(&laymark(None, &[&usdc]));
    assert!(
        err.contains("storage slot 0x7050…f8c3") && err.contains("--rpc"),
        "{err}"
    );
}

#[test]
fn contract_without_storage_says_so_and_stdout_stays_json() {
    let url = chain();
    // The Uniswap V2 router keeps no storage variables (its factory and WETH are immutable).
    let out = laymark(Some(&url), &[ROUTER, "--steps", "500000000"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out), json!([]));
    let err = stderr(&out);
    assert!(err.contains("no storage variables found"), "{err}");
    assert!(!err.contains("proxy"), "{err}");
    assert!(!err.contains("hit its"), "{err}");
}

#[test]
fn empty_code_is_an_error() {
    let url = chain();
    for args in [vec!["0x"], vec![""]] {
        let out = laymark(None, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains("empty code"), "{}", stderr(&out));
        assert!(out.stdout.is_empty());
    }
    // A wallet under --rpc has no code either.
    let out = laymark(Some(&url), &[WALLET]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("no code at") && stderr(&out).contains("wallet"),
        "{}",
        stderr(&out)
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn eip7702_wallet_names_its_delegate() {
    let url = chain();
    let out = laymark(Some(&url), &[DELEGATED]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains("EIP-7702") && err.contains(POOL_CLONE),
        "{err}"
    );
    // Following it analyses the delegate, which is itself a clone: two hops to the example.
    let out = laymark(Some(&url), &[DELEGATED, "--follow-proxy", "--table"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        fixture("examples/Packed.table").trim()
    );
    assert!(
        stderr(&out).matches("followed").count() == 2,
        "{}",
        stderr(&out)
    );
}

#[test]
fn follow_proxy_needs_rpc_and_a_clear_block() {
    let out = laymark(None, &["--follow-proxy", "0x00"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("needs --rpc"), "{}", stderr(&out));
    let url = chain();
    let out = laymark(Some(&url), &["--block", "banana", USDC_PROXY]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("--block") && stderr(&out).contains("banana"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn truncated_run_is_visible() {
    let url = chain();
    // The router needs far more than 2,000 steps.
    let out = laymark(Some(&url), &[ROUTER, "--steps", "2000"]);
    assert_eq!(out.status.code(), Some(0));
    let err = stderr(&out);
    assert!(
        err.contains("its 2000-step budget") && err.contains("--steps"),
        "{err}"
    );
    // A wall-clock budget names its own flag.
    let out = laymark(Some(&url), &[ROUTER, "--budget-ms", "1"]);
    let err = stderr(&out);
    assert!(
        err.contains("its 1 ms budget") && err.contains("--budget-ms"),
        "{err}"
    );
    // --steps and --budget-ms are one choice.
    let out = laymark(None, &["--steps", "5", "--budget-ms", "5", "0x00"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn an_empty_result_from_a_cut_short_run_is_not_called_empty() {
    // USDC's implementation has storage; with 1,000 steps laymark finds none of it, and must
    // not say the contract has no storage.
    let path = format!(
        "{}/tests/fixtures/usdc_implementation.hex",
        env!("CARGO_MANIFEST_DIR")
    );
    let out = laymark(None, &[&format!("@{path}"), "--steps", "1000"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out), json!([]));
    let err = stderr(&out);
    assert!(!err.contains("no storage variables found"), "{err}");
    assert!(err.contains("its 1000-step budget"), "{err}");
    // The same in --serve: truncated, and no note that says the contract is empty.
    let code = fixture("tests/fixtures/usdc_implementation.hex");
    let lines = serve(&["--steps", "1000"], &format!("{code}\n"));
    assert_eq!(lines[0]["truncated"], true, "{}", lines[0]);
    assert_eq!(lines[0]["variables"], json!([]), "{}", lines[0]);
    assert!(lines[0].get("note").is_none(), "{}", lines[0]);
}

#[test]
fn table_shortens_long_slots_only_in_the_table() {
    let hex = format!(
        "@{}/tests/fixtures/namespaced.hex",
        env!("CARGO_MANIFEST_DIR")
    );
    let table = String::from_utf8(laymark(None, &["--table", &hex]).stdout).unwrap();
    assert!(
        table.contains("0x183a…b500") && table.contains("0x183a…b501"),
        "{table}"
    );
    assert!(!table.contains("183a6125c3"), "{table}");
    let json = String::from_utf8(laymark(None, &[&hex]).stdout).unwrap();
    assert!(
        json.contains("0x183a6125c38840424c4a85fa12bab2ab606c4b6d0e7cc73c0c06ba5300eab500"),
        "{json}"
    );
}

fn serve(args: &[&str], input: &str) -> Vec<Value> {
    let mut child = Command::new(BIN)
        .arg("--serve")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_string();
    // Write from another thread: the replies can outgrow the pipe while the input is still going.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn serve_keeps_one_output_line_per_input_line() {
    let packed = fixture("examples/Packed.hex");
    let router = fixture("tests/fixtures/uniswap_v2_router.hex");
    let clone = fixture("tests/fixtures/clone_aerodrome_pool.hex");
    let huge = "00".repeat(laymark::MAX_CODE_LEN + 1);
    let too_long = "0".repeat(laymark::MAX_LINE + 10);
    let input = [
        packed.as_str(), // 0: a layout
        "",              // 1: blank
        "   ",           // 2: spaces
        "zz",            // 3: not hex
        "0x",            // 4: empty code
        clone.as_str(),  // 5: a proxy
        &huge,           // 6: too big
        &too_long,       // 7: a line over the limit
        "ef0100",        // 8: a 7702 prefix with no address, not a delegation
        router.as_str(), // 9: cut short by the step budget
        packed.as_str(), // 10: the same layout again
    ]
    .join("\n")
        + "\n";
    let replies = serve(&["--steps", "2000"], &input);
    assert_eq!(replies.len(), 11, "{replies:?}");
    let is_err = |i: usize| replies[i].get("error").is_some();
    assert!(!is_err(0) && !replies[0]["variables"].as_array().unwrap().is_empty());
    for i in [1, 2] {
        assert!(
            replies[i]["error"].as_str().unwrap().contains("blank"),
            "{}",
            replies[i]
        );
    }
    assert!(replies[3]["error"].as_str().unwrap().contains("not hex"));
    assert!(replies[4]["error"].as_str().unwrap().contains("empty code"));
    assert_eq!(replies[5]["variables"], json!([]));
    assert!(
        replies[5]["note"].as_str().unwrap().contains("EIP-1167"),
        "{}",
        replies[5]
    );
    assert!(
        replies[6]["error"].as_str().unwrap().contains("more than"),
        "{}",
        replies[6]
    );
    assert!(
        replies[7]["error"]
            .as_str()
            .unwrap()
            .contains("longer than"),
        "{}",
        replies[7]
    );
    assert!(is_err(8));
    assert_eq!(replies[9]["truncated"], true);
    // Same input line, same step budget: the same answer, whatever came before.
    assert_eq!(replies[0], replies[10]);
}

#[test]
fn serve_reports_truncation_and_stays_stable_across_processes() {
    let router = fixture("tests/fixtures/uniswap_v2_router.hex");
    let a = serve(&["--steps", "20000"], &format!("{router}\n"));
    let b = serve(&["--steps", "20000"], &format!("{router}\n"));
    assert_eq!(a[0]["truncated"], true);
    assert_eq!(a, b);
}

fn mcp(requests: &[Value], allow_private: bool) -> Vec<Value> {
    let mut cmd = Command::new(BIN);
    cmd.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped());
    if allow_private {
        cmd.env("LAYMARK_ALLOW_PRIVATE_RPC", "1");
    } else {
        cmd.env_remove("LAYMARK_ALLOW_PRIVATE_RPC");
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn tool(id: u32, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

fn text_of(reply: &Value) -> String {
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn mcp_result_carries_the_note_truncation_and_the_same_text() {
    let url = chain();
    let usdc_proxy = fixture("tests/fixtures/proxy_usdc.hex");
    let router = fixture("tests/fixtures/uniswap_v2_router.hex");
    let replies = mcp(
        &[
            tool(1, "storage_layout", json!({"bytecode": usdc_proxy})),
            tool(
                2,
                "storage_layout_at",
                json!({"rpc_url": url, "address": USDC_PROXY}),
            ),
            tool(
                3,
                "storage_layout_at",
                json!({"rpc_url": url, "address": POOL_CLONE, "follow_proxy": true}),
            ),
            tool(
                4,
                "storage_layout",
                json!({"bytecode": router, "budget_ms": 1}),
            ),
            tool(5, "storage_layout", json!({"bytecode": "00"})),
        ],
        true,
    );
    // A proxy: an empty list, a note naming the implementation, and the same note in the text.
    let r = &replies[1]["result"];
    assert_eq!(r["isError"], false);
    assert_eq!(r["structuredContent"]["variables"], json!([]));
    let note = r["structuredContent"]["note"].as_str().unwrap();
    assert!(
        note.contains("looks like an OpenZeppelin (pre-EIP-1967) proxy")
            && note.contains(USDC_IMPL)
            && note.contains("follow_proxy: true"),
        "{note}"
    );
    let text: Value = serde_json::from_str(&text_of(&replies[1])).unwrap();
    assert_eq!(text, r["structuredContent"]);
    assert!(text_of(&replies[1]).contains(note));
    // From bytecode alone the note says which tool can read the slot.
    let note = replies[0]["result"]["structuredContent"]["note"]
        .as_str()
        .unwrap();
    assert!(
        note.contains("storage slot 0x7050…f8c3") && note.contains("storage_layout_at"),
        "{note}"
    );
    // Following reads the implementation: the packed example's layout.
    let r = &replies[2]["result"]["structuredContent"];
    assert_eq!(r["variables"].as_array().unwrap().len(), 6, "{r}");
    assert!(
        r["note"]
            .as_str()
            .unwrap()
            .contains("followed an EIP-1167 minimal proxy"),
        "{r}"
    );
    // A budget that ran out is a flag, and said in the note and the text.
    let r = &replies[3]["result"];
    assert_eq!(r["structuredContent"]["truncated"], true);
    assert!(
        r["structuredContent"]["note"]
            .as_str()
            .unwrap()
            .contains("budget_ms")
    );
    assert!(text_of(&replies[3]).contains("\"truncated\":true"));
    // Code with no storage says so.
    let r = &replies[4]["result"]["structuredContent"];
    assert_eq!(r["truncated"], false);
    assert!(
        r["note"]
            .as_str()
            .unwrap()
            .contains("no storage variables found"),
        "{r}"
    );
}

#[test]
fn mcp_errors_name_the_bad_argument() {
    let url = chain();
    let replies = mcp(
        &[
            tool(
                1,
                "storage_layout_at",
                json!({"rpc_url": url, "address": USDC_PROXY, "block": "banana"}),
            ),
            tool(
                2,
                "storage_layout_at",
                json!({"rpc_url": url, "address": "0x1234"}),
            ),
            tool(
                3,
                "storage_layout_at",
                json!({"rpc_url": "ftp://x", "address": USDC_PROXY}),
            ),
            tool(4, "storage_layout_at", json!({"address": USDC_PROXY})),
            tool(5, "storage_layout", json!({"bytecode": "0xzz"})),
            tool(
                6,
                "storage_layout",
                json!({"bytecode": "00", "budget_ms": "fast"}),
            ),
            tool(
                7,
                "storage_layout",
                json!({"bytecode": "00", "budget_ms": 0}),
            ),
            tool(
                8,
                "storage_layout_at",
                json!({"rpc_url": url, "address": USDC_PROXY, "follow_proxy": "yes"}),
            ),
            tool(9, "storage_layout", json!({"bytecode": "0x"})),
            tool(
                10,
                "storage_layout_at",
                json!({"rpc_url": url, "address": WALLET}),
            ),
        ],
        true,
    );
    let want = [
        (r#""block""#, "banana"),
        (r#""address""#, "0x1234"),
        (r#""rpc_url""#, "http"),
        (r#""rpc_url""#, "missing"),
        (r#""bytecode""#, "not hex"),
        (r#""budget_ms""#, "fast"),
        (r#""budget_ms""#, "1 to 10000"),
        (r#""follow_proxy""#, "yes"),
        ("empty code", "no bytes"),
        ("no code at", "wallet"),
    ];
    for (i, (arg, detail)) in want.iter().enumerate() {
        let r = &replies[i]["result"];
        assert_eq!(r["isError"], true, "{i}: {r}");
        let t = text_of(&replies[i]);
        assert!(t.contains(arg) && t.contains(detail), "{i}: {t}");
    }
}

#[test]
fn mcp_names_an_unknown_tool_before_it_checks_the_arguments() {
    let replies = mcp(&[tool(1, "nope", json!({"budget_ms": "x"}))], false);
    let message = replies[0]["error"]["message"].as_str().unwrap();
    assert!(message.contains("unknown tool: nope"), "{message}");
}

#[test]
fn mcp_private_rpc_refusal_says_it_is_a_server_setting() {
    let replies = mcp(
        &[tool(
            1,
            "storage_layout_at",
            json!({"rpc_url": "http://127.0.0.1:1", "address": USDC_PROXY}),
        )],
        false,
    );
    let t = text_of(&replies[0]);
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(
        t.contains("LAYMARK_ALLOW_PRIVATE_RPC")
            && t.contains("server-side")
            && t.contains("a tool call cannot change it"),
        "{t}"
    );
}

#[test]
fn mcp_descriptions_cover_budget_selectors_and_the_server_side_setting() {
    let replies = mcp(
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})],
        false,
    );
    let tools = replies[0]["result"]["tools"].as_array().unwrap();
    for t in tools {
        let d = t["description"].as_str().unwrap();
        assert!(
            d.contains("4-byte function selectors") && d.contains("without names"),
            "{d}"
        );
        assert!(d.contains("truncated") && d.contains("note"), "{d}");
    }
    let at = tools
        .iter()
        .find(|t| t["name"] == "storage_layout_at")
        .unwrap();
    let props = &at["inputSchema"]["properties"];
    assert!(
        props["budget_ms"]["description"]
            .as_str()
            .unwrap()
            .contains("milliseconds")
    );
    assert!(
        props["follow_proxy"]["description"]
            .as_str()
            .unwrap()
            .contains("implementation")
    );
    assert!(
        props["rpc_url"]["description"]
            .as_str()
            .unwrap()
            .contains("server-side")
    );
}

const BEACON_SLOT: &str = "0xa3f0ad74e5423aebfd80d3ef4346578335a9a72aeaee59ff6cb3582b35133d50";
const IMPLEMENTATION_CALL: &str = "0x5c60da1b";

/// An EIP-1167 clone of `target`.
fn clone_of(target: &str) -> String {
    format!(
        "0x363d3d373d3d3d363d73{}5af43d82803e903d91602b57fd5bf3",
        target.trim_start_matches("0x")
    )
}

/// A proxy that asks the beacon `push_beacon` leaves on the stack for `implementation()` and
/// delegates there.
fn beacon_proxy(push_beacon: &str) -> String {
    format!(
        "0x635c60da1b60e01b6080526020608060046080{push_beacon}5afa50365f5f375f5f365f6080515af400"
    )
}

#[test]
fn a_small_upgradeable_implementation_is_not_called_a_proxy() {
    // It names the EIP-1967 slot and DELEGATECALLs, but only in upgradeToAndCall.
    let uups = fixture("tests/fixtures/uups_small.hex");
    let out = laymark(None, &[&uups]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!stdout_json(&out).as_array().unwrap().is_empty());
    assert_eq!(stderr(&out), "");
    let lines = serve(&[], &format!("{uups}\n"));
    assert!(lines[0].get("note").is_none(), "{}", lines[0]);

    const IMPL: &str = "0x5555555555555555555555555555555555555555";
    let mut c = Chain::default();
    c.code.insert(IMPL.into(), format!("0x{uups}"));
    let url = c.serve();
    for args in [&[IMPL][..], &["--follow-proxy", IMPL][..]] {
        let out = laymark(Some(&url), args);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(stderr(&out), "", "{args:?}");
    }
}

#[test]
fn beacon_proxies_resolve_through_their_beacon() {
    const KEPT_IN_SLOT: &str = "0x1000000000000000000000000000000000000001";
    const KEPT_IN_CODE: &str = "0x1000000000000000000000000000000000000002";
    const NAMES_NOTHING: &str = "0x1000000000000000000000000000000000000003";
    const SLOT_EMPTY: &str = "0x1000000000000000000000000000000000000004";
    const BEACON: &str = "0x2000000000000000000000000000000000000001";
    const SILENT_BEACON: &str = "0x2000000000000000000000000000000000000002";
    let mut c = Chain::default();
    // OpenZeppelin 4 keeps the beacon in a storage slot, OpenZeppelin 5 in the code.
    let in_slot = beacon_proxy(&format!("7f{}54", &BEACON_SLOT[2..]));
    c.code.insert(KEPT_IN_SLOT.into(), in_slot.clone());
    c.code.insert(SLOT_EMPTY.into(), in_slot);
    c.code.insert(
        KEPT_IN_CODE.into(),
        beacon_proxy(&format!("73{}", &BEACON[2..])),
    );
    c.code.insert(
        NAMES_NOTHING.into(),
        beacon_proxy(&format!("73{}", &SILENT_BEACON[2..])),
    );
    c.storage
        .insert((KEPT_IN_SLOT.into(), BEACON_SLOT.into()), word(BEACON));
    c.calls
        .insert((BEACON.into(), IMPLEMENTATION_CALL.into()), word(POOL_IMPL));
    c.code.insert(
        POOL_IMPL.into(),
        format!("0x{}", fixture("examples/Packed.hex")),
    );
    let url = c.serve();

    for proxy in [KEPT_IN_SLOT, KEPT_IN_CODE] {
        let out = laymark(Some(&url), &[proxy]);
        assert_eq!(out.status.code(), Some(0));
        let err = stderr(&out);
        assert!(
            err.contains(&format!("implementation {POOL_IMPL}")) && err.contains("--follow-proxy"),
            "{proxy}: {err}"
        );
        let out = laymark(Some(&url), &["--follow-proxy", proxy]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert!(!stdout_json(&out).as_array().unwrap().is_empty());
        assert!(stderr(&out).contains("followed"), "{}", stderr(&out));
    }
    let err = stderr(&laymark(Some(&url), &[NAMES_NOTHING]));
    assert!(err.contains("names no implementation"), "{err}");
    let err = stderr(&laymark(Some(&url), &[SLOT_EMPTY]));
    assert!(
        err.contains("beacon (slot 0xa3f0…3d50) is empty or names no implementation"),
        "{err}"
    );
}

#[test]
fn a_target_packed_beside_other_data_is_read_from_its_offset() {
    const PACKED_FORWARDER: &str = "0x3000000000000000000000000000000000000001";
    // delegatecall(gas, (sload(0) >> 8) & 0xff..ff, ...): the address sits one byte up the word.
    let code = format!("0x365f5f375f5f365f5f5460081c73{}165af400", "ff".repeat(20));
    let mut c = Chain::default();
    c.code.insert(PACKED_FORWARDER.into(), code);
    c.storage.insert(
        (PACKED_FORWARDER.into(), format!("0x{}", "00".repeat(32))),
        format!("0x{}{}00", "00".repeat(11), &POOL_IMPL[2..]),
    );
    let url = c.serve();
    let err = stderr(&laymark(Some(&url), &[PACKED_FORWARDER]));
    assert!(
        err.contains(&format!("implementation {POOL_IMPL}")),
        "{err}"
    );
}

#[test]
fn following_stops_after_three_proxies_in_a_row() {
    const A: &str = "0x4000000000000000000000000000000000000001";
    const B: &str = "0x4000000000000000000000000000000000000002";
    let mut c = Chain::default();
    // Two clones that point at each other never reach an implementation.
    c.code.insert(A.into(), clone_of(B));
    c.code.insert(B.into(), clone_of(A));
    let url = c.serve();
    let out = laymark(Some(&url), &["--follow-proxy", A]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("stopped after following 3 proxies in a row"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_slot_proxy_in_serve_does_not_point_at_rpc_flags() {
    let usdc = fixture("tests/fixtures/proxy_usdc.hex");
    let lines = serve(&[], &format!("{usdc}\n"));
    let note = lines[0]["note"].as_str().unwrap();
    assert!(note.contains("storage slot 0x7050…f8c3"), "{note}");
    assert!(!note.contains("pass --rpc"), "{note}");
    assert!(note.contains("laymark --rpc"), "{note}");
}

#[test]
fn block_without_rpc_is_an_error_and_long_arguments_are_cut_short_in_errors() {
    let out = laymark(None, &["--block", "5", "0x00"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("needs --rpc"), "{}", stderr(&out));
    // Bytecode passed where an address belongs is not echoed back in full.
    let url = chain();
    let long = "60".repeat(10_000);
    let out = laymark(Some(&url), &[&long]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.len() < 400 && err.contains("..."),
        "{} bytes: {err}",
        err.len()
    );
}

// The default budget. `needs_long_budget.hex` is cut short at 2000 ms in a release build and in a
// debug build alike, and the note the command line and the MCP server print names the budget they
// used, so those tests read the default from that note instead of racing the clock. `--serve` and
// the library print no note: their 40 ms default is pinned by the unit tests in `src/main.rs` and
// by `Options::new()` below, and the tests here show that a flag overrides it.

fn slow_hex() -> String {
    fixture("tests/fixtures/needs_long_budget.hex")
}

fn variables_len(v: &Value) -> usize {
    v["variables"].as_array().unwrap().len()
}

#[test]
fn the_command_line_gives_one_contract_two_seconds() {
    let hex = slow_hex();
    // Code on the command line.
    let out = laymark(None, &[&hex]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stderr(&out).contains("hit its 2000 ms budget"),
        "{}",
        stderr(&out)
    );
    // An address read through --rpc.
    let url = chain();
    let out = laymark(Some(&url), &[SLOW]);
    assert!(
        stderr(&out).contains("hit its 2000 ms budget"),
        "{}",
        stderr(&out)
    );
    // --budget-ms overrides it, and the note names the budget that was used.
    let out = laymark(None, &["--budget-ms", "40", &hex]);
    assert!(
        stderr(&out).contains("hit its 40 ms budget"),
        "{}",
        stderr(&out)
    );
    let out = laymark(None, &["--budget-ms", "2500", &hex]);
    assert!(
        stderr(&out).contains("hit its 2500 ms budget"),
        "{}",
        stderr(&out)
    );
    // --steps replaces it.
    let out = laymark(None, &["--steps", "1000", &hex]);
    assert!(
        stderr(&out).contains("its 1000-step budget"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn serve_is_cut_short_by_default_and_a_flag_overrides_it() {
    let input = format!("{}\n", slow_hex());
    let lines = serve(&[], &input);
    assert_eq!(lines[0]["truncated"], true, "{}", lines[0]);
    // A budget far above what the work needs finishes it, so the default is a budget and not a
    // limit on the work.
    let lines = serve(&["--budget-ms", "1000000"], &input);
    assert_eq!(lines[0]["truncated"], false, "{}", lines[0]);
    assert_eq!(variables_len(&lines[0]), 10, "{}", lines[0]);
    let lines = serve(&["--steps", "1000"], &input);
    assert_eq!(lines[0]["truncated"], true, "{}", lines[0]);
}

#[test]
fn mcp_gives_one_contract_two_seconds_and_budget_ms_overrides_it() {
    let url = chain();
    let hex = slow_hex();
    let replies = mcp(
        &[
            tool(1, "storage_layout", json!({"bytecode": hex})),
            tool(
                2,
                "storage_layout",
                json!({"bytecode": hex, "budget_ms": 40}),
            ),
            tool(
                3,
                "storage_layout_at",
                json!({"rpc_url": url, "address": SLOW}),
            ),
            tool(
                4,
                "storage_layout_at",
                json!({"rpc_url": url, "address": SLOW, "budget_ms": 40}),
            ),
        ],
        true,
    );
    for (i, ms) in [(0, 2000), (1, 40), (2, 2000), (3, 40)] {
        let r = &replies[i]["result"]["structuredContent"];
        assert_eq!(r["truncated"], true, "{i}: {r}");
        let note = r["note"].as_str().unwrap();
        assert!(note.contains(&format!("its {ms} ms budget")), "{i}: {r}");
    }
}

#[test]
fn the_library_keeps_forty_milliseconds_and_with_budget_ms_overrides_it() {
    let code = laymark::hex_decode(&slow_hex()).unwrap();
    assert_eq!(laymark::Options::new().budget_ms, 40);
    assert_eq!(laymark::Options::default(), laymark::Options::new());
    assert!(laymark::recover(&code).unwrap().truncated);
    let longer = laymark::Options::new().with_budget_ms(1_000_000);
    let layout = laymark::recover_with(&code, &longer).unwrap();
    assert!(!layout.truncated);
    assert_eq!(layout.variables.len(), 10);
}
