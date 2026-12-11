//! Time evmole's storage pass in process, through its Rust crate, one contract at a time.
//!
//! usage: evmole-time data.jsonl out.jsonl [--timeout SECS]
//!
//! Reads rows with "id" and "code", calls `contract_info` with storage on (the same call the Python
//! adapter makes) after one warm-up, and writes {"id", "wall_ms", "error"} per row. A call that is
//! still running at the timeout is recorded as a timeout and the run moves on; the stuck thread
//! keeps running until the process exits.
use std::io::{BufRead, BufWriter, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use evmole::{contract_info, ContractInfoArgs};

fn storage_pass(code: Vec<u8>) -> usize {
    let info = contract_info(ContractInfoArgs::new(&code).with_storage());
    info.storage.map_or(0, |s| s.len())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (input, output) = (&args[1], &args[2]);
    let timeout = args
        .iter()
        .position(|a| a == "--timeout")
        .map_or(60, |i| args[i + 1].parse().expect("timeout in seconds"));
    let rows: Vec<serde_json::Value> =
        std::io::BufReader::new(std::fs::File::open(input).expect("open input"))
            .lines()
            .map(|l| serde_json::from_str(&l.expect("read line")).expect("json row"))
            .collect();
    let mut out = BufWriter::new(std::fs::File::create(output).expect("create output"));
    // One warm-up call on the first contract, as the other adapters do.
    if let Some(first) = rows.first() {
        let code = hex::decode(first["code"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        storage_pass(code);
    }
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let code =
            hex::decode(row["code"].as_str().unwrap().trim_start_matches("0x")).expect("hex code");
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();
        std::thread::spawn(move || {
            let n = storage_pass(code);
            let _ = tx.send((n, started.elapsed()));
        });
        let record = match rx.recv_timeout(Duration::from_secs(timeout)) {
            Ok((n, took)) => {
                serde_json::json!({"id": id, "wall_ms": took.as_secs_f64() * 1000.0, "records": n, "error": null})
            }
            Err(_) => {
                serde_json::json!({"id": id, "wall_ms": timeout as f64 * 1000.0, "records": null, "error": "timeout"})
            }
        };
        writeln!(out, "{record}").unwrap();
    }
    out.flush().unwrap();
}
