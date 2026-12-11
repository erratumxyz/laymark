//! Library checks on compiled contracts and on crafted input.

use laymark::{Error, Kind, Options, Variable, hex_decode, recover, recover_with};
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
    let vars = recover(&code("examples/Packed.hex")).unwrap().variables;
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
        keys(
            &recover(&code("tests/fixtures/namespaced.hex"))
                .unwrap()
                .variables
        ),
        vec![
            (root.to_string(), 0, 32, Kind::Scalar),
            (next.to_string(), 0, 20, Kind::Scalar)
        ]
    );
}

#[test]
fn vyper_layout() {
    let got = keys(
        &recover(&code("tests/fixtures/vyper_t.hex"))
            .unwrap()
            .variables,
    );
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
    assert_eq!(recover(&[]), Err(Error::EmptyCode));
    // Code with nothing to find is an answer, not an error.
    let none = recover(&[0xfe]).unwrap();
    assert!(none.variables.is_empty() && !none.truncated);
    let _ = recover(&[0x7f, 0x01, 0x02]); // a PUSH32 cut short
    assert!(hex_decode("0xzz").is_none());
}

#[test]
fn errors_name_the_problem() {
    let big = vec![0u8; laymark::MAX_CODE_LEN + 1];
    assert_eq!(
        recover(&big),
        Err(Error::TooLarge {
            len: big.len(),
            max: laymark::MAX_CODE_LEN
        })
    );
    // EIP-3541 reserves 0xef: a 7702 delegation or an EOF container is not EVM code.
    assert_eq!(recover(&[0xef, 0x01, 0x00, 0x11]), Err(Error::NotEvm));
    for e in [Error::EmptyCode, Error::NotEvm, Error::Panic] {
        assert!(!e.to_string().is_empty());
    }
}

/// A budget that runs out is a flag on the layout, not an error, and a step budget is
/// deterministic: the same code and the same steps give the same layout every time.
#[test]
fn truncation_is_a_flag_and_steps_are_deterministic() {
    let router = code("tests/fixtures/uniswap_v2_router.hex");
    let tiny = Options::new().with_steps(2_000);
    let a = recover_with(&router, &tiny).unwrap();
    assert!(a.truncated, "2,000 steps cannot cover a 22 KB router");
    assert_eq!(a, recover_with(&router, &tiny).unwrap());
    // Plenty of steps: not truncated, and a bigger budget changes nothing.
    let big = Options::new().with_steps(500_000_000);
    let full = recover_with(&router, &big).unwrap();
    assert!(!full.truncated);
    assert_eq!(
        full,
        recover_with(&router, &big.clone().with_steps(900_000_000)).unwrap()
    );
    // A wall-clock budget of one millisecond cuts the same contract short.
    let ms = recover_with(&router, &Options::new().with_budget_ms(1)).unwrap();
    assert!(ms.truncated);
}

/// A budget near the top of u64 is just a big budget: it must not wrap the shares handed to the
/// individual stages and cut the analysis short.
#[test]
fn a_huge_step_budget_is_no_different_from_a_big_one() {
    let usdc = code("tests/fixtures/usdc_implementation.hex");
    let big = recover_with(&usdc, &Options::new().with_steps(500_000_000)).unwrap();
    assert!(!big.truncated);
    for steps in [1u64 << 62, 1 << 63, (1 << 63) + 12_345, u64::MAX] {
        let got = recover_with(&usdc, &Options::new().with_steps(steps)).unwrap();
        assert_eq!(got, big, "steps = {steps}");
    }
}

/// Readers and writers come out sorted, so the same analysis is byte-stable.
#[test]
fn selector_lists_are_sorted() {
    for path in [
        "examples/Packed.hex",
        "tests/fixtures/usdc_implementation.hex",
    ] {
        let layout = recover_with(&code(path), &Options::new().with_steps(500_000_000)).unwrap();
        assert!(!layout.variables.is_empty(), "{path}");
        for v in &layout.variables {
            for list in [&v.readers, &v.writers] {
                let mut sorted = list.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(list, &sorted, "{path} slot {}", v.slot);
            }
        }
    }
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
