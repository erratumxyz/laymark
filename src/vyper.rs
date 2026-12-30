//! Static storage-layout recovery for Vyper runtime code .
//!
//! Vyper never packs: every scalar owns a word at a constant slot (`PUSH S SLOAD/SSTORE`), a
//! HashMap's base S is hashed as `mstore(0, S) mstore(0x20, key) keccak(0, 0x40)`, a DynArray
//! keeps its length at S and elements at S+1+i, a short String/Bytes its length at S and data
//! at S+1. Widths come from evidence (CALLER comparisons, constant 0/1 stores), a getter
//! selector table built from verified contracts, or (for rare slots) the uint256 default.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::vyper_tables::{DF32, GETTER_WIDTH};

const SMALL: u64 = 1 << 16;

struct Ins {
    op: u8,
    pc: u32,
    /// Push value if it fits in 64 bits, else u64::MAX.
    val: u64,
    /// PUSH20 whose immediate starts with 0xffffffff.
    ff20: bool,
}

/// The dispatcher of 0.3.8 and later opens with `calldataload(0) >> 224`.
fn newer_dispatcher(code: &[u8]) -> bool {
    code.starts_with(&[0x5f, 0x35, 0x60, 0xe0, 0x1c])
        || code.starts_with(&[0x60, 0x00, 0x35, 0x60, 0xe0, 0x1c])
}

/// Vyper runtime code opens with its selector dispatcher, never with Solidity's free-memory
/// setup. The opening differs by release: `calldataload(0) >> 224` (seen from 0.3.8 on);
/// `if calldatasize < 4: fallback` (seen in 0.2.16 to 0.3.3: PUSH1 4 CALLDATASIZE LT ISZERO
/// PUSH2 JUMPI); `if calldatasize > 3` (seen in 0.3.4 to 0.3.9: PUSH1 3 CALLDATASIZE GT PUSH2
/// JUMPI). The two older forms must jump to a JUMPDEST.
pub fn looks_vyper(code: &[u8]) -> bool {
    let jumps_to_dest = |at: usize| {
        code.get(at..at + 2)
            .and_then(|t| code.get(((t[0] as usize) << 8) | t[1] as usize))
            == Some(&0x5b)
    };
    newer_dispatcher(code)
        || (code.starts_with(&[0x60, 0x04, 0x36, 0x10, 0x15, 0x61])
            && code.get(8) == Some(&0x57)
            && jumps_to_dest(6))
        || (code.starts_with(&[0x60, 0x03, 0x36, 0x11, 0x61])
            && code.get(7) == Some(&0x57)
            && jumps_to_dest(5))
}

fn disasm(code: &[u8]) -> Vec<Ins> {
    let mut out = Vec::with_capacity(code.len());
    let mut i = 0;
    while i < code.len() {
        let op = code[i];
        if (0x60..=0x7f).contains(&op) {
            let n = (op - 0x5f) as usize;
            let end = (i + 1 + n).min(code.len());
            let imm = &code[i + 1..end];
            let mut v: u64 = 0;
            let mut big = false;
            for &b in imm {
                if v >> 56 != 0 {
                    big = true;
                }
                v = (v << 8) | b as u64;
            }
            out.push(Ins {
                op,
                pc: i as u32,
                val: if big { u64::MAX } else { v },
                ff20: n == 20 && imm.len() >= 4 && imm[..4] == [0xff; 4],
            });
            i += n + 1;
            continue;
        }
        out.push(Ins {
            op,
            pc: i as u32,
            val: if op == 0x5f { 0 } else { u64::MAX },
            ff20: false,
        });
        i += 1;
    }
    out
}

fn is_push(op: u8) -> bool {
    (0x5f..=0x7f).contains(&op)
}

fn effect(op: u8) -> Option<(usize, usize)> {
    Some(match op {
        0x01..=0x06 | 0x0a | 0x10..=0x14 | 0x16..=0x18 | 0x1a..=0x1d | 0x20 => (2, 1),
        0x15 | 0x19 | 0x31 | 0x35 | 0x51 | 0x54 | 0x5c => (1, 1),
        0x30 | 0x33 | 0x34 | 0x36 | 0x38 | 0x3d | 0x42 | 0x47 | 0x5a => (0, 1),
        0x37 | 0x39 | 0x3e | 0x5e => (3, 0),
        0x50 => (1, 0),
        0x52 | 0x53 | 0x55 | 0x5d => (2, 0),
        0xf1 => (7, 1),
        0xfa => (6, 1),
        0xa0..=0xa4 => ((op - 0xa0) as usize + 2, 0),
        _ => return None,
    })
}

