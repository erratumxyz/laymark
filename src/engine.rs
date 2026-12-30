//! Storage-layout passes: maps the core analysis's storage records to canonical
//! `(slot, offset, width, kind)` variables with reader and writer selectors, then applies the
//! layout rules (packing, kinds, static reads, whole words, fields, fixed arrays, namespaced
//! storage) and the Vyper reader.

use crate::evm::{
    code_iterator::{CodeOp, iterate_code},
    op,
};
use crate::{arrays, fields, ns_table, storage::StorageDialect, vyper};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Bound;

use crate::deadline::Budget;
use crate::{ContractInfoArgs, Kind, Selector, StorageRecord, Variable, contract_info};
use alloy_primitives::U256;

/// Decodes hex with or without a `0x` prefix.
pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut i = 0;
    while i < b.len() {
        let hi = (b[i] as char).to_digit(16)?;
        let lo = (b[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    Some(out)
}

fn canonical_type(raw: &str) -> (&'static str, u8) {
    let t = raw.trim();
    if t.starts_with("mapping(") {
        return ("map", 32);
    }
    if t.ends_with("[]") {
        return ("dyn_array", 32);
    }
    if t == "bytes" || t == "string" {
        return ("bytes", 32);
    }
    if t == "bool" {
        return ("scalar", 1);
    }
    if t == "address" {
        return ("scalar", 20);
    }
    if let Some(rest) = t.strip_prefix("bytes")
        && let Ok(n) = rest.parse::<u8>()
        && (1..=32).contains(&n)
    {
        return ("scalar", n);
    }
    if let Some(rest) = t.strip_prefix("uint").or_else(|| t.strip_prefix("int")) {
        if rest.is_empty() {
            return ("scalar", 32);
        }
        if let Ok(bits) = rest.parse::<u16>()
            && (8..=256).contains(&bits)
            && bits % 8 == 0
        {
            return ("scalar", (bits / 8) as u8);
        }
    }
    ("scalar", 32)
}

fn push_hex_bytes(bytes: &[u8], out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push_str("0x");
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
}

/// Small values (< 2^16) that appear as a PUSH1..PUSH32 immediate. The labels keep only slots
/// found this way (PUSH0 does not count), and declared slots are always small.
fn push_small_values(code: &[u8]) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut i = 0;
    while i < code.len() {
        let op = code[i];
        if (0x60..=0x7f).contains(&op) {
            let n = (op - 0x5f) as usize;
            let end = (i + 1 + n).min(code.len());
            let imm = &code[i + 1..end];
            // Truncated trailing push: the labeler may zero-pad; ignore it.
            if imm.len() == n {
                let lead = n.saturating_sub(4);
                if imm[..lead].iter().all(|b| *b == 0) {
                    let mut v: u64 = 0;
                    for b in &imm[lead..] {
                        v = (v << 8) | *b as u64;
                    }
                    if v < (1 << 16) {
                        out.insert(v as u32);
                    }
                }
            }
            i += n;
        }
        i += 1;
    }
    out
}

fn slot_small(slot: &[u8; 32]) -> Option<u32> {
    if slot[..30].iter().any(|b| *b != 0) {
        return None;
    }
    Some(((slot[30] as u32) << 8) | slot[31] as u32)
}

struct Pred {
    slot: u32,
    offset: u8,
    width: u8,
    kind: &'static str,
    t: String,
    reads: Vec<Selector>,
    writes: Vec<Selector>,
}

fn build_preds(records: &[StorageRecord]) -> Vec<Pred> {
    let mut preds = Vec::new();
    for rec in records {
        // Compiler layouts never place declared variables at hashed slots, so keep every small slot.
        let slot = match slot_small(&rec.slot) {
            Some(v) => v,
            _ => continue,
        };
        let raw_type = rec.r#type.split('|').next().unwrap_or("");
        let (kind, mut width) = canonical_type(raw_type);
        // evmole reads a packed write's clearing mask not(2^(8w)-1) as bytes(32-w): the
        // variable is the w low bytes.
        if rec.offset == 0
            && let Some(n) = raw_type
                .strip_prefix("bytes")
                .and_then(|r| r.parse::<u8>().ok())
            && (1..32).contains(&n)
        {
            width = 32 - n;
        }
        let (offset, width) = if kind == "scalar" {
            let off = rec.offset.min(31);
            let w = width.min(32 - off).max(1);
            (off, w)
        } else {
            (0, 32)
        };
        preds.push(Pred {
            slot,
            offset,
            width,
            kind,
            t: rec.r#type.clone(),
            reads: rec.reads.clone(),
            writes: rec.writes.clone(),
        });
    }
    preds
}

/// Within one slot, a scalar cannot run into the next scalar's offset: truncate its width.
/// A whole-word `uint256` beside a field at a higher offset is dropped instead.
fn fix_packing(preds: &mut Vec<Pred>) {
    let mut offs: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for p in preds.iter() {
        if p.kind == "scalar" {
            offs.entry(p.slot).or_default().push(p.offset);
        }
    }
    for v in offs.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    // A uint256 fills its slot, so it cannot share it with a field at a higher offset. Such a
    // record is the word the compiler loads to rewrite that field (load, mask, or, store).
    preds.retain(|p| {
        !(p.kind == "scalar"
            && p.offset == 0
            && p.width == 32
            && p.t.starts_with("uint256")
            && offs[&p.slot].last() > Some(&0))
    });
    for p in preds.iter_mut() {
        if p.kind != "scalar" {
            continue;
        }
        if let Some(next) = offs[&p.slot].iter().find(|o| **o > p.offset)
            && p.offset + p.width > *next
        {
            p.width = *next - p.offset;
        }
    }
}

/// Small slots of `wanted` whose string length decode the legacy code before 0.8 holds. solc
/// computes it inline, as `(word & (0x100 * iszero(word & 1) - 1)) / 2`, either where the slot is
/// pushed or at the start of the shared copy routine the code then jumps to with the slot on the
/// stack. `None` when the budget ran out during the scan.
fn inline_string_slots(code: &[u8], wanted: &HashSet<u32>) -> Option<HashSet<u32>> {
    /// Instructions read after the push, and from the routine's first instruction.
    const REACH: usize = 40;
    /// Instructions scanned whatever the budget says, one per byte of the largest deployed
    /// contract (EIP-170): the scan runs after the analysis, which may have used it all.
    const ALWAYS: usize = 24_576;
    let ops: Vec<(usize, op::OpCode, u32)> = iterate_code(code, 0, None)
        .map(|(pc, CodeOp { op, arg, .. })| {
            let value = match arg.len() {
                1..=4 => arg.iter().fold(0, |a, b| (a << 8) | u32::from(*b)),
                _ => u32::MAX,
            };
            (pc, op, value)
        })
        .collect();
    let from = |i: usize| &ops[i.min(ops.len())..(i + REACH).min(ops.len())];
    let scale = |o: &(usize, op::OpCode, u32)| o.1 == op::PUSH2 && o.2 == 0x100;
    // `ISZERO PUSH2 0x100 MUL`, or with the factor pushed first: `PUSH2 0x100 .. ISZERO MUL`.
    let decodes = |w: &[(usize, op::OpCode, u32)]| {
        (0..w.len()).any(|j| {
            w[j].1 == op::ISZERO
                && (w.get(j + 1).is_some_and(scale) && w.get(j + 2).is_some_and(|o| o.1 == op::MUL)
                    || w.get(j + 1).is_some_and(|o| o.1 == op::MUL)
                        && w[j.saturating_sub(4)..j].iter().any(scale))
        })
    };
    let mut found = HashSet::new();
    for (i, &(_, o, slot)) in ops.iter().enumerate() {
        if i >= ALWAYS && crate::deadline::expired() {
            return None;
        }
        if !matches!(o, op::PUSH1 | op::PUSH2) || !wanted.contains(&slot) || found.contains(&slot) {
            continue;
        }
        let here = from(i + 1);
        // `PUSH2 routine JUMP`, the jump into the copy routine.
        let routine = here
            .iter()
            .position(|o| o.1 == op::JUMP)
            .and_then(|j| j.checked_sub(1))
            .filter(|&j| here[j].1 == op::PUSH2)
            .and_then(|j| {
                ops.binary_search_by_key(&(here[j].2 as usize), |o| o.0)
                    .ok()
            });
        if decodes(here) || routine.is_some_and(|r| decodes(from(r))) {
            found.insert(slot);
        }
    }
    Some(found)
}

/// In legacy code a `bytes` record stands only when the code decodes a string length for its
/// slot. Before 0.8 the decode is inline ([`inline_string_slots`]). From 0.8 it is a helper shared
/// by every string, so what shows is that the slot's word gets halved, in code that holds the
/// 0x7f mask of a short length. Without either, the word is a number whose low bit the code tests,
/// and the record becomes a `uint256`.
fn retype_parity_words(preds: &mut [Pred], code: &[u8], halved: &HashSet<[u8; 32]>) {
    let wanted: HashSet<u32> = preds
        .iter()
        .filter(|p| p.kind == "bytes")
        .map(|p| p.slot)
        .collect();
    if wanted.is_empty() {
        return;
    }
    let masks_short_length = iterate_code(code, 0, None)
        .any(|(_, CodeOp { op, arg, .. })| op == op::PUSH1 && arg == [0x7f]);
    let Some(inline) = inline_string_slots(code, &wanted) else {
        return;
    };
    for p in preds.iter_mut() {
        if p.kind == "bytes" && !inline.contains(&p.slot) {
            let mut s = [0u8; 32];
            s[28..].copy_from_slice(&p.slot.to_be_bytes());
            if !(masks_short_length && halved.contains(&s)) {
                p.kind = "scalar";
                p.offset = 0;
                p.width = 32;
            }
        }
    }
}

/// Small slots S whose keccak256(S) is a PUSH32 constant: the data area of a dynamic array or a
/// long byte string at S.
fn hashed_base_slots(code: &[u8]) -> HashSet<u32> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static TABLE: OnceLock<HashMap<[u8; 32], u32>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0u32..1024)
            .map(|s| {
                let mut w = [0u8; 32];
                w[28..].copy_from_slice(&s.to_be_bytes());
                (alloy_primitives::keccak256(w).0, s)
            })
            .collect()
    });
    let mut out = HashSet::new();
    // Any alignment: PUSH32 immediates and the constant optimizer's CODECOPY data area.
    for w in code.windows(32) {
        if let Ok(a) = <[u8; 32]>::try_from(w)
            && let Some(s) = table.get(&a)
        {
            out.insert(*s);
        }
    }
    out
}

