//! Library checks on compiled contracts and on crafted input.

use laymark::{Kind, Variable, hex_decode, recover};
use std::time::{Duration, Instant};

fn code(path: &str) -> Vec<u8> {
    let text = std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    hex_decode(text.trim()).unwrap()
}

fn slot(n: u64) -> String {
    format!("0x{n:064x}")
}

fn keys(vars: &[Variable]) -> Vec<(String, u8, u8, Kind)> {
    vars.iter()
        .map(|v| (v.slot.clone(), v.offset, v.width, v.kind))
        .collect()
}

#[test]
fn packed_slots_mapping_and_array() {
    let vars = recover(&code("examples/Packed.hex"));
    assert_eq!(
        keys(&vars),
        vec![
            (slot(0), 0, 20, Kind::Scalar),   // owner
            (slot(0), 20, 1, Kind::Scalar),   // paused
            (slot(0), 21, 8, Kind::Scalar),   // stamp
            (slot(1), 0, 32, Kind::Scalar),   // total
            (slot(2), 0, 32, Kind::Map),      // balanceOf
            (slot(3), 0, 32, Kind::DynArray), // list
        ]
    );
    // set(address,uint256) = 0x3825d828 writes total; total() = 0x2ddbd13a reads it.
    assert!(vars[3].writers.contains(&"0x3825d828".to_string()));
    assert!(vars[3].readers.contains(&"0x2ddbd13a".to_string()));
}

#[test]
fn erc7201_namespace() {
    let root = "0x183a6125c38840424c4a85fa12bab2ab606c4b6d0e7cc73c0c06ba5300eab500";
    let next = "0x183a6125c38840424c4a85fa12bab2ab606c4b6d0e7cc73c0c06ba5300eab501";
    assert_eq!(
        keys(&recover(&code("tests/fixtures/namespaced.hex"))),
        vec![
            (root.to_string(), 0, 32, Kind::Scalar),
            (next.to_string(), 0, 20, Kind::Scalar)
        ]
    );
}

#[test]
fn vyper_layout() {
    let got = keys(&recover(&code("tests/fixtures/vyper_t.hex")));
    for want in [
        (slot(0), 0, 20, Kind::Scalar),   // owner: address
        (slot(1), 0, 1, Kind::Scalar),    // paused: bool
        (slot(3), 0, 32, Kind::Scalar),   // total: uint256
        (slot(4), 0, 32, Kind::Map),      // bal
        (slot(5), 0, 32, Kind::Map),      // allow (nested)
        (slot(6), 0, 32, Kind::DynArray), // arr
    ] {
        assert!(got.contains(&want), "missing {want:?} in {got:?}");
    }
}

#[test]
fn empty_and_junk_input() {
    assert!(recover(&[]).is_empty());
    assert!(recover(&[0xfe]).is_empty());
    let _ = recover(&[0x7f, 0x01, 0x02]); // a PUSH32 cut short
    assert!(hex_decode("0xzz").is_none());
}

/// Deterministic pseudo-random bytecode stays inside the time budget.
#[test]
fn random_bytecode_is_bounded() {
    let mut x: u64 = 0x9e3779b97f4a7c15;
    for _ in 0..20 {
        let code: Vec<u8> = (0..24_576)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 24) as u8
            })
            .collect();
        let t = Instant::now();
        let _ = recover(&code);
        assert!(
            t.elapsed() < Duration::from_secs(2),
            "took {:?}",
            t.elapsed()
        );
    }
}

/// A function body that hashes a 4 GiB memory range is rejected rather than allocated.
#[test]
fn huge_keccak_preimage_is_rejected() {
    let mut code = vec![
        0x60, 0x00, 0x35, 0x60, 0xe0, 0x1c, // calldataload(0) >> 224
        0x63, 0x00, 0x00, 0x00, 0x01, 0x14, 0x60, 0x10, 0x57, 0x00, // eq 1 -> jump 0x10
        0x5b, // 0x10: jumpdest
    ];
    // PUSH4 0xffffffff PUSH0 KECCAK256 PUSH0 SSTORE STOP
    code.extend_from_slice(&[0x63, 0xff, 0xff, 0xff, 0xff, 0x5f, 0x20, 0x5f, 0x55, 0x00]);
    let t = Instant::now();
    let _ = recover(&code);
    assert!(t.elapsed() < Duration::from_secs(2));
}
