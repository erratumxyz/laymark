//! Line server around smlxl/storage-layout-extractor: one hex runtime code per line in,
//! one JSON array of {slot, offset, width, kind} per line out (offsets and widths in bytes).
//! A per-contract wall-clock ceiling (SLE_TIMEOUT_S, default 60) stops the analysis through
//! the library's FlagWatchdog. SLE_CONFLICTS=drop leaves out conflicted/unknown types.
use std::io::{BufRead, Write};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use storage_layout_extractor as sle;
use sle::extractor::{chain::{version::{ChainVersion, EthereumVersion}, Chain}, contract::Contract};
use sle::tc::abi::AbiType;
use sle::watchdog::FlagWatchdog;

fn width_kind(t: &AbiType) -> Option<(usize, &'static str)> {
    Some(match t {
        AbiType::Mapping { .. } => (32, "map"),
        AbiType::DynArray { .. } => (32, "dyn_array"),
        AbiType::DynBytes => (32, "bytes"),
        AbiType::Address => (20, "scalar"),
        AbiType::Bool => (1, "scalar"),
        AbiType::Selector => (4, "scalar"),
        AbiType::Function => (24, "scalar"),
        AbiType::UInt { size } | AbiType::Int { size } | AbiType::Number { size } => (size.unwrap_or(256) / 8, "scalar"),
        AbiType::Bytes { length } => (length.unwrap_or(32), "scalar"),
        AbiType::Bits { length } => (length.map(|l| (l + 7) / 8).unwrap_or(32), "scalar"),
        AbiType::Array { .. } | AbiType::Struct { .. } => return None,
        AbiType::Any | AbiType::InfiniteType | AbiType::ConflictedType { .. } => (0, "unknown"),
    })
}

fn emit(out: &mut Vec<serde_json::Value>, slot: &str, off_bits: usize, t: &AbiType, drop_unknown: bool) {
    if let AbiType::Struct { elements } = t {
        for e in elements {
            emit(out, slot, off_bits + e.offset, &e.typ, drop_unknown);
        }
        return;
    }
    let off = off_bits / 8;
    if off > 31 { return; }
    let (mut w, kind) = match width_kind(t) {
        Some(x) => x,
        None => (32, "scalar"),
    };
    let kind = if kind == "unknown" {
        if drop_unknown { return; }
        w = 32 - off;
        "scalar"
    } else { kind };
    let (off, w) = if kind == "scalar" { (off, w.clamp(1, 32 - off)) } else { (0, 32) };
    out.push(serde_json::json!({"slot": slot, "offset": off, "width": w, "kind": kind}));
}

fn analyse(code: &str, timeout_s: f64, drop_unknown: bool) -> Vec<serde_json::Value> {
    let hexs = code.trim().trim_start_matches("0x");
    let Ok(bytes) = hex::decode(hexs) else { return vec![] };
    let contract = Contract::new(bytes, Chain::Ethereum { version: EthereumVersion::latest() });
    let flag = Arc::new(AtomicBool::new(false));
    let f2 = flag.clone();
    let done = Arc::new(AtomicBool::new(false));
    let d2 = done.clone();
    let t = std::thread::spawn(move || {
        let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(timeout_s);
        while std::time::Instant::now() < end {
            if d2.load(Ordering::Relaxed) { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        f2.store(true, Ordering::Relaxed);
    });
    let wd = FlagWatchdog::new(flag).polling_every(100).in_rc();
    let ex = sle::new(contract, sle::vm::Config::default(), sle::tc::Config::default(), wd);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ex.analyze()));
    done.store(true, Ordering::Relaxed);
    let _ = t.join();
    let mut out = vec![];
    if let Ok(Ok(layout)) = res {
        for s in layout.slots() {
            let slot = format!("0x{:064x}", s.index.0);
            emit(&mut out, &slot, s.offset, &s.typ, drop_unknown);
        }
    }
    out
}

fn main() {
    let timeout: f64 = std::env::var("SLE_TIMEOUT_S").ok().and_then(|v| v.parse().ok()).unwrap_or(60.0);
    let drop_unknown = std::env::var("SLE_CONFLICTS").map(|v| v == "drop").unwrap_or(false);
    std::panic::set_hook(Box::new(|_| {}));
    let stdin = std::io::stdin();
    let mut so = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let v = analyse(&line, timeout, drop_unknown);
        let _ = writeln!(so, "{}", serde_json::Value::Array(v));
        let _ = so.flush();
    }
}