/// Kind and width corrections from Solidity's packing rules and hashed-slot constants.
fn fix_kinds(preds: &mut [Pred], hashed: &HashSet<u32>, routed: &HashSet<u32>) {
    use std::collections::HashMap;
    let mut by_slot: HashMap<u32, Vec<(u8, u8, &'static str)>> = HashMap::new();
    for p in preds.iter() {
        by_slot
            .entry(p.slot)
            .or_default()
            .push((p.offset, p.width, p.kind));
    }
    for p in preds.iter_mut() {
        if p.kind != "scalar" || by_slot[&p.slot].len() != 1 {
            continue;
        }
        // A lone full word whose keccak is a constant is a dynamic array's length word.
        if p.offset == 0 && p.width == 32 && hashed.contains(&p.slot) {
            p.kind = "dyn_array";
            continue;
        }
        if p.offset != 0 || p.width >= 32 {
            continue;
        }
        // A lone small scalar followed by a small scalar that would have packed after it, or
        // preceded by a slot with room for it, is really a full word masked in code.
        let w = p.width;
        let next_fits = w != 1 && w != 20 && {
            let firsts: Vec<_> = by_slot
                .get(&(p.slot + 1))
                .map(|v| v.iter().filter(|q| q.0 == 0).collect())
                .unwrap_or_default();
            !firsts.is_empty() && firsts.iter().all(|q| q.2 == "scalar" && q.1 <= 32 - w)
        };
        let prev_room = w != 20
            && p.slot > 0
            && by_slot.get(&(p.slot - 1)).is_some_and(|v| {
                v.iter().all(|q| q.2 == "scalar")
                    && 32 - v.iter().map(|q| q.0 + q.1).max().unwrap_or(32) >= w
            });
        // Only when the slot is written read-modify-write (key reaches SSTORE through DUP/SWAP):
        // a narrow scalar at a slot never stored that way is as evmole typed it.
        let mode: u8 = 2;
        let ok = match mode {
            1 => !routed.contains(&p.slot),
            2 => routed.contains(&p.slot),
            _ => true,
        };
        if (next_fits || prev_room) && ok {
            p.width = 32;
        }
    }
}

/// Reads a PUSH at `i`: (immediate as u64 if it fits, index after the push).
fn read_push(code: &[u8], i: usize) -> Option<(u64, usize)> {
    let op = *code.get(i)?;
    if !(0x60..=0x7f).contains(&op) {
        return None;
    }
    let n = (op - 0x5f) as usize;
    let imm = code.get(i + 1..i + 1 + n)?;
    let lead = n.saturating_sub(8);
    if imm[..lead].iter().any(|b| *b != 0) {
        return Some((u64::MAX, i + 1 + n));
    }
    let mut v: u64 = 0;
    for b in &imm[lead..] {
        v = (v << 8) | *b as u64;
    }
    Some((v, i + 1 + n))
}

/// Width in bytes of a low mask 2^(8w)-1 given as a PUSH immediate.
fn push_mask_width(code: &[u8], i: usize) -> Option<(u8, usize)> {
    let op = *code.get(i)?;
    if !(0x60..=0x7f).contains(&op) {
        return None;
    }
    let n = (op - 0x5f) as usize;
    let imm = code.get(i + 1..i + 1 + n)?;
    let nz: Vec<u8> = imm.iter().copied().skip_while(|b| *b == 0).collect();
    if nz.is_empty() || nz.iter().any(|b| *b != 0xff) {
        return None;
    }
    Some((nz.len() as u8, i + 1 + n))
}

/// Old solc's packed read: PUSH S, PUSH O, SWAP1, SLOAD, SWAP1, PUSH2 0x0100, EXP, SWAP1, DIV,
/// PUSH mask, AND. It names (S, O, width) exactly.
fn static_packed_reads(code: &[u8]) -> Vec<(u32, u8, u8)> {
    const MID: [u8; 8] = [0x90, 0x54, 0x90, 0x61, 0x01, 0x00, 0x0a, 0x90];
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        let op = code[i];
        if (0x60..=0x7f).contains(&op) {
            if let Some((slot, j)) = read_push(code, i)
                && slot < (1 << 16)
                && let Some((off, k)) = read_push(code, j)
                && off <= 31
                && code.get(k..k + 8) == Some(&MID)
                && code.get(k + 8) == Some(&0x04)
                && let Some((w, m)) = push_mask_width(code, k + 9)
                && code.get(m) == Some(&0x16)
                && (off as u8) + w <= 32
            {
                out.push((slot as u32, off as u8, w));
            }
            i += (op - 0x5f) as usize;
        }
        i += 1;
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Statically certain packed reads replace whatever overlaps them at their slot.
fn apply_static_reads(preds: &mut Vec<Pred>, reads: &[(u32, u8, u8)], pushes: &HashSet<u32>) {
    for &(slot, off, w) in reads {
        if !pushes.contains(&slot) {
            continue;
        }
        if preds
            .iter()
            .any(|p| p.slot == slot && p.kind == "scalar" && p.offset == off && p.width == w)
        {
            continue;
        }
        preds.retain(|p| {
            !(p.slot == slot
                && (p.kind != "scalar" || (p.offset < off + w && off < p.offset + p.width)))
        });
        preds.push(Pred {
            slot,
            offset: off,
            width: w,
            kind: "scalar",
            t: "static".to_string(),
            reads: vec![],
            writes: vec![],
        });
    }
}

/// A field at a byte offset is read as `(word >> 8 * offset) & mask`, with the mask sized to its
/// type. Later casts only narrow it, so the widest mask read at an offset is a lower bound on the
/// width of the field there, unless it would run into the next field.
fn widen_to_reads(preds: &mut [Pred], reads: &[(u32, u8, u8)]) {
    let mut widest: HashMap<(u32, u8), u8> = HashMap::new();
    for &(slot, off, w) in reads {
        let e = widest.entry((slot, off)).or_default();
        *e = w.max(*e);
    }
    let starts: BTreeSet<(u32, u8)> = preds
        .iter()
        .filter(|p| p.kind == "scalar")
        .map(|p| (p.slot, p.offset))
        .collect();
    for p in preds.iter_mut() {
        if p.kind == "scalar"
            && p.offset > 0
            && let Some(&w) = widest.get(&(p.slot, p.offset))
            && w > p.width
            && starts
                .range((p.slot, p.offset + 1)..(p.slot, p.offset + w))
                .next()
                .is_none()
        {
            p.width = w;
        }
    }
}

/// Shifted static reads (fields.rs) at a slot the analysis already holds: a field there is widened
/// to the mask it is read with, and bytes no prediction covers become a field (the top or trailing
/// fields of packed words evmole leaves out).
fn add_shifted_fields(preds: &mut Vec<Pred>, reads: &[(u32, u8, u8)]) {
    widen_to_reads(preds, reads);
    for &(slot, off, w) in reads {
        if !preds.iter().any(|p| p.slot == slot) {
            continue;
        }
        if preds.iter().any(|p| {
            p.slot == slot
                && (p.kind != "scalar" || (p.offset < off + w && off < p.offset + p.width))
        }) {
            continue;
        }
        preds.push(Pred {
            slot,
            offset: off,
            width: w,
            kind: "scalar",
            t: "field".to_string(),
            reads: vec![],
            writes: vec![],
        });
    }
}

/// Fixed-size arrays (arrays.rs): the labels list every element. Packed (per > 1) elements are
/// floor(32/per) bytes wide; one-per-slot elements take the kind (bytes / map / dyn_array) or
/// offset-0 width the analysis found inside the array's range, else uint256. Whatever the
/// analysis predicted inside the range is replaced.
fn expand_fixed_arrays(preds: &mut Vec<Pred>, arrays: &[(u32, u32, u32)]) {
    // Expansion runs after the analysis deadline, so crafted input (many arrays, or a huge
    // element count) must not spend unbounded time here. Both caps sit far above any real
    // contract's arrays and are checked between arrays, so a real contract's output is
    // independent of them; only pathological inputs are bounded.
    const MAX_ARRAYS: usize = 4096;
    const MAX_EXPANDED: usize = 1 << 17;
    let mut expanded = 0usize;
    for &(base, n, per) in arrays.iter().take(MAX_ARRAYS) {
        if expanded >= MAX_EXPANDED {
            break;
        }
        let slots = n.div_ceil(per);
        let end = base as u64 + slots as u64;
        if end > (1 << 16) {
            continue;
        }
        let inr = |p: &Pred| (p.slot as u64) >= base as u64 && (p.slot as u64) < end;
        let (kind, w) = if per > 1 {
            ("scalar", (32 / per) as u8)
        } else {
            let mut kinds: std::collections::HashMap<&'static str, usize> = Default::default();
            let mut widths: std::collections::HashMap<u8, usize> = Default::default();
            for p in preds.iter().filter(|p| inr(p)) {
                if p.kind != "scalar" {
                    *kinds.entry(p.kind).or_default() += 1;
                } else if p.offset == 0 {
                    *widths.entry(p.width).or_default() += 1;
                }
            }
            if let Some((k, _)) = kinds.iter().max_by_key(|(k, c)| (**c, **k)) {
                (*k, 32)
            } else {
                (
                    "scalar",
                    widths
                        .iter()
                        .max_by_key(|(w, c)| (**c, **w))
                        .map(|(w, _)| *w)
                        .unwrap_or(32),
                )
            }
        };
        // One-slot struct elements: the most common multi-field scalar shape in the range.
        let mut packed: Option<Vec<(u8, u8)>> = None;
        if per == 1 && kind == "scalar" {
            // One pass over the in-range scalar preds, grouped by slot, instead of scanning all
            // preds once per slot: the shape counts are the same, the cost is linear in preds.
            let mut per_slot: std::collections::HashMap<u32, Vec<(u8, u8)>> = Default::default();
            for p in preds.iter().filter(|p| inr(p) && p.kind == "scalar") {
                per_slot
                    .entry(p.slot)
                    .or_default()
                    .push((p.offset, p.width));
            }
            let mut shapes: std::collections::HashMap<Vec<(u8, u8)>, usize> = Default::default();
            for (_s, mut f) in per_slot {
                f.sort_unstable();
                if f.len() > 1 {
                    *shapes.entry(f).or_default() += 1;
                }
            }
            packed = shapes
                .into_iter()
                .max_by(|a, b| (a.1, &b.0).cmp(&(b.1, &a.0)))
                .map(|(f, _)| f);
        }
        preds.retain(|p| !inr(p));
        if let Some(f) = packed {
            for k in 0..n {
                for &(off, w) in &f {
                    preds.push(Pred {
                        slot: base + k,
                        offset: off,
                        width: w,
                        kind: "scalar",
                        t: "array".to_string(),
                        reads: vec![],
                        writes: vec![],
                    });
                }
            }
            expanded += (n as usize) * f.len();
            continue;
        }
        for k in 0..n {
            preds.push(Pred {
                slot: base + k / per,
                offset: if per > 1 {
                    ((k % per) * (32 / per)) as u8
                } else {
                    0
                },
                width: w,
                kind,
                t: "array".to_string(),
                reads: vec![],
                writes: vec![],
            });
        }
        expanded += n as usize;
    }
}

/// Struct arrays `S[n]` (stride slots each): the labels list every member of every element.
/// Element 0's shape is what the analysis found in [base, base+stride), word scalars in the
/// slots it left empty; elements 1..n repeat it.
fn expand_struct_arrays(preds: &mut Vec<Pred>, arrays: &[(u32, u32, u32)]) {
    // Same bound as fixed arrays: a crafted input with many struct arrays or a huge element
    // count cannot spend unbounded time. Checked between arrays, so real output is unaffected.
    const MAX_ARRAYS: usize = 4096;
    const MAX_EXPANDED: usize = 1 << 17;
    let mut expanded = 0usize;
    for &(base, n, stride) in arrays.iter().take(MAX_ARRAYS) {
        if expanded >= MAX_EXPANDED {
            break;
        }
        let end = base as u64 + n as u64 * stride as u64;
        if end > (1 << 16) {
            continue;
        }
        // Group the in-range preds by slot in one pass, then read the template in slot order.
        let mut by_slot: std::collections::HashMap<u32, Vec<(u8, u8, &'static str)>> =
            Default::default();
        for p in preds
            .iter()
            .filter(|p| (p.slot as u64) >= base as u64 && (p.slot as u64) < end)
        {
            by_slot
                .entry(p.slot)
                .or_default()
                .push((p.offset, p.width, p.kind));
        }
        let mut tmpl: Vec<(u32, u8, u8, &'static str)> = Vec::new();
        for j in 0..stride {
            match by_slot.get(&(base + j)) {
                Some(here) if !here.is_empty() => {
                    for &(off, w, kind) in here {
                        tmpl.push((j, off, w, kind));
                    }
                }
                _ => tmpl.push((j, 0, 32, "scalar")),
            }
        }
        preds.retain(|p| !((p.slot as u64) >= base as u64 && (p.slot as u64) < end));
        expanded += (n as usize) * tmpl.len();
        for e in 0..n {
            for &(j, off, w, kind) in &tmpl {
                preds.push(Pred {
                    slot: base + e * stride + j,
                    offset: off,
                    width: w,
                    kind,
                    t: "sarray".to_string(),
                    reads: vec![],
                    writes: vec![],
                });
            }
        }
    }
}

/// `sload(S) & (2^(8w)-1)` at a slot the analysis holds, bytes 0..w free there: the low field
/// evmole left out. Not when a predicted field fills [w, 32): then the mask is that top field's
/// write keep-mask.
fn add_low_fields(preds: &mut Vec<Pred>, reads: &[(u32, u8, u8)]) {
    for &(slot, _, w) in reads {
        let here: Vec<(u8, u8, &str)> = preds
            .iter()
            .filter(|p| p.slot == slot)
            .map(|p| (p.offset, p.width, p.kind))
            .collect();
        if here.is_empty()
            || here
                .iter()
                .any(|(o, pw, k)| *k != "scalar" || *o < w || (*o == w && o + pw == 32))
        {
            continue;
        }
        preds.push(Pred {
            slot,
            offset: 0,
            width: w,
            kind: "scalar",
            t: "lowfield".to_string(),
            reads: vec![],
            writes: vec![],
        });
    }
}

/// Legacy dispatchers open `PUSH1 0x80|0x60 PUSH1 0x40 MSTORE` then `CALLVALUE DUP1 ISZERO`,
/// `PUSH1 4 CALLDATASIZE LT PUSH`, `CALLDATASIZE ISZERO` or `CALLDATASIZE PUSH1 d JUMPI`
/// (a reliable marker of the legacy pipeline).
fn looks_legacy(code: &[u8]) -> bool {
    if code.len() < 10
        || !(code[0] == 0x60 && (code[1] == 0x80 || code[1] == 0x60))
        || code[2..5] != [0x60, 0x40, 0x52]
    {
        return false;
    }
    let t = &code[5..];
    t.starts_with(&[0x34, 0x80, 0x15])
        || t.starts_with(&[0x60, 0x04, 0x36, 0x10]) && (0x60..=0x63).contains(&t[4])
        || t.starts_with(&[0x36, 0x15])
        || t[0] == 0x36 && t[1] == 0x60 && t[3] == 0x57
}

/// via-IR dispatchers open with `PUSH1 4 CALLDATASIZE LT ISZERO` (or keep calldata size on the
/// stack); legacy opens with `CALLVALUE DUP1 ISZERO` or `PUSH1 4 CALLDATASIZE LT PUSH2`.
fn looks_via_ir(code: &[u8]) -> bool {
    let head = &code[..code.len().min(20)];
    let has = |pat: &[u8]| head.windows(pat.len()).any(|w| w == pat);
    has(&[0x60, 0x04, 0x36, 0x10, 0x15])
        || has(&[0x60, 0x04, 0x80, 0x36])
        || has(&[0x60, 0x04, 0x91, 0x82])
        || has(&[0x60, 0x80, 0x60, 0x40, 0x81, 0x81, 0x52, 0x60])
}

/// Slots written whole by a direct `PUSH S; SSTORE` and never touched by the legacy packed-access
/// idiom (`PUSH S; PUSH1 o; SWAP1; SLOAD` or `PUSH S; PUSH1 o; PUSH2 0x100`). In legacy code a
/// sub-word variable is written by read-modify-write with the slot DUPed, so such a slot holds a
/// full-word variable (often a manually bit-packed uint256 or a struct).
fn whole_word_slots(code: &[u8]) -> (HashSet<u32>, HashSet<u32>) {
    let mut ops: Vec<(u8, u32)> = Vec::new();
    let mut i = 0;
    while i < code.len() {
        let op = code[i];
        let mut v = u32::MAX;
        if (0x60..=0x7f).contains(&op) {
            let n = (op - 0x5f) as usize;
            if op <= 0x61 && i + 1 + n <= code.len() {
                v = code[i + 1..i + 1 + n]
                    .iter()
                    .fold(0u32, |a, b| (a << 8) | *b as u32);
            }
            i += n;
        }
        ops.push((op, v));
        i += 1;
    }
    let mut direct = HashSet::new();
    let mut routed = HashSet::new();
    let mut packed = HashSet::new();
    for j in 0..ops.len() {
        let (op, v) = ops[j];
        if !(op == 0x60 || op == 0x61) || v == u32::MAX {
            continue;
        }
        let nx = |k: usize| ops.get(j + k).map(|o| o.0);
        if nx(1) == Some(0x55) {
            direct.insert(v);
        } else if reaches_sstore_key(&ops, j) {
            routed.insert(v);
        }
        if nx(1) == Some(0x60)
            && (nx(2) == Some(0x90) && nx(3) == Some(0x54)
                || nx(2) == Some(0x61) && ops.get(j + 2).map(|o| o.1) == Some(0x100))
        {
            packed.insert(v);
        }
    }
    direct.retain(|s| !packed.contains(s));
    routed.retain(|s| !packed.contains(s) && !direct.contains(s));
    (direct, routed)
}

/// The value pushed at `ops[j]` moves only through DUP/SWAP and becomes SSTORE's key.
fn reaches_sstore_key(ops: &[(u8, u32)], j: usize) -> bool {
    // Stack model: true marks the pushed slot; unknown entries below are false.
    let mut st: Vec<bool> = vec![true];
    for k in j + 1..(j + 8).min(ops.len()) {
        let o = ops[k].0;
        if (0x80..=0x8f).contains(&o) {
            let n = (o - 0x7f) as usize;
            let v = if st.len() >= n {
                st[st.len() - n]
            } else {
                false
            };
            st.push(v);
        } else if (0x90..=0x9f).contains(&o) {
            let n = (o - 0x8f) as usize;
            while st.len() < n + 1 {
                st.insert(0, false);
            }
            let l = st.len();
            st.swap(l - 1, l - 1 - n);
        } else if o == 0x55 {
            return k > j + 1 && st.last() == Some(&true);
        } else {
            return false;
        }
    }
    false
}

fn widen_whole_words(preds: &mut Vec<Pred>, (direct, routed): &(HashSet<u32>, HashSet<u32>)) {
    for s in direct.iter().chain(routed.iter()) {
        let is_routed = routed.contains(s);
        let idx: Vec<usize> = (0..preds.len()).filter(|&i| preds[i].slot == *s).collect();
        if idx.len() == 1 && !is_routed {
            let p = &mut preds[idx[0]];
            if p.kind == "scalar" && p.width < 32 && p.width != 20 {
                p.offset = 0;
                p.width = 32;
                p.t = format!("whole({})", p.t);
            }
        } else if is_routed && idx.len() >= 3 && idx.iter().all(|&i| preds[i].kind == "scalar") {
            // A routed write beside three fields: the slot is one word whose bits the code
            // unpacks by hand.
            let keep = idx[0];
            preds[keep].offset = 0;
            preds[keep].width = 32;
            preds[keep].t = "whole(split)".to_string();
            let drop: HashSet<usize> = idx[1..].iter().copied().collect();
            let mut i = 0;
            preds.retain(|_| {
                let k = !drop.contains(&i);
                i += 1;
                k
            });
        }
    }
}

/// Constants that are hashed storage locations but never a declared variable in the labels
/// (EIP-1967 implementation / admin / beacon / rollback slots).
const NOT_NAMESPACE: &[&str] = &[
    "360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc",
    "b53127684a568b3173ae13b9f8a6016e243e63b6e8ee1178d6a717850b5d6103",
    "a3f0ad74e5423aebfd80d3ef4346578335a9a72aeaee59ff6cb3582b35133d50",
    "4910fdfa16fed3260ed0e7147f7cc6da11a60208b5b9406d12a635614ffd9143",
];

/// keccak256(S) for small slots S, sorted: array data areas and their folded element constants.
fn small_keccaks() -> &'static Vec<U256> {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<U256>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut v: Vec<U256> = (0u32..4096)
            .map(|s| {
                let mut w = [0u8; 32];
                w[28..].copy_from_slice(&s.to_be_bytes());
                U256::from_be_bytes(alloy_primitives::keccak256(w).0)
            })
            .collect();
        v.sort();
        v
    })
}

fn near_small_keccak(h: U256) -> bool {
    let t = small_keccaks();
    let j = t.partition_point(|k| *k <= h);
    j > 0 && h - t[j - 1] < U256::from(256u64)
}

/// 20..32-byte constants of the code: PUSH20..PUSH32 immediates, and 32-byte words the
/// ConstantOptimiser stores after the code and loads with `PUSH1 0x20 PUSH2 off DUPn CODECOPY`.
fn big_constants(code: &[u8]) -> Vec<U256> {
    let mut out: Vec<U256> = Vec::new();
    // (pc, op, immediate) of the last three instructions
    let mut prev: [(u8, usize, usize); 3] = [(0, 0, 0); 3];
    let mut i = 0;
    while i < code.len() {
        let op = code[i];
        let n = if (0x60..=0x7f).contains(&op) {
            (op - 0x5f) as usize
        } else {
            0
        };
        let mut imm = 0usize;
        if n > 0 && i + 1 + n <= code.len() {
            let im = &code[i + 1..i + 1 + n];
            let dense = n >= 20
                || (im.iter().filter(|b| **b != 0).count() + 1 >= n
                    && im.iter().any(|b| *b != 0xff));
            if n >= 8 && dense {
                let mut w = [0u8; 32];
                w[32 - n..].copy_from_slice(&code[i + 1..i + 1 + n]);
                let v = U256::from_be_bytes(w);
                if !out.contains(&v) {
                    out.push(v);
                }
            } else if n <= 3 {
                for k in 0..n {
                    imm = (imm << 8) | code[i + 1 + k] as usize;
                }
            }
        }
        if op == 0x39 {
            let (op_a, _, imm_a) = prev[0];
            let (op_b, _, imm_b) = prev[1];
            if op_a == 0x60
                && imm_a == 32
                && (op_b == 0x61 || op_b == 0x62)
                && imm_b + 32 <= code.len()
            {
                let mut w = [0u8; 32];
                w.copy_from_slice(&code[imm_b..imm_b + 32]);
                let v = U256::from_be_bytes(w);
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        prev = [prev[1], prev[2], (op, i, imm)];
        i += n + 1;
    }
    out
}

/// Namespace bases: big constants >= 2^64 that are not near keccak(small slot) (array data
/// areas) and not EIP-1967 slots.
fn namespace_bases(consts: &[U256]) -> Vec<U256> {
    use std::sync::OnceLock;
    static NOTNS: OnceLock<Vec<U256>> = OnceLock::new();
    let notns = NOTNS.get_or_init(|| {
        NOT_NAMESPACE
            .iter()
            .map(|h| U256::from_str_radix(h, 16).unwrap())
            .collect()
    });
    consts
        .iter()
        .copied()
        .filter(|v| *v >= U256::from(1u128 << 64) && !near_small_keccak(*v) && !notns.contains(v))
        .collect()
}

/// 32-byte constants that the analysis reads as hashed storage slots but that are not declared
/// variables, one per line with a comment saying what each is. See `false_positive_slots.txt`.
fn listed_false_positives() -> &'static Vec<U256> {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<U256>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("false_positive_slots.txt")
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .map(|l| U256::from_str_radix(l, 16).expect("false_positive_slots.txt: bad hex"))
            .collect()
    })
}

