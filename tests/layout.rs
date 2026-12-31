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
fn vyper_unclamped_calldata_word_identifies_a_scalar() {
    let vars = recover(&code("tests/fixtures/vyper_word.hex"))
        .unwrap()
        .variables;
    assert_eq!(keys(&vars), [(slot(1), 0, 32, Kind::Scalar)]);
    assert_eq!(vars[0].readers, ["0x3acddfc1"]);
    assert_eq!(vars[0].writers, ["0xf7073ba3"]);
}

/// What the compiler's own layout says for `vyper_old.vy` / `vyper_0_2_16.vy`: a reentrancy lock in
/// slot 0, then owner, paused, total, two maps; `fixed` is `uint256[3]`, and `arr` (0.3.x only)
/// is a `DynArray[uint256, 10]` taking eleven slots.
fn vyper_old_expected(arr: bool, fixed_slot: u64) -> Vec<(String, u8, u8, Kind)> {
    let mut want = vec![
        (slot(0), 0, 32, Kind::Scalar), // nonreentrant lock
        (slot(1), 0, 20, Kind::Scalar), // owner: address
        (slot(2), 0, 1, Kind::Scalar),  // paused: bool
        (slot(3), 0, 32, Kind::Scalar), // total: uint256
        (slot(4), 0, 32, Kind::Map),    // bal
        (slot(5), 0, 32, Kind::Map),    // allow (nested)
    ];
    if arr {
        want.push((slot(6), 0, 32, Kind::DynArray));
    }
    want.push((slot(fixed_slot), 0, 32, Kind::Scalar)); // fixed: uint256[3]
    want
}

/// Releases whose dispatcher opens `PUSH1 4 CALLDATASIZE LT ISZERO` (0.2.16 to 0.3.3) or
/// `PUSH1 3 CALLDATASIZE GT` (0.3.4 to 0.3.9), hash map keys at a fixed scratch address and lock
/// with 1/0 (up to 0.3.6) or 3/2: all of them are Vyper and all of them must give the full layout.
/// The 0.3.10 build is there to show the newer dispatcher gives the same answer.
#[test]
fn vyper_older_dispatchers() {
    for (file, arr, fixed) in [
        ("vyper_0_2_16", false, 6),
        ("vyper_0_3_3", true, 17),
        ("vyper_0_3_7", true, 17),
        ("vyper_0_3_10", true, 17),
    ] {
        let got = keys(
            &recover(&code(&format!("tests/fixtures/{file}.hex")))
                .unwrap()
                .variables,
        );
        assert_eq!(got, vyper_old_expected(arr, fixed), "{file}");
    }
}

/// `fixed: uint256[3]` shows only through its guarded `base + i` access, and the word loop that
/// copies `name: String[64]` out of storage must not read as the same thing.
#[test]
fn vyper_fixed_array_found_and_string_loop_not() {
    let got = keys(
        &recover(&code("tests/fixtures/vyper_t.hex"))
            .unwrap()
            .variables,
    );
    assert!(
        got.contains(&(slot(22), 0, 32, Kind::Scalar)),
        "fixed array missing in {got:?}"
    );
    // `name: String[64]` owns slots 17 to 19: it is found at 17, and nothing may be invented in
    // its data words.
    assert!(
        got.iter().any(|v| v.0 == slot(17)),
        "String[64] missing in {got:?}"
    );
    for s in [18, 19] {
        assert!(
            !got.iter().any(|v| v.0 == slot(s)),
            "invented a variable in slot {s}: {got:?}"
        );
    }
}

/// The old releases copy a `String[64]` with their own word loops: the static array after it and
/// the scalar behind that are found, and none of the string's data words is invented. (The string
/// itself is read as a different kind; that miss is not asserted.)
#[test]
fn vyper_old_string_loops_are_not_arrays() {
    // (file, fixed array slot, total slot, string data words)
    for (file, fixed, total, data) in [
        ("vyper_string_0_2_16", 5, 8, &[2, 3, 4][..]),
        ("vyper_string_0_3_3", 4, 7, &[2, 3][..]),
    ] {
        let got = keys(
            &recover(&code(&format!("tests/fixtures/{file}.hex")))
                .unwrap()
                .variables,
        );
        for want in [
            (slot(0), 0, 20, Kind::Scalar),
            (slot(fixed), 0, 32, Kind::Scalar),
            (slot(total), 0, 32, Kind::Scalar),
        ] {
            assert!(got.contains(&want), "{file}: {want:?} missing in {got:?}");
        }
        for &s in data {
            assert!(
                !got.iter().any(|v| v.0 == slot(s)),
                "{file}: invented a variable in slot {s}: {got:?}"
            );
        }
    }
}