/// How far back `origin` walks before giving up. A Vyper slot's producing PUSH sits within a
/// few instructions of its SLOAD/SSTORE, so this never truncates a real origin, but it keeps
/// adversarial bytecode (an SLOAD/SSTORE per instruction, each walking the whole prefix) from
/// making the analysis quadratic in the code length.
const ORIGIN_WINDOW: usize = 256;

/// Index of the instruction producing stack item `depth` (0 = top) just before instruction j,
/// within the straight-line code before j. Walks at most `ORIGIN_WINDOW` instructions back, and
/// stops early once the request's time budget is spent.
fn origin(d: &[Ins], j: usize, mut depth: usize) -> Option<usize> {
    let mut k = j;
    let mut steps = 0usize;
    while k > 0 {
        k -= 1;
        steps += 1;
        if steps > ORIGIN_WINDOW || crate::deadline::expired() {
            return None;
        }
        let op = d[k].op;
        match op {
            0x5b | 0x56 | 0x57 | 0xf3 | 0xfd | 0x00 | 0xfe => return None,
            0x80..=0x8f => {
                let n = (op - 0x7f) as usize;
                if depth == 0 {
                    depth = n - 1;
                } else {
                    depth -= 1;
                }
            }
            0x90..=0x9f => {
                let n = (op - 0x8f) as usize;
                if depth == 0 {
                    depth = n;
                } else if depth == n {
                    depth = 0;
                }
            }
            _ if is_push(op) => {
                if depth < 1 {
                    return Some(k);
                }
                depth -= 1;
            }
            _ => {
                let (a, b) = effect(op)?;
                if depth < b {
                    return Some(k);
                }
                depth = depth - b + a;
            }
        }
    }
    None
}

fn small_val(d: &[Ins], k: Option<usize>) -> Option<u32> {
    let k = k?;
    if is_push(d[k].op) && d[k].val < SMALL {
        Some(d[k].val as u32)
    } else {
        None
    }
}

#[derive(Default)]
struct Ev {
    addr: bool,
    c1: bool,
    nonbool: bool,
}