/// `keccak256(abi.encode(key, slot))` for keys 0 to 3 and slots 0 to 255, and the word after each.
/// That is where Solidity keeps `m[key]` of a mapping declared at `slot` when the key is a constant,
/// and the second word of a value that spans two. The analysis reports the mapping at `slot`; the
/// element is not a variable of its own.
fn constant_key_elements() -> &'static HashSet<U256> {
    use std::sync::OnceLock;
    static SET: OnceLock<HashSet<U256>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = HashSet::new();
        for key in 0u8..4 {
            for slot in 0u8..=255 {
                let mut w = [0u8; 64];
                w[31] = key;
                w[63] = slot;
                let h = U256::from_be_bytes(alloy_primitives::keccak256(w).0);
                set.insert(h);
                set.insert(h + U256::from(1u8));
            }
        }
        set
    })
}

/// Slots that are not declared variables: library and proxy constants, array data areas.
///
/// Rules cover the shapes that recur, and `false_positive_slots.txt` lists the hash-like constants
/// no rule describes (see [`junk_slot`]):
/// * a small value: declared variables sit below 2^64;
/// * a 4-byte seed packed under address(1), `2^96 | seed` (Solady's `_BALANCE_SLOT_SEED`,
///   `_ROLE_SLOT_SEED`, ...);
/// * a negative constant, a value with its top 4 bytes all 0xff (Solady's `_OWNER_SLOT`, `type(uint256).max`);
/// * a packed flag word, `0x20` followed by 8 zero bytes;
/// * the four EIP-1967 slots;
/// * a constant-key mapping element (see [`constant_key_elements`]);
/// * anything within 2^32 of keccak256(i) for i < 256: array data areas, and the constants
///   via-IR folds from them (`keccak256(i) - 1 + length` is how it reaches the last element).
fn junk_by_rule(slot: &[u8; 32]) -> bool {
    use std::sync::OnceLock;
    static HASHES: OnceLock<Vec<U256>> = OnceLock::new();
    let hashes = HASHES.get_or_init(|| {
        (0..256u32)
            .map(|i| {
                let mut w = [0u8; 32];
                w[28..].copy_from_slice(&i.to_be_bytes());
                U256::from_be_bytes(alloy_primitives::keccak256(w).0)
            })
            .collect()
    });
    if slot[..24].iter().all(|b| *b == 0) {
        return true;
    }
    if slot[..19].iter().all(|b| *b == 0) && slot[19] == 1 && slot[20..28].iter().all(|b| *b == 0) {
        return true;
    }
    let hex: String = slot.iter().map(|b| format!("{:02x}", b)).collect();
    let junk = slot[..4].iter().all(|b| *b == 0xff)
        || (slot[0] == 0x20 && slot[1..9].iter().all(|b| *b == 0));
    let a = U256::from_be_bytes(*slot);
    junk || NOT_NAMESPACE.contains(&hex.as_str())
        || constant_key_elements().contains(&a)
        || hashes
            .iter()
            .any(|h| a.abs_diff(*h) < U256::from(1u64 << 32))
}