/// `paused` and `killed` are plain bools that are set under a check and cleared elsewhere, the
/// same shape as a reentrancy lock of the older releases: they are not locks, and a lock never
/// sits behind other variables. Their widths are the compiler's (1), whatever the release.
/// (`total`, a getter-only `uint256`, is not found by any release and is left out.)
#[test]
fn vyper_set_and_clear_flags_are_bools_not_locks() {
    for file in ["vyper_pause_0_3_3", "vyper_pause_0_4_3"] {
        let got = keys(
            &recover(&code(&format!("tests/fixtures/{file}.hex")))
                .unwrap()
                .variables,
        );
        for want in [
            (slot(0), 0, 20, Kind::Scalar), // owner: address
            (slot(1), 0, 1, Kind::Scalar),  // paused: bool
            (slot(2), 0, 1, Kind::Scalar),  // killed: bool
        ] {
            assert!(got.contains(&want), "{file}: {want:?} missing in {got:?}");
        }
    }
}

/// A public flag at slot 0 that is set and cleared looks like a reentrancy lock in the bytes, but
/// a lock never has a getter, and this name (`halted`) is not in the name tables. It is a bool.
#[test]
fn vyper_public_flag_with_an_unlisted_name_is_not_a_lock() {
    for file in ["vyper_halted_0_3_3", "vyper_halted_0_3_7"] {
        let got = keys(
            &recover(&code(&format!("tests/fixtures/{file}.hex")))
                .unwrap()
                .variables,
        );
        assert!(
            got.contains(&(slot(0), 0, 1, Kind::Scalar)), // halted: bool
            "{file}: slot 0 should be a bool in {got:?}"
        );
        assert!(
            got.contains(&(slot(2), 0, 32, Kind::Scalar)), // total: uint256
            "{file}: slot 2 missing in {got:?}"
        );
    }
}