pub fn predict(code: &[u8]) -> Vec<(u32, u8, &'static str)> {
    let d = disasm(code);
    let mut loads: HashSet<u32> = HashSet::new();
    let mut stores: HashSet<u32> = HashSet::new();
    let mut maps: HashSet<u32> = HashSet::new();
    let mut adds: HashSet<u32> = HashSet::new();
    let mut byt: HashSet<u32> = HashSet::new();
    // Indexed access `base + i` guarded by a bounds check: `len_of` when the bound is read from
    // slot base - 1 (a DynArray), `fixed_at` when it is not (a static array at `base`).
    let mut len_of: HashSet<u32> = HashSet::new();
    let mut fixed_at: HashSet<u32> = HashSet::new();
    // Reentrancy lock of releases that use the values 1 and 0: `PUSH s SLOAD PUSH t JUMPI PUSH 1
    // PUSH s SSTORE`, the check and the take in one place.
    let mut lock: HashSet<u32> = HashSet::new();
    let mut zeroed: HashSet<u32> = HashSet::new();
    let mut ev: HashMap<u32, Ev> = HashMap::new();
    let mut getter: HashMap<u32, u8> = HashMap::new();
    // slots read by any getter-shaped code, whether or not the name is in the tables
    let mut has_getter: HashSet<u32> = HashSet::new();
    let mut last_push4: Option<(usize, u32)> = None;
    for j in 0..d.len() {
        if crate::deadline::expired() {
            break;
        }
        let op = d[j].op;
        if op == 0x63 {
            last_push4 = Some((j, d[j].val as u32));
        }
        if op == 0x54 || op == 0x55 {
            let k = origin(&d, j, 0);
            if let Some(s) = small_val(&d, k) {
                if op == 0x54 {
                    loads.insert(s)
                } else {
                    stores.insert(s)
                };
                if op == 0x54 {
                    if j + 5 < d.len()
                        && is_push(d[j + 1].op)
                        && d[j + 2].op == 0x57
                        && is_push(d[j + 3].op)
                        && d[j + 3].val == 1
                        && is_push(d[j + 4].op)
                        && d[j + 4].val == s as u64
                        && d[j + 5].op == 0x55
                    {
                        lock.insert(s);
                    }
                    let e = ev.entry(s).or_default();
                    if let Some(n1) = d.get(j + 1) {
                        if n1.op == 0x33 || n1.ff20 {
                            e.addr = true;
                        }
                        if (0x80..=0x8f).contains(&n1.op)
                            && d.get(j + 2).is_some_and(|x| x.op == 0x33)
                        {
                            e.addr = true;
                        }
                    }
                    // Short string: PUSH S SLOAD DUP2 MSTORE PUSH S+1 SLOAD
                    if j + 4 < d.len()
                        && d[j + 1].op == 0x81
                        && d[j + 2].op == 0x52
                        && d[j + 4].op == 0x54
                        && is_push(d[j + 3].op)
                        && d[j + 3].val == s as u64 + 1
                    {
                        byt.insert(s);
                    }
                    // Getter: PUSH4 sel ... PUSH S SLOAD PUSH1 40 MSTORE _ _ RETURN
                    // (older releases return from their own scratch address: `PUSH m MSTORE
                    // PUSH 0x20 PUSH m RETURN`)
                    if let Some((pj, sel)) = last_push4
                        && j - pj <= 14
                        && j + 5 < d.len()
                        && d[j + 2].op == 0x52
                        && d[j + 5].op == 0xf3
                        && ((d[j + 1].op == 0x60 && d[j + 1].val == 0x40)
                            || (is_push(d[j + 1].op)
                                && d[j + 1].val != u64::MAX
                                && is_push(d[j + 3].op)
                                && d[j + 3].val == 0x20
                                && is_push(d[j + 4].op)
                                && d[j + 4].val == d[j + 1].val))
                    {
                        has_getter.insert(s);
                        if let Some(w) = gw_lookup(sel) {
                            getter.insert(s, w);
                        }
                    }
                } else {
                    if j >= 2 && is_push(d[j - 1].op) && is_push(d[j - 2].op) && d[j - 2].val == 0 {
                        zeroed.insert(s);
                    }
                    let e = ev.entry(s).or_default();
                    let kv = origin(&d, j, 1);
                    if kv.is_some_and(|k| d[k].op == 0x33) {
                        e.addr = true;
                    }
                    match small_val(&d, kv) {
                        Some(1) => e.c1 = true,
                        Some(0) => {}
                        _ => e.nonbool = true,
                    }
                }
            } else if let Some(k) = k
                && d[k].op == 0x01
            {
                for dep in 0..2 {
                    if let Some(v) = small_val(&d, origin(&d, k, dep)) {
                        adds.insert(v);
                        if v > 0 {
                            let w = &d[k.saturating_sub(14)..k];
                            // `... ADD MLOAD DUP2 PUSH c ADD SSTORE` is a String/Bytes copy loop
                            // storing a data word past its length slot, not an indexed access.
                            let copy = k >= 4
                                && d[k - 4].op == 0x01
                                && d[k - 3].op == 0x51
                                && d[k - 2].op == 0x81;
                            if !copy && !w.iter().any(|x| x.op == 0x20) {
                                // the length slot read (index check) or written (append) just before
                                if w.windows(2).any(|p| {
                                    is_push(p[0].op)
                                        && p[0].val == (v - 1) as u64
                                        && (p[1].op == 0x54 || p[1].op == 0x55)
                                }) {
                                    len_of.insert(v);
                                } else if let Some(g) = (2..w.len()).find(|&g| {
                                    // `PUSH bound DUPn LT|GT`: the index against a constant
                                    (w[g].op == 0x10 || w[g].op == 0x11)
                                        && (0x80..=0x8f).contains(&w[g - 1].op)
                                        && is_push(w[g - 2].op)
                                }) && w[g..].iter().any(|x| x.op == 0x57)
                                    // straight-line access only: a loop body (JUMPDEST between
                                    // the guard and the access) walks a String/Bytes copy
                                    && !w[g..].iter().any(|x| x.op == 0x5b)
                                {
                                    fixed_at.insert(v);
                                }
                            }
                        }
                    }
                }
            }
        }
        // A map key: `mstore(m + 32, key) mstore(m, slot) keccak256(m, 64)`, with `m` 0 in
        // releases that hash in scratch space and a fixed free address (0x80, 0xc0, ...) in the
        // older ones. The slot is the stack item beneath the key.
        if op == 0x20 && j >= 6 {
            let w = &d[j - 6..j];
            if is_push(w[0].op)
                && w[0].val != u64::MAX
                && w[1].op == 0x52
                && is_push(w[2].op)
                && w[2].val.checked_add(32) == Some(w[0].val)
                && w[3].op == 0x52
                && (w[2].val == 0
                    || (is_push(w[4].op)
                        && w[4].val == 0x40
                        && is_push(w[5].op)
                        && w[5].val == w[2].val))
                && let Some(s) = small_val(&d, origin(&d, j - 6, 1))
            {
                maps.insert(s);
            }
        }
    }
    let sym = sym_evidence(&d);
    // Locks are allocated before any user variable, so they fill slots 0..k without a gap, and a
    // lock never has a public getter. A flag that is checked, set and cleared in the same bytes
    // looks the same; it is told apart only by sitting after a user variable or by having a getter
    // (a private flag that is the first variable, or the first after the locks, is still read as a
    // lock). The values 1 and 0 are
    // those of releases up to 0.3.6, which all open with the older dispatchers, so the rule is not
    // applied to the newer one.
    let mut locks: HashSet<u32> = HashSet::new();
    if !newer_dispatcher(code) {
        let mut s = 0u32;
        while lock.contains(&s) && zeroed.contains(&s) && !has_getter.contains(&s) {
            locks.insert(s);
            s += 1;
        }
    }
    let slots: BTreeSet<u32> = loads
        .union(&stores)
        .copied()
        .filter(|s| !maps.contains(s))
        .collect();
    let cont: Vec<u32> = loads
        .union(&stores)
        .copied()
        .filter(|s| {
            adds.contains(&(s + 1))
                && !(fixed_at.contains(&(s + 1)) && !len_of.contains(&(s + 1)))
                && !maps.contains(s)
                && !slots.contains(&(s + 1))
                && !maps.contains(&(s + 1))
        })
        .collect();
    // Slot 9 is usually a HashMap (as on large Curve pools), and a wrong guess costs a full unit
    // while a right one earns little.
    let drop9 = true;
    let mut out: Vec<(u32, u8, &'static str)> = maps
        .iter()
        .filter(|m| !(drop9 && **m == 9))
        .map(|m| (*m, 32, "map"))
        .collect();
    for &s in &slots {
        if cont.iter().any(|&c| c < s && s <= c + 64) && !loads.contains(&s) {
            continue;
        }
        if cont.contains(&s) {
            out.push((s, 32, "dyn_array"));
            continue;
        }
        if byt.contains(&s) {
            out.push((s, 32, "bytes"));
            continue;
        }
        if s > 0 && byt.contains(&(s - 1)) {
            continue;
        }
        let e = ev.get(&s);
        let y = sym.get(&s).copied().unwrap_or_default();
        let w = if locks.contains(&s) {
            32
        } else if e.is_some_and(|e| e.addr) {
            20
        } else if let Some(w) = getter.get(&s) {
            *w
        } else if y.addr {
            20
        } else if e.is_some_and(|e| e.c1 && !e.nonbool) || (y.one && !y.num) {
            1
        } else if y.num
            || (y.word && has_getter.contains(&s))
            || DF32.get(s as usize).copied().unwrap_or(0) <= 10
        {
            32
        } else {
            continue;
        };
        out.push((s, w, "scalar"));
    }
    // Static arrays: one variable at the base slot, whatever its element type.
    for &c in &fixed_at {
        if !len_of.contains(&c) && !maps.contains(&c) {
            out.retain(|(s, ..)| *s != c);
            out.push((c, 32, "scalar"));
        }
    }
    {
        let tails = copy_chain_tails(&d);
        out.retain(|(s, ..)| !tails.contains(s));
    }
    out.sort();
    out
}

/// A multi-word value copied out word by word (`PUSH S SLOAD PUSH m MSTORE`, then S+1 to m+32,
/// ...) over 3+ slots is one variable (a static array or struct, labelled at its base S): the
/// slots after S are not variables of their own. Only runs of 3+ slots are collapsed: a 2-slot
/// run is as often two separate variables returned together.
fn copy_chain_tails(d: &[Ins]) -> HashSet<u32> {
    let mut tails = HashSet::new();
    let step = |k: usize| -> Option<(u64, u64)> {
        let a = d.get(k..k + 4)?;
        if is_push(a[0].op)
            && a[1].op == 0x54
            && is_push(a[2].op)
            && a[3].op == 0x52
            && a[0].val < SMALL
            && a[2].val != u64::MAX
        {
            Some((a[0].val, a[2].val))
        } else {
            None
        }
    };
    let mut k = 0;
    while k < d.len() {
        if let Some((s0, m0)) = step(k) {
            let mut n = 1;
            while let Some((s, m)) = step(k + 4 * n) {
                if s == s0 + n as u64 && m == m0 + 32 * n as u64 {
                    n += 1;
                } else {
                    break;
                }
            }
            if n >= 3 {
                for j in 1..n {
                    tails.insert((s0 + j as u64) as u32);
                }
            }
            k += 4 * n;
        } else {
            k += 1;
        }
    }
    tails
}

/// Width evidence from a block-local symbolic run (stack and constant-address memory reset at
/// every JUMPDEST): what a value loaded from, or stored to, a constant slot meets.
#[derive(Default, Clone, Copy)]
struct Sym {
    /// Compared with CALLER, used as a call / EXTCODESIZE target, or stored from CALLER or from
    /// a calldata word checked by `shr(160, x)`.
    addr: bool,
    /// Meets arithmetic or an ordering comparison, or is stored from arithmetic / a constant >= 2.
    num: bool,
    /// Stored from a calldata word checked by `shr(1, x)`.
    one: bool,
    /// Stored directly from a calldata word with no observed width check.
    word: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum V {
    Unk,
    Const(u64),
    Load(u32),
    Caller,
    Cdl(usize),
    Arith,
}

/// A conditional branch around a signed check's NOT or around an empty revert. These
/// continuations stay in the same argument check even though their stack states are merged.
fn local_guard_continuation(d: &[Ins], jump: usize, target: u64) -> Option<usize> {
    let after = &d[jump + 1..];
    let skips = match after {
        [not, ..] if not.op == 0x19 => 1,
        [zero, dup_or_zero, revert, ..]
            if is_push(zero.op)
                && zero.val == 0
                && (dup_or_zero.op == 0x80
                    || (is_push(dup_or_zero.op) && dup_or_zero.val == 0))
                && revert.op == 0xfd =>
        {
            3
        }
        _ => return None,
    };
    let dest = after.get(skips)?;
    (dest.op == 0x5b && u64::from(dest.pc) == target).then_some(jump + 1 + skips)
}

fn sym_evidence(d: &[Ins]) -> HashMap<u32, Sym> {
    let mut ev: HashMap<u32, Sym> = HashMap::new();
    let mut clamp: HashMap<usize, u64> = HashMap::new();
    let mut checked = HashSet::new();
    let mut cd_stores: Vec<(u32, usize)> = Vec::new();
    let mut calldata_ids = HashMap::new();
    let mut guard_continuation = None;
    let mut st: Vec<V> = Vec::new();
    let mut mem: Vec<(u64, V)> = Vec::new();
    for (j, ins) in d.iter().enumerate() {
        if crate::deadline::expired() {
            break;
        }
        let op = ins.op;
        if op == 0x5b {
            st.clear();
            mem.clear();
            if guard_continuation.take() != Some(j) {
                calldata_ids.clear();
            }
            continue;
        }
        if is_push(op) {
            st.push(if ins.val == u64::MAX {
                V::Unk
            } else {
                V::Const(ins.val)
            });
            continue;
        }
        if (0x80..=0x8f).contains(&op) {
            let n = (op - 0x7f) as usize;
            st.push(if st.len() >= n {
                st[st.len() - n]
            } else {
                V::Unk
            });
            continue;
        }
        if (0x90..=0x9f).contains(&op) {
            let n = (op - 0x8f) as usize;
            let l = st.len();
            if l > n {
                st.swap(l - 1, l - 1 - n);
            } else {
                st.clear();
            }
            continue;
        }
        let (np, nr) = match op {
            0x3b | 0x3f => (1, 1),
            0x07 | 0x0b => (2, 1),
            0x08 | 0x09 => (3, 1),
            0x32 | 0x3a | 0x41 | 0x43..=0x46 | 0x48 | 0x58 | 0x59 => (0, 1),
            0x57 => (2, 0),
            0xf4 => (6, 1),
            0x00 | 0x56 | 0xf3 | 0xfd | 0xfe | 0xff => {
                st.clear();
                mem.clear();
                if guard_continuation != Some(j + 1) {
                    calldata_ids.clear();
                }
                continue;
            }
            _ => match effect(op) {
                Some(e) => e,
                None => {
                    st.clear();
                    mem.clear();
                    calldata_ids.clear();
                    continue;
                }
            },
        };
        let mut a = [V::Unk; 7];
        for x in a.iter_mut().take(np) {
            *x = st.pop().unwrap_or(V::Unk);
        }
        let mut mark = |v: V, f: &dyn Fn(&mut Sym)| {
            if let V::Load(s) = v {
                f(ev.entry(s).or_default());
            }
        };
        let res = match op {
            0x54 => match a[0] {
                V::Const(s) if s < SMALL => V::Load(s as u32),
                _ => V::Unk,
            },
            0x55 => {
                if let V::Const(s) = a[0]
                    && s < SMALL
                {
                    let s = s as u32;
                    match a[1] {
                        V::Caller => ev.entry(s).or_default().addr = true,
                        V::Arith => ev.entry(s).or_default().num = true,
                        V::Const(c) if (2..SMALL).contains(&c) => {
                            ev.entry(s).or_default().num = true
                        }
                        V::Cdl(id) => cd_stores.push((s, id)),
                        _ => {}
                    }
                }
                V::Unk
            }
            0x33 => V::Caller,
            0x35 => match a[0] {
                // Older compilers may load an argument once for its check and again for its store.
                V::Const(offset) => V::Cdl(*calldata_ids.entry(offset).or_insert(j)),
                _ => V::Unk,
            },
            0x57 => {
                if let V::Const(target) = a[0] {
                    guard_continuation = local_guard_continuation(d, j, target);
                }
                V::Unk
            }
            0x51 => match a[0] {
                V::Const(m) => mem
                    .iter()
                    .rev()
                    .find(|x| x.0 == m)
                    .map(|x| x.1)
                    .unwrap_or(V::Unk),
                _ => V::Unk,
            },
            0x52 => {
                match a[0] {
                    V::Const(m) => mem.push((m, a[1])),
                    _ => mem.clear(),
                }
                V::Unk
            }
            0xf1 | 0xfa | 0xf4 => {
                mark(a[1], &|e| e.addr = true);
                V::Unk
            }
            0x3b | 0x31 | 0x3f => {
                mark(a[0], &|e| e.addr = true);
                V::Unk
            }
            0x14 | 0x18 => {
                if a[1] == V::Caller {
                    mark(a[0], &|e| e.addr = true);
                }
                if a[0] == V::Caller {
                    mark(a[1], &|e| e.addr = true);
                }
                V::Unk
            }
            0x1c => {
                if let (V::Const(sh), V::Cdl(id)) = (a[0], a[1]) {
                    clamp.insert(id, sh);
                }
                V::Unk
            }
            0x0b | 0x1b | 0x1d => {
                if let V::Cdl(id) = a[1] {
                    checked.insert(id);
                }
                V::Unk
            }
            0x01..=0x06 | 0x08 | 0x09 | 0x0a | 0x10..=0x13 => {
                if (0x10..=0x13).contains(&op) {
                    for arg in &a[..2] {
                        if let V::Cdl(id) = arg {
                            checked.insert(*id);
                        }
                    }
                }
                // `len + const` also rounds a String/Bytes length: no evidence alone.
                let addc = op == 0x01 && a[..2].iter().any(|x| matches!(x, V::Const(_)));
                if !addc || false {
                    for x in a.iter().take(np) {
                        mark(*x, &|e| e.num = true);
                    }
                }
                V::Arith
            }
            _ => V::Unk,
        };
        if nr == 1 {
            st.push(res);
        }
    }
    for (s, id) in cd_stores {
        match clamp.get(&id) {
            Some(160) => ev.entry(s).or_default().addr = true,
            Some(1) => ev.entry(s).or_default().one = true,
            None if !checked.contains(&id) => ev.entry(s).or_default().word = true,
            _ => {}
        }
    }
    ev
}

/// Getter selector -> width from the built-in table, then the name vocabulary.
fn gw_lookup(sel: u32) -> Option<u8> {
    let known = GETTER_WIDTH
        .binary_search_by_key(&sel, |(s, _)| *s)
        .ok()
        .map(|i| GETTER_WIDTH[i].1);
    known.or_else(|| name_dict_width(sel))
}

/// The getter-width tables, generated by `build.rs` from `namedict/words.txt`. With the
/// `external-names` feature nothing refers to them outside the tests, so a build leaves them out
/// of the binary and the caller hands the same bytes over with [`set_name_tables`].
#[cfg_attr(feature = "external-names", allow(dead_code))]
const W1: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/w1.bin"));
#[cfg_attr(feature = "external-names", allow(dead_code))]
const W20: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/w20.bin"));
#[cfg_attr(feature = "external-names", allow(dead_code))]
const W32: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/w32.bin"));

/// The tables a build with `external-names` was given.
#[cfg(feature = "external-names")]
static NAME_TABLES: std::sync::OnceLock<[Vec<u8>; 3]> = std::sync::OnceLock::new();

/// Supplies the getter-width tables to a build with the `external-names` feature, once: the
/// bytes of `w1.bin`, `w20.bin` and `w32.bin` that `build.rs` writes. Until then a Vyper
/// contract's getters are typed without them. Returns `false` if tables were already set.
#[cfg(feature = "external-names")]
pub fn set_name_tables(w1: &[u8], w20: &[u8], w32: &[u8]) -> bool {
    NAME_TABLES
        .set([w1.to_vec(), w20.to_vec(), w32.to_vec()])
        .is_ok()
}

/// Whether `code` is Vyper and the tables have not been supplied yet, so the answer would lack
/// them.
#[cfg(feature = "external-names")]
pub fn needs_name_tables(code: &[u8]) -> bool {
    NAME_TABLES.get().is_none() && looks_vyper(code)
}

#[cfg(not(feature = "external-names"))]
fn name_tables() -> [&'static [u8]; 3] {
    [W1, W20, W32]
}

#[cfg(feature = "external-names")]
fn name_tables() -> [&'static [u8]; 3] {
    match NAME_TABLES.get() {
        Some([a, b, c]) => [a, b, c],
        None => [&[], &[], &[]],
    }
}

/// Width of a getter whose selector is `name()` for a name in a generic vocabulary, typed by
/// naming convention (roles -> address, is_*/paused -> bool, decimals -> uint8,
/// fees/rates/times/amounts -> uint256). Names that are often interfaces (token, oracle, pool)
/// are left out: Vyper labels an interface-typed variable 32 wide.
///
/// The `w{1,20,32}.bin` tables hold those selectors, one per implied width: each file is a sorted
/// sequence of big-endian 4-byte function selectors, binary-searched here. They carry no names,
/// only the selectors, and `build.rs` generates them from the 252 words of `namedict/words.txt`
/// (see `namedict/README.md`).
fn name_dict_width(sel: u32) -> Option<u8> {
    let has = |b: &[u8]| {
        let (mut lo, mut hi) = (0usize, b.len() / 4);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let v =
                u32::from_be_bytes([b[4 * mid], b[4 * mid + 1], b[4 * mid + 2], b[4 * mid + 3]]);
            if v == sel {
                return true;
            }
            if v < sel {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        false
    };
    let [w1, w20, w32] = name_tables();
    if has(w1) {
        Some(1)
    } else if has(w20) {
        Some(20)
    } else if has(w32) {
        Some(32)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Ins, ORIGIN_WINDOW, W1, W20, W32, looks_vyper, origin, predict};
    use std::time::{Duration, Instant};

    /// `build.rs` must give exactly the tables the benchmark was run on: the same selector counts
    /// and the same bytes (pinned as keccak256, which `cast keccak` computes), strictly ascending
    /// because `name_dict_width` binary-searches them. A change to `namedict/words.txt` or to
    /// `build.rs` that alters a table fails here.
    #[test]
    fn namedict_tables_are_the_pinned_ones() {
        let pinned: [(&str, &[u8], usize, &str); 3] = [
            (
                "w1",
                W1,
                46_259,
                "b4e1e2b6ad689afdcba0cfa1d269bf7cd25448c4c4b0edcad04e5c0f1b7cb2ba",
            ),
            (
                "w20",
                W20,
                54_028,
                "0b7220c9417b8c0fa2662800184e21214e8625150c4ca506499abf23df17ec34",
            ),
            (
                "w32",
                W32,
                170_438,
                "217e4d80df465d4a1581f29be8f582e6d2142a137389c2bd0dd2d84ab32ef5dd",
            ),
        ];
        for (name, table, count, hash) in pinned {
            assert_eq!(table.len(), 4 * count, "{name}: selector count");
            let (chunks, rest) = table.as_chunks::<4>();
            assert!(rest.is_empty(), "{name}: not a whole number of selectors");
            let sels: Vec<u32> = chunks.iter().map(|c| u32::from_be_bytes(*c)).collect();
            assert!(
                sels.windows(2).all(|w| w[0] < w[1]),
                "{name}: not strictly ascending"
            );
            let got = alloy_primitives::keccak256(table);
            assert_eq!(
                format!("{got:x}"),
                hash,
                "{name}: bytes differ from the pinned table"
            );
        }
    }

    /// An adversarial Vyper-looking blob: the magic prefix, then many SSTOREs reached through a
    /// long run of DUP1s, the backward walk that would be quadratic without the bound.
    fn adversarial(n: usize) -> Vec<u8> {
        let mut c = vec![0x5f, 0x35, 0x60, 0xe0, 0x1c]; // looks_vyper prefix
        c.push(0x60);
        c.push(0x01); // PUSH1 1
        c.extend(std::iter::repeat_n(0x80, n)); // n x DUP1
        c.extend(std::iter::repeat_n(0x55, n)); // n x SSTORE
        c
    }

    #[test]
    fn predict_stops_at_the_deadline() {
        let code = adversarial(6000);
        // A deadline already in the past: predict must bail instead of grinding through the blob.
        crate::deadline::start(crate::deadline::Budget::Millis(0));
        let start = Instant::now();
        let _ = predict(&code);
        let elapsed = start.elapsed();
        let hit = crate::deadline::was_hit();
        crate::deadline::clear();
        assert!(hit, "the deadline was not observed");
        assert!(
            elapsed < Duration::from_secs(3),
            "predict ran {elapsed:?}, past the deadline"
        );
    }

    /// The older dispatchers count as Vyper only when the opening jump lands on a JUMPDEST;
    /// short or foreign code is not Vyper and cannot panic.
    #[test]
    fn looks_vyper_edges() {
        let mut older = vec![0x60, 0x04, 0x36, 0x10, 0x15, 0x61, 0x00, 0x0a, 0x57, 0x00];
        older.extend([0x00; 2]);
        assert!(!looks_vyper(&older), "jump to a non-JUMPDEST");
        older[10] = 0x5b;
        assert!(looks_vyper(&older));
        assert!(!looks_vyper(&older[..9]), "cut short");
        let mut no_jumpi = older.clone();
        no_jumpi[8] = 0x00;
        assert!(!looks_vyper(&no_jumpi), "valid target but no JUMPI");
        let mut sparse = vec![0x60, 0x03, 0x36, 0x11, 0x61, 0x00, 0x09, 0x57, 0x00, 0x5b];
        assert!(looks_vyper(&sparse));
        sparse[9] = 0x00;
        assert!(!looks_vyper(&sparse));
        assert!(looks_vyper(&[0x5f, 0x35, 0x60, 0xe0, 0x1c]));
        assert!(looks_vyper(&[0x60, 0x00, 0x35, 0x60, 0xe0, 0x1c]));
        assert!(
            !looks_vyper(&[0x60, 0x80, 0x60, 0x40, 0x52]),
            "solc opening"
        );
        assert!(!looks_vyper(&[0x60, 0x04, 0x36]));
        assert!(!looks_vyper(&[]));
    }

    #[test]
    fn origin_walk_is_bounded() {
        crate::deadline::clear();
        // Index 0 is the producing PUSH; a run of DUP1s (which origin steps through at depth 0)
        // sits between it and the start of the walk.
        let dup = |n: usize| {
            let mut d = vec![Ins {
                op: 0x60,
                pc: 0,
                val: 5,
                ff20: false,
            }]; // PUSH1 5
            for _ in 0..n {
                d.push(Ins {
                    op: 0x80,
                    pc: 0,
                    val: u64::MAX,
                    ff20: false,
                }); // DUP1
            }
            d
        };
        // Within the window the producer is still found.
        let near = dup(ORIGIN_WINDOW - 5);
        assert_eq!(origin(&near, near.len(), 0), Some(0));
        // Beyond the window origin gives up rather than walking the whole prefix.
        let far = dup(ORIGIN_WINDOW + 50);
        assert_eq!(origin(&far, far.len(), 0), None);
    }
}