/// Slots that recur as false positives: [`junk_by_rule`], or one of the listed constants.
fn junk_slot(slot: &[u8; 32]) -> bool {
    junk_by_rule(slot) || listed_false_positives().contains(&U256::from_be_bytes(*slot))
}

const INITIALIZABLE_NS: &str = "f0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a00";

/// evmole records at hashed slots (ERC-7201 / Diamond namespaces), filtered:
/// * never: junk slots (array data areas, proxy slots, recurring false positives, < 2^64);
/// * upgradeable contract (OZ Initializable namespace constant present): keep the rest;
/// * legacy-compiled: keep unless a lone exact-constant scalar of width 20/32 (an unstructured
///   StorageSlot value, not a declared variable);
/// * via-IR: keep only slots within 64 above a namespace base that share their 256-slot block
///   with another candidate.
///
/// Then add the whole struct of every known recurring namespace whose base region is referenced.
/// Table groups one of whose field slots appears in the code at any byte alignment (PUSH32
/// immediates, the constant optimizer's data area, or words the CODECOPY scan misses).
fn ns_raw_hits(code: &[u8]) -> Vec<bool> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static BY: OnceLock<HashMap<[u8; 32], Vec<usize>>> = OnceLock::new();
    let by = BY.get_or_init(|| {
        let mut by: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        for (g, (base_hex, fields)) in ns_table::NS_TABLE.iter().enumerate() {
            let base = U256::from_str_radix(base_hex, 16).unwrap();
            for f in fields.iter() {
                let w = (base + U256::from(f.0 as u64)).to_be_bytes::<32>();
                // Only hash-like words: a sparse word (2^128, short custom bases) matches by chance.
                if w.iter().filter(|b| **b != 0).count() < 20 {
                    continue;
                }
                let e = by.entry(w).or_default();
                if !e.contains(&g) {
                    e.push(g);
                }
            }
        }
        by
    });
    let mut hits = vec![false; ns_table::NS_TABLE.len()];
    for w in code.windows(32) {
        if let Ok(a) = <[u8; 32]>::try_from(w)
            && let Some(gs) = by.get(&a)
        {
            for &g in gs {
                hits[g] = true;
            }
        }
    }
    hits
}