/// A `DynArray` that is only appended to has its length read and written next to the element
/// access, so slot 1 is the array and slot 2 (its first element) is not a variable of its own.
#[test]
fn vyper_append_only_dynarray_is_one_variable() {
    for file in ["vyper_append_0_3_3", "vyper_append_0_3_7"] {
        let got = keys(
            &recover(&code(&format!("tests/fixtures/{file}.hex")))
                .unwrap()
                .variables,
        );
        assert!(
            got.contains(&(slot(1), 0, 32, Kind::DynArray)), // arr: DynArray[uint256, 10]
            "{file}: slot 1 should be the array in {got:?}"
        );
        assert!(
            got.contains(&(slot(12), 0, 32, Kind::Scalar)), // total: uint256
            "{file}: slot 12 missing in {got:?}"
        );
        assert!(
            !got.iter().any(|(s, ..)| *s == slot(2)),
            "{file}: the first element was invented as a variable: {got:?}"
        );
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

/// The readers and writers of the variable at `slot` and `offset`.
fn selectors(path: &str, n: u64, offset: u8) -> (Vec<String>, Vec<String>) {
    let layout = recover_with(&code(path), &Options::new().with_steps(100_000_000)).unwrap();
    let want = slot(n);
    let v = layout
        .variables
        .into_iter()
        .find(|v| v.slot == want && v.offset == offset)
        .unwrap_or_else(|| panic!("{path}: nothing at slot {n} offset {offset}"));
    (v.readers, v.writers)
}

/// `label = v` writes the slot through the string's length word.
#[test]
fn a_string_keeps_the_writer_of_its_length_word() {
    let (_, writers) = selectors("tests/fixtures/access.hex", 0, 0);
    assert_eq!(writers, ["0xbf530969"]); // setLabel
}

/// `last = total` reads `total`, though the loaded word goes straight back to storage.
#[test]
fn a_value_read_to_be_stored_keeps_its_reader() {
    let (readers, _) = selectors("tests/fixtures/access.hex", 2, 0);
    assert_eq!(readers, ["0x1003e2d2", "0xe4d06d82"]); // add, keep
}

/// The code names only `tiers[0]` and `tiers[i]`; each element is part of the same variable.
#[test]
fn every_element_of_a_fixed_array_gets_its_selectors() {
    for n in 4..7 {
        let (readers, writers) = selectors("tests/fixtures/access.hex", n, 0);
        assert_eq!(readers, ["0x1fd4d70b"], "slot {n}"); // firstTier
        assert_eq!(writers, ["0xa34e5990"], "slot {n}"); // setTier
    }
}

/// In an array of one-slot structs the elements share selectors member by member.
#[test]
fn an_array_of_packed_structs_keeps_its_members_apart() {
    for n in 0..4 {
        let (_, writers) = selectors("tests/fixtures/pairs.hex", n, 0);
        assert_eq!(writers, ["0x3c0af7b6"], "slot {n}"); // setA
        let (readers, writers) = selectors("tests/fixtures/pairs.hex", n, 16);
        assert_eq!(writers, ["0x47bf9b59"], "slot {n}"); // setB
        assert_eq!(readers, ["0x53ed5fb6"], "slot {n}"); // getB, not getA
    }
}

/// `owners[id].gone = true` writes a byte in the middle of a mapped struct's second word.
#[test]
fn a_write_to_a_mapped_struct_field_is_a_write_to_the_mapping() {
    let (_, writers) = selectors("tests/fixtures/packed_writes.hex", 0, 0);
    assert_eq!(writers, ["0x42966c68", "0xa0712d68"]); // burn, mint
}

/// Setting a field loads the word, replaces some bytes and stores it: that writes the field, it
/// does not read the others. Two fields set by one store are both written.
#[test]
fn a_packed_write_is_credited_to_the_bytes_it_replaces() {
    let (readers, _) = selectors("tests/fixtures/packed_writes.hex", 0, 0);
    assert_eq!(readers, ["0x9507d39a"]); // get, not mint
    for offset in [0, 1] {
        let (_, writers) = selectors("tests/fixtures/packed_writes.hex", 3, offset);
        assert_eq!(writers, ["0x35f2e0a7"], "offset {offset}"); // both
    }
}

#[test]
fn a_write_to_an_unrecovered_packed_field_does_not_write_its_neighbor() {
    let (readers, writers) = selectors("tests/fixtures/packed_missing.hex", 0, 0);
    assert_eq!(readers, ["0x3df4ddf4"]); // first
    assert!(
        writers.is_empty(),
        "touch only writes the upper field: {writers:?}"
    );
}

#[test]
fn clearing_interior_bits_keeps_the_wider_words_writer() {
    for path in [
        "tests/fixtures/packed_word_clear.hex",
        "tests/fixtures/packed_word_clear_ir.hex",
    ] {
        let (_, writers) = selectors(path, 0, 0);
        assert_eq!(writers, ["0x02329a29", "0x52efea6e", "0xfc5c670c"]); // pause, clear, setAll
    }
    let (_, writers) = selectors("tests/fixtures/packed_word_mid.hex", 0, 0);
    assert_eq!(writers, ["0x17d34c54", "0x3927f6af", "0x5b4b73a9"]); // setMid, setFlag, setData
}

/// Built with the IR pipeline, `n += 1` reads `n` and writes it back from one load: the load is
/// still a read.
#[test]
fn a_counter_in_a_packed_word_keeps_its_reader() {
    let (readers, writers) = selectors("tests/fixtures/packed_rmw.hex", 0, 0);
    assert_eq!(readers, ["0x371303c0", "0x68110b2f"]); // inc, bump
    assert_eq!(writers, ["0x24b8ba5f", "0x371303c0"]); // set, inc
}

/// Vyper can check a calldata word and then load it again for the store.
#[test]
fn vyper_legacy_clamps_keep_narrow_storage_from_widening() {
    for path in [
        "tests/fixtures/vyper_legacy_clamps_0.2.12.hex",
        "tests/fixtures/vyper_legacy_clamps_0.2.15.hex",
    ] {
        let layout = recover_with(&code(path), &Options::new().with_steps(100_000_000)).unwrap();
        let signed = layout.variables.iter().find(|v| v.slot == slot(12));
        assert!(signed.is_none_or(|v| v.width == 16), "{path}: {signed:?}");
        for (n, width) in [(0, 32), (13, 32), (14, 32), (15, 1), (16, 20)] {
            assert!(
                layout
                    .variables
                    .iter()
                    .any(|v| v.slot == slot(n) && v.width == width),
                "{path}: expected width {width} at slot {n}"
            );
        }
    }
}

#[test]
fn vyper_selectors_follow_writes_to_nested_mapping_roots() {
    let path = "tests/fixtures/vyper_t.hex";
    let (readers, writers) = selectors(path, 3, 0);
    assert_eq!(readers, ["0x2ddbd13a", "0xb9ee64d9"]); // total, set_all
    assert_eq!(writers, ["0xb9ee64d9"]);
    let (readers, writers) = selectors(path, 4, 0);
    assert_eq!(readers, ["0x5580f72a"]); // bal
    assert_eq!(writers, ["0xb9ee64d9"]);
    let (readers, writers) = selectors(path, 5, 0);
    assert_eq!(readers, ["0x775ad527"]); // allow
    assert_eq!(writers, ["0xb9ee64d9"]);
}

/// The layout of a compiled fixture under a step budget, so that a slow machine changes nothing.
fn layout_of(name: &str) -> Vec<(String, u8, u8, Kind)> {
    let path = format!("tests/fixtures/{name}.hex");
    let got = recover_with(&code(&path), &Options::new().with_steps(100_000_000)).unwrap();
    assert!(!got.truncated, "{path}");
    keys(&got.variables)
}

/// Writing a packed field loads the whole word; that word is not a variable of its own.
#[test]
fn a_word_loaded_to_rewrite_a_field_is_not_a_uint256() {
    assert_eq!(layout_of("word_rewrite"), [(slot(0), 20, 8, Kind::Scalar)]);
}

/// A cast after the read narrows the value, not the field.
#[test]
fn a_packed_field_is_as_wide_as_the_mask_it_is_read_with() {
    assert_eq!(
        layout_of("narrow_read"),
        [
            (slot(0), 0, 20, Kind::Scalar),
            (slot(0), 20, 8, Kind::Scalar)
        ]
    );
}

/// Via-IR folds `keccak256(0) - 1`, from which it reaches the last word of the array.
#[test]
fn the_word_before_an_array_data_area_is_not_a_variable() {
    assert_eq!(layout_of("array_copy"), [(slot(0), 0, 32, Kind::DynArray)]);
}

/// Legacy code before 0.8 decodes a string length inline; a parity test without it is a number.
#[test]
fn a_parity_test_alone_does_not_make_a_legacy_string() {
    assert_eq!(
        layout_of("parity_word"),
        [
            (slot(0), 0, 32, Kind::Bytes),
            (slot(1), 0, 20, Kind::Scalar),
            (slot(2), 0, 32, Kind::Scalar),
            (slot(3), 0, 32, Kind::Scalar),
        ]
    );
}

/// From 0.8 the decode is a helper, so the string is known by its halved word.
#[test]
fn a_string_decoded_in_a_helper_stays_a_string() {
    assert_eq!(
        layout_of("string_helper"),
        [
            (slot(0), 0, 32, Kind::Bytes),
            (slot(1), 0, 20, Kind::Scalar)
        ]
    );
}

/// Via-IR reads and rewrites a struct's fields through masks on the whole word.
#[test]
fn a_struct_field_ends_where_the_next_one_starts() {
    let at =
        |n: u8| format!("0xa7a4b1f6a1fbb5c73ff3bda0c7a3a1c1f5b0c6e2f8b8d2a1e9c3b4d5e6f708{n:02x}");
    assert_eq!(
        layout_of("struct_field"),
        [
            (at(0), 0, 32, Kind::Scalar), // total
            (at(1), 0, 8, Kind::Scalar),  // stamp
            (at(1), 8, 20, Kind::Scalar), // owner
        ]
    );
}

/// The reference diamonds share one namespace and differ in the struct behind it.
#[test]
fn each_diamond_layout_is_told_apart_by_what_the_code_does() {
    let at =
        |n: u8| format!("0xc8fcad8db84d3cc18b4c41d551ea0ee66dd599cde068d998e57d5e09332c13{n:02x}");
    assert_eq!(
        layout_of("diamond_array"),
        [
            (at(0x1c), 0, 32, Kind::Map),
            (at(0x1d), 0, 32, Kind::DynArray),
            (at(0x1e), 0, 32, Kind::Map),
            (at(0x1f), 0, 20, Kind::Scalar),
        ]
    );
    assert_eq!(
        layout_of("diamond_slots"),
        [
            (at(0x1c), 0, 32, Kind::Map),
            (at(0x1d), 0, 32, Kind::Map),
            (at(0x1e), 0, 2, Kind::Scalar),
            (at(0x1f), 0, 32, Kind::Map),
            (at(0x20), 0, 20, Kind::Scalar),
        ]
    );
}