/// A hashed slot within 16 above keccak(key . M), M a mapping base the analysis found and key a
/// pushed constant (or 0/1), is a mapping entry at a constant key (folded by the optimizer),
/// not a namespaced variable.
fn drop_map_elements(
    out: &mut Vec<([u8; 32], u8, u8, &'static str)>,
    records: &[StorageRecord],
    code: &[u8],
) {
    let mut maps: Vec<[u8; 32]> = Vec::new();
    for rec in records {
        let raw_type = rec.r#type.split('|').next().unwrap_or("");
        if canonical_type(raw_type).0 == "map" && !maps.contains(&rec.slot) {
            maps.push(rec.slot);
        }
    }
    for (s, _, _, k) in out.iter() {
        if *k == "map" && !maps.contains(s) {
            maps.push(*s);
        }
    }
    let mut keys: Vec<[u8; 32]> = vec![[0u8; 32], {
        let mut w = [0u8; 32];
        w[31] = 1;
        w
    }];
    let mut seen_keys: HashSet<[u8; 32]> = keys.iter().copied().collect();
    // The cap bounds the work on code made of constants. Compiled contracts push far fewer
    // distinct ones, seldom above 2,000, and the key of a folded element can sit anywhere among
    // them.
    let mut i = 0;
    while i < code.len() && keys.len() < 5000 {
        let op = code[i];
        if (0x60..=0x7f).contains(&op) {
            let n = (op - 0x5f) as usize;
            if i + 1 + n <= code.len() {
                let mut w = [0u8; 32];
                w[32 - n..].copy_from_slice(&code[i + 1..i + 1 + n]);
                if seen_keys.insert(w) {
                    keys.push(w);
                }
            }
            i += n;
        }
        i += 1;
    }
    let cands: BTreeSet<U256> = out.iter().map(|o| U256::from_be_bytes(o.0)).collect();
    let mut bad: BTreeSet<U256> = BTreeSet::new();
    let mut buf = [0u8; 64];
    let span = U256::from(16u64);
    // The analysis may have used the whole budget, and such a contract has the most slots to
    // remove, so the first hashes always run, and each one after them costs a step. Keys are the
    // outer loop: if the budget stops the pass, every mapping has still been tried against the
    // first constants.
    const ALWAYS: usize = 1 << 16;
    let mut hashed = 0usize;
    'keys: for k in &keys {
        buf[..32].copy_from_slice(k);
        for m in &maps {
            hashed += 1;
            if hashed > ALWAYS && crate::deadline::expired() {
                break 'keys;
            }
            buf[32..].copy_from_slice(m);
            let h = U256::from_be_bytes(alloy_primitives::keccak256(buf).0);
            bad.extend(cands.range(h..h.saturating_add(span)));
        }
    }
    // Array / long-bytes data areas: within 2^16 above keccak(S) for any slot S the analysis saw
    // (these recur as false positives and never hold a true slot).
    {
        let mut seen: Vec<[u8; 32]> = records.iter().map(|r| r.slot).collect();
        seen.extend(out.iter().map(|o| o.0));
        seen.sort();
        seen.dedup();
        let dspan = U256::from(1u64 << 16);
        for sl in &seen {
            let h = U256::from_be_bytes(alloy_primitives::keccak256(sl).0);
            bad.extend(cands.range(h..h.saturating_add(dspan)));
        }
    }
    if !bad.is_empty() {
        out.retain(|o| !bad.contains(&U256::from_be_bytes(o.0)));
    }
}

/// One field of a [`ns_table`] layout: slot offset, byte offset, width, kind.
type NsField<'a> = (u16, u8, u8, &'a str);

/// The number of slots a layout covers.
fn span(fields: &[NsField]) -> U256 {
    U256::from(fields.iter().map(|f| u64::from(f.0) + 1).max().unwrap_or(1))
}

fn table_kind(kind: &str) -> &'static str {
    match kind {
        "map" => "map",
        "dyn_array" => "dyn_array",
        "bytes" => "bytes",
        _ => "scalar",
    }
}

/// How many records (slot offset, byte offset, kind) a layout explains, less those it
/// contradicts. A scalar read from byte 0 of a dynamic field's slot is its length and counts for
/// neither.
fn layout_fit(fields: &[NsField], records: &[(U256, u8, &str)]) -> i64 {
    records
        .iter()
        .map(|&(at, offset, kind)| {
            let mut here = fields.iter().filter(|f| U256::from(f.0) == at);
            if here
                .clone()
                .any(|f| table_kind(f.3) == kind && (kind != "scalar" || f.1 == offset))
            {
                1
            } else if kind == "scalar"
                && offset == 0
                && here.any(|f| matches!(f.3, "dyn_array" | "bytes"))
            {
                0
            } else {
                -1
            }
        })
        .sum()
}

/// Fields of one slot never overlap: a scalar ends where the next one starts.
fn truncate_overlaps(out: &mut Vec<([u8; 32], u8, u8, &'static str)>) {
    let starts: BTreeSet<([u8; 32], u8)> = out
        .iter()
        .filter(|o| o.3 == "scalar")
        .map(|o| (o.0, o.1))
        .collect();
    for o in out.iter_mut().filter(|o| o.3 == "scalar") {
        let after = (Bound::Excluded((o.0, o.1)), Bound::Unbounded);
        if let Some(&(slot, next)) = starts.range(after).next()
            && slot == o.0
            && next - o.1 < o.2
        {
            o.2 = next - o.1;
        }
    }
    out.sort_unstable();
    out.dedup();
}

fn high_preds(records: &[StorageRecord], code: &[u8]) -> Vec<([u8; 32], u8, u8, &'static str)> {
    let consts = big_constants(code);
    let bases = namespace_bases(&consts);
    let up = consts.contains(&U256::from_str_radix(INITIALIZABLE_NS, 16).unwrap());
    let viair = looks_via_ir(code);
    let mut cands: Vec<([u8; 32], u8, u8, &'static str)> = Vec::new();
    for rec in records {
        if slot_small(&rec.slot).is_some() {
            continue;
        }
        let raw_type = rec.r#type.split('|').next().unwrap_or("");
        let (kind, mut width) = canonical_type(raw_type);
        if rec.offset == 0
            && let Some(n) = raw_type
                .strip_prefix("bytes")
                .and_then(|r| r.parse::<u8>().ok())
            && (1..32).contains(&n)
        {
            width = 32 - n;
        }
        let (offset, width) = if kind == "scalar" {
            let off = rec.offset.min(31);
            (off, width.min(32 - off).max(1))
        } else {
            (0, 32)
        };
        let item = (rec.slot, offset, width, kind);
        if !cands.contains(&item) {
            cands.push(item);
        }
    }
    let mut slots: Vec<[u8; 32]> = cands.iter().map(|c| c.0).collect();
    slots.sort();
    slots.dedup();
    let mut out: Vec<([u8; 32], u8, u8, &'static str)> = Vec::new();
    for c in &cands {
        let (slot, _, width, kind) = *c;
        if junk_slot(&slot) {
            continue;
        }
        let h = U256::from_be_bytes(slot);
        let near = bases.iter().any(|b| h >= *b && h - *b < U256::from(64u64));
        let exact = consts.contains(&h);
        let grp = slots.iter().filter(|t| t[..31] == slot[..31]).count();
        let single = exact && grp == 1 && kind == "scalar" && (width == 20 || width == 32);
        let keep = up || (!viair && !single) || (viair && grp > 1 && near);
        if keep {
            out.push(*c);
        }
    }
    if !out.is_empty() {
        drop_map_elements(&mut out, records, code);
    }
    let raw_hits = ns_raw_hits(code);
    let mut first = 0;
    // Entries that share a base are alternative layouts of one struct.
    for layouts in ns_table::NS_TABLE.chunk_by(|a, b| a.0 == b.0) {
        let hits = &raw_hits[first..first + layouts.len()];
        first += layouts.len();
        let base = U256::from_str_radix(layouts[0].0, 16).unwrap();
        let in_span = |h: U256, fields: &[NsField]| h >= base && h - base < span(fields);
        let referenced = hits
            .iter()
            .zip(layouts)
            .any(|(hit, (_, fields))| *hit || bases.iter().any(|c| in_span(*c, fields)));
        if !referenced {
            continue;
        }
        // The layout that fits the analysis's records best; the first listed wins a tie.
        let mut fields = layouts[0].1;
        if layouts.len() > 1 {
            let longest = layouts.iter().map(|l| span(l.1)).max().unwrap_or_default();
            let inside: Vec<(U256, u8, &str)> = cands
                .iter()
                .filter_map(|&(slot, offset, _, kind)| {
                    let at = U256::from_be_bytes(slot).checked_sub(base)?;
                    (at < longest).then_some((at, offset, kind))
                })
                .collect();
            let mut best = layout_fit(fields, &inside);
            for &(_, other) in &layouts[1..] {
                let fit = layout_fit(other, &inside);
                if fit > best {
                    (fields, best) = (other, fit);
                }
            }
        }
        // The table knows the struct: drop evmole's guesses inside its slot range.
        out.retain(|(sl, ..)| !in_span(U256::from_be_bytes(*sl), fields));
        for &(o, off, w, kind) in fields {
            let slot: [u8; 32] = (base + U256::from(o)).to_be_bytes();
            let item = (slot, off, w, table_kind(kind));
            if !out.contains(&item) {
                out.push(item);
            }
        }
    }
    truncate_overlaps(&mut out);
    out
}

/// The sorted, deduplicated readers and writers of `recs`, added to `reads` and `writes`.
fn union_selectors<'a>(
    recs: impl Iterator<Item = &'a StorageRecord>,
    mut reads: Vec<Selector>,
    mut writes: Vec<Selector>,
) -> (Vec<Selector>, Vec<Selector>) {
    for r in recs {
        reads.extend(r.reads.iter().copied());
        writes.extend(r.writes.iter().copied());
    }
    reads.sort_unstable();
    reads.dedup();
    writes.sort_unstable();
    writes.dedup();
    (reads, writes)
}

/// The analysis records to take selectors from for a prediction at `offset`: those at the
/// same offset, else, when `fallback` holds, every record at the slot.
fn selector_sources<'a>(
    at_slot: &[&'a StorageRecord],
    offset: u8,
    fallback: bool,
) -> Vec<&'a StorageRecord> {
    let exact: Vec<&StorageRecord> = at_slot
        .iter()
        .copied()
        .filter(|r| r.offset == offset)
        .collect();
    if exact.is_empty() && fallback {
        at_slot.to_vec()
    } else {
        exact
    }
}

/// Readers and writers of a variable at a hashed slot: those the analysis saw at the same slot
/// and offset, else at the same slot (a table-known namespace field the analysis read with
/// another offset or type).
fn hashed_selectors(
    records: &[StorageRecord],
    slot: &[u8; 32],
    offset: u8,
) -> (Vec<Selector>, Vec<Selector>) {
    let at_slot: Vec<&StorageRecord> = records.iter().filter(|r| &r.slot == slot).collect();
    union_selectors(
        selector_sources(&at_slot, offset, true).into_iter(),
        Vec::new(),
        Vec::new(),
    )
}

/// Later passes (packing fixes, array expansion) rebuild predictions and can drop the
/// selectors the analysis saw. Give each small-slot prediction the readers and writers of the
/// analysis records at its slot and offset. When the prediction is the only one at its slot, or
/// a packed field has no record at its exact offset, fall back to every record at the slot.
fn fill_selectors(preds: &mut [Pred], records: &[StorageRecord]) {
    let mut by_slot: HashMap<u32, Vec<&StorageRecord>> = HashMap::new();
    for r in records {
        if let Some(s) = slot_small(&r.slot) {
            by_slot.entry(s).or_default().push(r);
        }
    }
    let mut per_slot: HashMap<u32, usize> = HashMap::new();
    for p in preds.iter() {
        *per_slot.entry(p.slot).or_default() += 1;
    }
    for p in preds.iter_mut() {
        let Some(at_slot) = by_slot.get(&p.slot) else {
            continue;
        };
        let srcs = if per_slot.get(&p.slot) == Some(&1) {
            // A lone prediction takes every record at its slot: preferring only the same-offset
            // records gives slightly worse selector recall.
            at_slot.clone()
        } else {
            // A packed field rebuilt by a later pass can have no analysis record at its exact
            // offset (the slot's SLOAD was recorded at offset 0). selector_sources then falls
            // back to every record at the slot: the word read reaches each packed field, so its
            // readers and writers apply. This trades a little precision for better selector recall
            // and never changes a layout tuple.
            selector_sources(at_slot, p.offset, true)
        };
        let (reads, writes) = union_selectors(
            srcs.into_iter(),
            std::mem::take(&mut p.reads),
            std::mem::take(&mut p.writes),
        );
        p.reads = reads;
        p.writes = writes;
    }
}

/// A fixed array is one variable, but indexed code reaches any element while the analysis
/// records the access at one slot only. Give every element the readers and writers seen at any
/// element; where a slot holds one element (which can be a struct) or less, at the same member
/// of any element.
fn share_array_selectors(
    preds: &mut [Pred],
    word_arrays: &[(u32, u32, u32)],
    struct_arrays: &[(u32, u32, u32)],
) {
    // (base, slots, stride). A packed array has no stride and is one group.
    let ranges = word_arrays
        .iter()
        .map(|&(base, n, per)| (base, u64::from(n.div_ceil(per)), u32::from(per == 1)))
        .chain(
            struct_arrays
                .iter()
                .map(|&(base, n, stride)| (base, u64::from(n) * u64::from(stride), stride)),
        );
    let mut by_slot: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, p) in preds.iter().enumerate() {
        by_slot.entry(p.slot).or_default().push(i);
    }
    // Selectors gathered and copied in total. Far above any real contract; it bounds crafted
    // input.
    let mut budget: usize = 1 << 22;
    for (base, slots, stride) in ranges {
        let end = u64::from(base) + slots;
        if end > (1 << 16) {
            continue;
        }
        type Group = (Vec<usize>, Vec<Selector>, Vec<Selector>);
        let mut groups: BTreeMap<(u32, u8), Group> = BTreeMap::new();
        for (&slot, here) in by_slot.range(base..end as u32) {
            for &i in here {
                let p = &preds[i];
                let Some(left) = budget.checked_sub(p.reads.len() + p.writes.len() + 1) else {
                    return;
                };
                budget = left;
                let member = if stride == 0 {
                    (0, 0)
                } else {
                    ((slot - base) % stride, p.offset)
                };
                let group = groups.entry(member).or_default();
                group.0.push(i);
                group.1.extend_from_slice(&p.reads);
                group.2.extend_from_slice(&p.writes);
            }
        }
        for (members, mut reads, mut writes) in groups.into_values() {
            reads.sort_unstable();
            reads.dedup();
            writes.sort_unstable();
            writes.dedup();
            let cost = members.len() * (reads.len() + writes.len() + 1);
            let Some(left) = budget.checked_sub(cost) else {
                return;
            };
            budget = left;
            for i in members {
                preds[i].reads.clone_from(&reads);
                preds[i].writes.clone_from(&writes);
            }
        }
    }
}

fn kind_of(kind: &str) -> Kind {
    match kind {
        "map" => Kind::Map,
        "dyn_array" => Kind::DynArray,
        "bytes" => Kind::Bytes,
        _ => Kind::Scalar,
    }
}

fn hex_of(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(2 + 2 * bytes.len());
    push_hex_bytes(bytes, &mut s);
    s
}

/// Selectors as sorted, deduplicated hex strings, so that output is byte-stable.
fn selector_strings(sels: &[Selector]) -> Vec<String> {
    let mut v: Vec<Selector> = sels.to_vec();
    v.sort_unstable();
    v.dedup();
    v.iter().map(|s| hex_of(s)).collect()
}

fn variable(
    slot: &[u8; 32],
    offset: u8,
    width: u8,
    kind: &str,
    r: &[Selector],
    w: &[Selector],
) -> Variable {
    Variable {
        slot: hex_of(slot),
        offset,
        width,
        kind: kind_of(kind),
        readers: selector_strings(r),
        writers: selector_strings(w),
    }
}

fn preds_to_vars(preds: &[Pred]) -> Vec<Variable> {
    preds
        .iter()
        .map(|p| {
            let mut slot = [0u8; 32];
            slot[28..].copy_from_slice(&p.slot.to_be_bytes());
            variable(&slot, p.offset, p.width, p.kind, &p.reads, &p.writes)
        })
        .collect()
}

/// Vyper's nonreentrant lock at slot 0: `sload(0) == 2` guards and `sstore(0, 2)` locks
/// (a narrower test than a bare PUSH0 SLOAD + PUSH0 SSTORE, which also fires on address vars).
fn vyper_slot0_lock(code: &[u8]) -> bool {
    let has = |p: &[u8]| code.windows(p.len()).any(|w| w == p);
    has(&[0x5f, 0x54, 0x60, 0x02, 0x14]) && has(&[0x60, 0x02, 0x5f, 0x55])
}

/// A word of printable ASCII padded with zeros (first byte printable, >= 3 printable bytes,
/// >= 28 printable-or-zero bytes); a hash has ~12 such bytes.
fn text_word(w: &[u8; 32]) -> bool {
    let pr = |c: u8| (0x20..0x7f).contains(&c);
    pr(w[0])
        && w.iter().filter(|c| pr(**c)).count() >= 3
        && w.iter().filter(|c| **c == 0 || pr(**c)).count() >= 28
}

/// Recovers the variables of `code`, with the analysis held to `budget`. The flag is true when
/// the budget ran out before the analysis finished.
pub fn recover(code: &[u8], budget: Budget) -> (Vec<Variable>, bool) {
    if code.is_empty() {
        return (Vec::new(), false);
    }
    // Set the budget before any analysis, the Vyper path included, so an adversarial input on
    // that path is held to the same deadline as the Solidity one.
    crate::deadline::start(budget);
    let mut vars = recover_vars(code);
    // Slot order, then offset: the same analysis reads the same wherever it ran.
    vars.sort_by(|a, b| (&a.slot, a.offset).cmp(&(&b.slot, b.offset)));
    (vars, crate::deadline::was_hit())
}

fn recover_vars(code: &[u8]) -> Vec<Variable> {
    if vyper::looks_vyper(code) {
        let mut vp = vyper::predict(code);
        if vyper_slot0_lock(code) {
            vp.retain(|p| p.0 != 0);
            vp.push((0, 32, "scalar"));
        }
        if vp.is_empty() {
            return Vec::new();
        }
        let info =
            contract_info(ContractInfoArgs::new(code).with_storage_dialect(StorageDialect::Vyper));
        let _ = crate::take_halved();
        let mut by_slot: HashMap<u32, Vec<&StorageRecord>> = HashMap::new();
        for r in info.storage.iter().flatten() {
            if let Some(slot) = slot_small(&r.slot) {
                by_slot.entry(slot).or_default().push(r);
            }
        }
        return vp
            .into_iter()
            .map(|(slot, w, kind)| {
                let mut s = [0u8; 32];
                s[28..].copy_from_slice(&slot.to_be_bytes());
                // Vyper stores each variable at offset zero, including mapping roots.
                let records = by_slot.get(&slot).into_iter().flatten().copied();
                let (reads, writes) = union_selectors(records, Vec::new(), Vec::new());
                variable(&s, 0, w, kind, &reads, &writes)
            })
            .collect();
    }
    let info = contract_info(ContractInfoArgs::new(code).with_storage());
    match info.storage {
        Some(records) => {
            let pushes = push_small_values(code);
            let halved = crate::take_halved();
            let mut preds = build_preds(&records);
            // `word & 1` alone types a slot as a string; a string's length decode also halves
            // the word (`word / 2`, `shr(1, word)`). Without it, the slot is a uint256 tested for
            // parity. Legacy code before 0.8 halves a masked word evmole doesn't follow, so there
            // the decode is looked for in the bytecode (`retype_parity_words`).
            if looks_via_ir(code) {
                for p in preds.iter_mut() {
                    if p.kind == "bytes" {
                        let mut s = [0u8; 32];
                        s[28..].copy_from_slice(&p.slot.to_be_bytes());
                        if !halved.contains(&s) {
                            p.kind = "scalar";
                            p.offset = 0;
                            p.width = 32;
                        }
                    }
                }
            } else if looks_legacy(code) {
                retype_parity_words(&mut preds, code, &halved);
            }
            fix_packing(&mut preds);
            fix_kinds(
                &mut preds,
                &hashed_base_slots(code),
                &whole_word_slots(code).1,
            );
            apply_static_reads(&mut preds, &static_packed_reads(code), &pushes);
            if looks_legacy(code) && !looks_via_ir(code) {
                widen_whole_words(&mut preds, &whole_word_slots(code));
            }
            {
                let (shifted, low) =
                    fields::shifted_field_reads(code, looks_via_ir(code) || !looks_legacy(code));
                add_shifted_fields(&mut preds, &shifted);
                add_low_fields(&mut preds, &low);
            }
            let (arrs, sarrs) = arrays::fixed_arrays(code);
            expand_fixed_arrays(&mut preds, &arrs);
            expand_struct_arrays(&mut preds, &sarrs);
            fill_selectors(&mut preds, &records);
            share_array_selectors(&mut preds, &arrs, &sarrs);
            let mut out = preds_to_vars(&preds);
            let hp = high_preds(&records, code);
            if !hp.is_empty() {
                // ASCII words (Synthetix-style `keccak(abi.encode("io.x.Account", id))`
                // preimages) are no slots.
                let hp: Vec<_> = hp
                    .into_iter()
                    .filter(|(slot, ..)| !text_word(slot))
                    .collect();
                // A slot `(Y << 96) + small`, Y a small slot or another predicted slot, is a
                // packed (slot, key) word evmole read as a slot.
                let highs: Vec<U256> = hp.iter().map(|(s, ..)| U256::from_be_bytes(*s)).collect();
                let hp: Vec<_> = hp
                    .into_iter()
                    .filter(|(slot, ..)| {
                        let h = U256::from_be_bytes(*slot);
                        let y = h >> 96usize;
                        let lo = h & ((U256::from(1) << 96usize) - U256::from(1));
                        !(y > U256::ZERO
                            && lo < U256::from(1u64 << 16)
                            && (y < U256::from(1u64 << 16) || highs.contains(&y)))
                    })
                    .collect();
                for (slot, off, w, kind) in &hp {
                    let (reads, writes) = hashed_selectors(&records, slot, *off);
                    out.push(variable(slot, *off, *w, kind, &reads, &writes));
                }
            }
            out
        }
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(hex: &str) -> [u8; 32] {
        U256::from_str_radix(hex, 16).unwrap().to_be_bytes::<32>()
    }

    #[test]
    fn listed_false_positives_are_not_already_covered_by_a_rule() {
        let list = listed_false_positives();
        assert_eq!(list.len(), 12);
        let unique: HashSet<&U256> = list.iter().collect();
        assert_eq!(unique.len(), list.len(), "a value is listed twice");
        for v in list {
            assert!(
                !junk_by_rule(&v.to_be_bytes::<32>()),
                "{v:x} is covered by a rule: drop it from false_positive_slots.txt"
            );
            assert!(junk_slot(&v.to_be_bytes::<32>()));
        }
    }

    #[test]
    fn rules_cover_the_shapes_they_describe() {
        // Solady seeds packed under address(1), a negative constant, a flag word, EIP-1967 rollback.
        let seed: U256 = (U256::from(1u8) << 96usize) | U256::from(0x87a2_11a2u32);
        assert!(junk_by_rule(&seed.to_be_bytes::<32>()));
        assert!(!junk_by_rule(
            &(seed + U256::from(1u64 << 32)).to_be_bytes::<32>()
        ));
        assert!(junk_by_rule(&word(&"f".repeat(64))));
        assert!(junk_by_rule(&word(&format!("2{}fffffffe", "0".repeat(55)))));
        assert!(junk_by_rule(&word(
            "4910fdfa16fed3260ed0e7147f7cc6da11a60208b5b9406d12a635614ffd9143"
        )));
        // keccak256(abi.encode(0, 5)) and the word after keccak256(abi.encode(0, 1)).
        assert!(junk_by_rule(&word(
            "05b8ccbb9d4d8fb16ea74ce3c29a41f1b461fbdaff4714a0d9a8eb05499746bc"
        )));
        assert!(junk_by_rule(&word(
            "a6eef7e35abe7026729641147f7915573c7e97b47efa546f5f6e3230263bcb4a"
        )));
        // A hashed slot with no such shape is a candidate variable.
        assert!(!junk_slot(&word(
            "02dd7bc7dec4dceedda775e58dd541e08a116c6c53815c0bd028192f7b626800"
        )));
    }

    /// `PUSH2` of each value: code made of constants and nothing else.
    fn pushes(values: impl IntoIterator<Item = u16>) -> Vec<u8> {
        values
            .into_iter()
            .flat_map(|v| {
                let [hi, lo] = v.to_be_bytes();
                [0x61, hi, lo]
            })
            .collect()
    }

    #[test]
    fn a_folded_element_is_found_past_hundreds_of_constants() {
        let code = pushes((0x1000..0x11f4).chain([0x4321]));
        let map = word("5");
        let preimage = [word("4321"), map].concat();
        let element = alloy_primitives::keccak256(preimage).0;
        let mut out = vec![(map, 0, 32, "map"), (element, 0, 32, "scalar")];
        drop_map_elements(&mut out, &[], &code);
        assert_eq!(out, [(map, 0, 32, "map")]);
    }

    /// 5,000 constants against 4,000 mappings is 20 million hashes.
    #[test]
    fn hostile_constants_and_mappings_stop_at_the_budget() {
        let code = pushes(0..5000);
        let mappings: Vec<_> = (0..4000u32)
            .map(|i| (word(&format!("{:x}", 0x10000 + i)), 0, 32, "map"))
            .collect();
        for budget in [Budget::Millis(1), Budget::Steps(1_000)] {
            let mut out = mappings.clone();
            crate::deadline::start(budget);
            let start = std::time::Instant::now();
            drop_map_elements(&mut out, &[], &code);
            assert!(crate::deadline::was_hit(), "{budget:?}");
            assert!(
                start.elapsed() < std::time::Duration::from_secs(5),
                "{budget:?} took {:?}",
                start.elapsed()
            );
            crate::deadline::clear();
        }
    }

    /// The string scan reads a deployed contract whole even on a short budget, and each
    /// instruction after those costs a step, so it gives up on longer code.
    #[test]
    fn the_string_length_scan_stops_at_the_budget_on_oversized_code() {
        let wanted = HashSet::from([0]);
        crate::deadline::start(Budget::Steps(1_000));
        assert!(inline_string_slots(&[0x60, 0x00].repeat(1_000), &wanted).is_some());
        assert!(inline_string_slots(&[0x60, 0x00].repeat(100_000), &wanted).is_none());
        assert!(crate::deadline::was_hit());
        crate::deadline::clear();
    }
}
