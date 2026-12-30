// Derived from evmole (https://github.com/cdump/evmole), copyright (c) 2023 Maxim Andreev,
// MIT licence (LICENSE-evmole in the repository root). Modified for laymark.

//! Storage-layout recovery: symbolic execution of each function resolves the slot, offset, width
//! and kind of every storage variable it reaches, together with the selectors that read and write
//! it.
use crate::{
    DynSolType, Selector, Slot,
    collections::HashMap,
    evm::{
        U256, VAL_1, VAL_1_B, VAL_32_B,
        calldata::{CallDataImpl, CallDataLabel, CallDataLabelType},
        element::Element,
        op,
        vm::{StepResult, Vm},
    },
    utils::{and_mask_to_type, elabel, execute_until_function_start, match_first_two},
};
use alloy_primitives::keccak256;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// Represents an inferred persistent or transient storage record.
///
/// The containing [`crate::Contract`] field identifies the storage domain.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StorageRecord {
    /// Storage slot location for the variable
    #[cfg_attr(
        feature = "serde",
        serde(serialize_with = "crate::serialize::hex_bytes")
    )]
    pub slot: Slot,

    /// Byte offset within the storage slot (0-31)
    pub offset: u8,

    /// Variable type
    pub r#type: String,

    /// Function selectors that read from this storage location
    #[cfg_attr(
        feature = "serde",
        serde(serialize_with = "crate::serialize::vec_selector")
    )]
    pub reads: Vec<Selector>,

    /// Function selectors that write to this storage location
    #[cfg_attr(
        feature = "serde",
        serde(serialize_with = "crate::serialize::vec_selector")
    )]
    pub writes: Vec<Selector>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Label {
    Constant,

    Typed(DynSolType),
    Loaded(Rc<RefCell<StorageElement>>),
    IsZero(Rc<RefCell<StorageElement>>),
    Keccak(u32, SlotExpr),
    /// A loaded word with some of its bytes replaced, on its way back to storage.
    Rewritten(Rc<RefCell<StorageElement>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SlotExpr {
    Plain(Slot),
    Mapping {
        key_type: DynSolType,
        base: Box<SlotExpr>,
    },
    DynamicArray {
        base: Box<SlotExpr>,
    },
    HashedConst {
        hash: Slot,
        preimage: Vec<u8>,
    },
    UnknownHash {
        size: u32,
        preimage: Vec<u8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum StorageDomain {
    Persistent,
    Transient,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum SlotKey {
    Known(Slot),
    UnknownHash { size: u32, preimage: Vec<u8> },
}

/// Largest KECCAK256 preimage the storage pass materialises. A size past this is a crafted input,
/// which the pass rejects rather than loading and scanning a large buffer against the write log.
/// A real storage-slot preimage is a key and a 32-byte base, but some contracts hash larger blobs
/// here, so the ceiling stays high enough not to change their layout; the scan below it is bounded.
const MAX_KECCAK_PREIMAGE: u32 = 1 << 16; // 64 KiB

fn should_surface_hashed_slot(preimage: &[u8]) -> bool {
    if matches!(preimage.len(), 32 | 64) {
        return false;
    }

    if preimage.len() > 32 {
        let tail = &preimage[preimage.len() - 32..];
        if tail[..31].iter().all(|b| *b == 0) {
            return false;
        }
    }

    true
}

impl SlotExpr {
    fn canonical_slot(&self) -> Option<Slot> {
        match self {
            SlotExpr::Plain(slot) => Some(*slot),
            SlotExpr::HashedConst {
                hash: slot,
                preimage,
            } => should_surface_hashed_slot(preimage).then_some(*slot),
            SlotExpr::Mapping { base, .. } | SlotExpr::DynamicArray { base } => {
                base.canonical_slot()
            }
            SlotExpr::UnknownHash { .. } => None,
        }
    }

    fn slot_key(&self) -> SlotKey {
        match self {
            SlotExpr::Plain(slot) | SlotExpr::HashedConst { hash: slot, .. } => {
                SlotKey::Known(*slot)
            }
            SlotExpr::Mapping { base, .. } | SlotExpr::DynamicArray { base } => base.slot_key(),
            SlotExpr::UnknownHash { size, preimage } => SlotKey::UnknownHash {
                size: *size,
                preimage: preimage.clone(),
            },
        }
    }
}

impl CallDataLabel for Label {
    fn label(_: usize, tp: &DynSolType, label_type: CallDataLabelType) -> Option<Label> {
        if matches!(label_type, CallDataLabelType::RealValue) {
            Some(Label::Typed(tp.clone()))
        } else {
            None
        }
    }
}

fn get_base_internal_type(val: &DynSolType) -> DynSolType {
    if let DynSolType::Array(t) = val {
        get_base_internal_type(t)
    } else {
        val.clone()
    }
}

fn get_base_score(t: &DynSolType) -> usize {
    match t {
        DynSolType::Uint(256) => 1,
        DynSolType::Uint(8) => 3,
        DynSolType::Bool => 4,
        DynSolType::FixedBytes(32) => 6,
        DynSolType::FixedBytes(_) => 2,
        DynSolType::String | DynSolType::Bytes => 500,
        DynSolType::Array(v) => 5 * get_base_score(v),
        _ => 5,
    }
}

#[derive(Clone, PartialEq, Eq)]
enum StorageType {
    Base(DynSolType),
    Map(DynSolType, Box<StorageType>),
}

impl StorageType {
    fn set_type(&mut self, tp: DynSolType) {
        if let StorageType::Base(DynSolType::String) = self {
            return;
        }
        match self {
            StorageType::Base(DynSolType::Array(v)) => {
                let mut current = v.as_mut();
                while let DynSolType::Array(inner) = current {
                    current = inner;
                    if let DynSolType::Uint(256) = &current {}
                }
                *current = tp;
            }
            StorageType::Base(v) => *v = tp,
            StorageType::Map(_, v) => v.set_type(tp),
        }
    }

    fn get_internal_type(&self) -> DynSolType {
        match self {
            StorageType::Base(t) => get_base_internal_type(t),
            StorageType::Map(_, v) => v.get_internal_type(),
        }
    }

    fn get_score(&self) -> usize {
        match self {
            StorageType::Base(t) => get_base_score(t),
            StorageType::Map(k, v) => 1000 * get_base_score(k) + v.get_score(),
        }
    }

    fn is_string_like(&self) -> bool {
        matches!(
            self,
            StorageType::Base(DynSolType::String | DynSolType::Bytes)
        )
    }

    fn is_container(&self) -> bool {
        matches!(
            self,
            StorageType::Map(..) | StorageType::Base(DynSolType::Array(_))
        )
    }

    fn requires_zero_offset(&self) -> bool {
        match self {
            StorageType::Map(_, _) => true,
            StorageType::Base(t) => matches!(
                t,
                DynSolType::Array(_)
                    | DynSolType::FixedArray(_, _)
                    | DynSolType::String
                    | DynSolType::Bytes
                    | DynSolType::Uint(256)
                    | DynSolType::Int(256)
                    | DynSolType::FixedBytes(32)
            ),
        }
    }
}

impl std::fmt::Debug for StorageType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageType::Base(v) => write!(f, "{}", v.sol_type_name()),
            StorageType::Map(k, v) => write!(f, "mapping({} => {:?})", k.sol_type_name(), v),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct StorageElement {
    domain: StorageDomain,
    slot_key: SlotKey,
    slot: Option<Slot>,
    slot_expr: SlotExpr,
    stype: StorageType,
    rshift: u8, // in bytes
    is_write: bool,
    whole_word_write: bool,
    last_and: Option<U256>,
    last_or2: Option<Element<Label>>,
    /// The mask of the bytes kept from this load when a field of its word is written. A mask of
    /// low ones also just reads a field, so one with a hole in it is taken first.
    kept: Option<U256>,
    /// A second mask on the same load took a field out of the word, so the load is a read as well.
    extracted: bool,
    /// Says what the variable looks like, not who reads or writes it: that is in `Storage::packed`.
    quiet: bool,
}
impl std::fmt::Debug for StorageElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let slot_repr = self
            .slot
            .map(alloy_primitives::hex::encode)
            .unwrap_or_else(|| format!("{:?}", self.slot_expr));
        write!(
            f,
            "{}:{:?}:{}:{:?}",
            slot_repr, self.stype, self.rshift, self.last_and
        )
    }
}

type SlotHashMap = HashMap<(StorageDomain, SlotKey), Vec<Rc<RefCell<StorageElement>>>>;

fn known_constant_hash(
    data: &[u8],
    chunks: &[crate::evm::memory::MemoryChunk<Label>],
) -> Option<Slot> {
    let covered: usize = chunks
        .iter()
        .map(|chunk| chunk.dst_range.end - chunk.dst_range.start)
        .sum();
    if covered == data.len()
        && chunks
            .iter()
            .all(|chunk| matches!(chunk.src_label, Label::Constant))
    {
        Some(keccak256(data).0)
    } else {
        None
    }
}

fn full_word_label(
    chunks: &[crate::evm::memory::MemoryChunk<Label>],
    size: usize,
) -> Option<&Label> {
    match chunks {
        [chunk] if chunk.dst_range.start == 0 && chunk.dst_range.end == size => {
            Some(&chunk.src_label)
        }
        _ => None,
    }
}

fn word_slot_expr(
    data: Slot,
    chunks: &[crate::evm::memory::MemoryChunk<Label>],
) -> (SlotExpr, u32) {
    match full_word_label(chunks, 32) {
        Some(Label::Keccak(depth, expr)) => (expr.clone(), depth + 1),
        _ => (SlotExpr::Plain(data), 0),
    }
}

fn typed_dynamic_key_type(
    chunks: &[crate::evm::memory::MemoryChunk<Label>],
    key_size: usize,
) -> Option<DynSolType> {
    let mut saw_bytes = false;

    for chunk in chunks {
        if chunk.dst_range.start >= key_size {
            continue;
        }

        match &chunk.src_label {
            Label::Typed(DynSolType::String) => return Some(DynSolType::String),
            Label::Typed(DynSolType::Bytes) => saw_bytes = true,
            _ => {}
        }
    }

    if saw_bytes {
        Some(DynSolType::Bytes)
    } else {
        None
    }
}

fn normalize_slot_expr(slot_expr: &SlotExpr) -> (SlotKey, Option<Slot>, StorageType) {
    let mut current = slot_expr;
    let mut stype = StorageType::Base(DynSolType::Uint(256));

    loop {
        match current {
            SlotExpr::Mapping { key_type, base } => {
                stype = StorageType::Map(key_type.clone(), Box::new(stype));
                current = base;
            }
            SlotExpr::DynamicArray { base } => {
                stype = match stype {
                    StorageType::Base(inner) => {
                        StorageType::Base(DynSolType::Array(Box::new(inner)))
                    }
                    StorageType::Map(_, _) => {
                        StorageType::Base(DynSolType::Array(Box::new(DynSolType::Uint(256))))
                    }
                };
                current = base;
            }
            _ => return (current.slot_key(), current.canonical_slot(), stype),
        }
    }
}

thread_local! {
    static HALVED: std::cell::RefCell<std::collections::HashSet<[u8; 32]>> = Default::default();
}

/// A loaded word divided by 2 (string length decode: `len = word / 2` / `shr(1, word)`).
fn note_halved(storage: &StorageElement) {
    if let Some(slot) = storage.slot {
        HALVED.with(|h| h.borrow_mut().insert(slot));
    }
}

/// Plain slots whose loaded word was halved since the last call (and clears the set).
pub fn take_halved() -> std::collections::HashSet<[u8; 32]> {
    HALVED.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

fn storage_slot_element(storage: &StorageElement) -> Element<Label> {
    Element {
        data: storage.slot.unwrap_or_default(),
        label: match &storage.slot_expr {
            SlotExpr::Plain(_) => None,
            expr => Some(Label::Keccak(0, expr.clone())),
        },
    }
}

fn is_scalar_storage_type(stype: &StorageType) -> bool {
    matches!(
        stype,
        StorageType::Base(
            DynSolType::Bool
                | DynSolType::Address
                | DynSolType::String
                | DynSolType::Bytes
                | DynSolType::Uint(_)
                | DynSolType::Int(_)
                | DynSolType::FixedBytes(_)
        )
    )
}

fn is_suspicious_opaque_root(stype: &StorageType) -> bool {
    matches!(
        stype,
        StorageType::Base(DynSolType::String | DynSolType::Bytes)
    ) || matches!(
        stype,
        StorageType::Base(DynSolType::Uint(bits) | DynSolType::Int(bits)) if *bits >= 128
    ) || matches!(stype, StorageType::Base(DynSolType::FixedBytes(size)) if *size >= 16)
}

fn is_legitimate_packed_root(stype: &StorageType) -> bool {
    matches!(stype, StorageType::Base(DynSolType::Address))
}

fn looks_like_opaque_bitfield_slot(entries: &[(Selector, StorageElement)]) -> bool {
    let mut nonzero_offsets: BTreeSet<u8> = BTreeSet::new();
    let mut min_nonzero_offset: Option<u8> = None;
    let mut has_suspicious_root = false;
    let mut has_legitimate_root = false;

    for (_, entry) in entries {
        if !is_scalar_storage_type(&entry.stype) {
            return false;
        }

        if entry.rshift == 0 {
            has_suspicious_root |= is_suspicious_opaque_root(&entry.stype);
            has_legitimate_root |= is_legitimate_packed_root(&entry.stype);
        } else {
            nonzero_offsets.insert(entry.rshift);
            min_nonzero_offset =
                Some(min_nonzero_offset.map_or(entry.rshift, |current| current.min(entry.rshift)));
        }
    }

    if nonzero_offsets.len() < 4 || min_nonzero_offset.unwrap_or_default() < 16 {
        return false;
    }

    has_suspicious_root && !has_legitimate_root
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum StorageDialect {
    #[default]
    Solidity,
    Vyper,
}

#[derive(Default)]
struct Storage {
    dialect: StorageDialect,
    loaded: SlotHashMap,
    /// Loads whose value went on into a store. They say nothing about the variable's type, but
    /// the function did read it.
    copied: Vec<Rc<RefCell<StorageElement>>>,
    /// Bytes `[from, to)` of a slot replaced by a packed write.
    packed: Vec<(StorageDomain, Slot, u8, u8)>,
}
impl Storage {
    /// Takes the loads behind a stored value out of the type analysis, noting those that are
    /// reads all the same.
    fn remove(&mut self, val: &Rc<RefCell<StorageElement>>, written_back: bool) {
        let key = {
            let val = val.borrow();
            (val.domain, val.slot_key.clone())
        };
        self.loaded.get_mut(&key).unwrap().retain(|x| {
            if x != val {
                return true;
            }
            if !x.borrow().is_write && !(written_back && Rc::ptr_eq(x, val)) {
                self.copied.push(x.clone());
            }
            false
        });
    }

    fn store(
        &mut self,
        domain: StorageDomain,
        slot: Element<Label>,
        rshift: u8,
        vtype: DynSolType,
    ) -> Rc<RefCell<StorageElement>> {
        let x = self.get(domain, slot, true);
        x.borrow_mut().stype.set_type(vtype);
        x.borrow_mut().rshift = rshift;
        x
    }

    fn load(&mut self, domain: StorageDomain, slot: Element<Label>) -> Rc<RefCell<StorageElement>> {
        self.get(domain, slot, false)
    }

    fn get(
        &mut self,
        domain: StorageDomain,
        slot: Element<Label>,
        is_write: bool,
    ) -> Rc<RefCell<StorageElement>> {
        let slot_expr = slot_expr_of(&slot);
        let (slot_key, canonical_slot, stype) = normalize_slot_expr(&slot_expr);

        let v = Rc::new(RefCell::new(StorageElement {
            domain,
            slot_key: slot_key.clone(),
            slot: canonical_slot,
            slot_expr,
            stype,
            rshift: 0,
            is_write,
            whole_word_write: false,
            last_and: None,
            last_or2: None,
            kept: None,
            extracted: false,
            quiet: false,
        }));
        self.loaded
            .entry((domain, slot_key))
            .or_default()
            .push(v.clone());
        v
    }
}

/// The bytes a mask clears, one bit per byte from the low end. None unless it clears whole bytes
/// and keeps whole bytes, at least one of each.
fn cleared_bytes(mask: U256) -> Option<u32> {
    let mut cleared = 0u32;
    for (i, byte) in mask.to_le_bytes::<32>().into_iter().enumerate() {
        match byte {
            0x00 => cleared |= 1 << i,
            0xff => {}
            _ => return None,
        }
    }
    (cleared != 0 && cleared != u32::MAX).then_some(cleared)
}

/// (from, to) of each run of set bits.
fn byte_runs(bits: u32) -> impl Iterator<Item = (u8, u8)> {
    let mut rest = u64::from(bits);
    std::iter::from_fn(move || {
        if rest == 0 {
            return None;
        }
        let from = rest.trailing_zeros();
        let to = from + (rest >> from).trailing_ones();
        rest &= !((1u64 << to) - 1);
        Some((from as u8, to as u8))
    })
}

fn is_low_ones(mask: U256) -> bool {
    (mask & mask.wrapping_add(VAL_1)).is_zero()
}

/// Notes a mask applied to a load, for `StorageElement::kept` and `StorageElement::extracted`.
fn keep(load: &mut StorageElement, mask: U256) {
    if cleared_bytes(mask).is_none() {
        return;
    }
    match load.kept {
        // A second field cleared from a word already being rebuilt.
        Some(kept) if load.last_or2.is_some() => load.kept = Some(kept & mask),
        Some(kept) => {
            // One mask alone keeps the bytes around a written field. Low ones beside another
            // mask read a field.
            load.extracted |= kept != mask && (is_low_ones(kept) || is_low_ones(mask));
            if !is_low_ones(mask) || is_low_ones(kept) {
                load.kept = Some(mask);
            }
        }
        None => load.kept = Some(mask),
    }
}

/// The load a value rebuilds a word from, if it can be one, and how well it fits: a mask with a
/// hole in it beats one of low ones, which may only have read a field.
fn rebuild_rank(value: &Element<Label>) -> Option<(Rc<RefCell<StorageElement>>, u8)> {
    let Some(Label::Loaded(sl) | Label::Rewritten(sl)) = &value.label else {
        return None;
    };
    let load = sl.borrow();
    let mask = load.kept?;
    cleared_bytes(mask)?;
    let rank = if is_low_ones(mask) { 1 } else { 2 };
    (load.rshift == 0).then(|| (sl.clone(), rank))
}

fn slot_expr_of(slot: &Element<Label>) -> SlotExpr {
    match &slot.label {
        Some(Label::Keccak(_, expr)) => expr.clone(),
        _ => SlotExpr::Plain(slot.data),
    }
}

fn analyze(
    vm: &mut Vm<Label, CallDataImpl<Label>>,
    st: &mut Storage,
    ret: StepResult<Label>,
) -> Result<Option<usize>, Box<dyn std::error::Error>> {
    match ret {
        StepResult {
            op: op::PUSH0..=op::PUSH32,
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(Label::Constant);
        }

        StepResult {
            op: op::CODECOPY,
            args: [mem_off, size],
            ..
        } if !U256::from_be_bytes(size.data).is_zero() => {
            let off: u32 = mem_off.try_into()?;
            if let Some(entry) = vm.memory.get_mut(off) {
                entry.label = Some(Label::Constant);
            }
        }

        StepResult {
            op:
                op::ADD
                | op::MUL
                | op::SUB
                | op::DIV
                | op::SDIV
                | op::MOD
                | op::SMOD
                | op::EXP
                | op::SIGNEXTEND
                | op::LT
                | op::GT
                | op::SLT
                | op::SGT
                | op::EQ
                | op::AND
                | op::OR
                | op::XOR
                | op::BYTE
                | op::SHL
                | op::SHR
                | op::SAR,
            args: [elabel!(Label::Constant), elabel!(Label::Constant), ..],
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(Label::Constant);
        }

        StepResult {
            op: op::ADD | op::MUL | op::SUB | op::XOR | op::SHL,
            args:
                match_first_two!(
                    elabel!(lb @ (Label::Loaded(_) | Label::Typed(_))),
                    elabel!(Label::Constant)
                ),
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(lb);
        }

        StepResult {
            op: op::NOT | op::ISZERO,
            args: [elabel!(Label::Constant), ..],
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(Label::Constant);
        }

        StepResult {
            op: op::CALLVALUE, ..
        } => {
            vm.stack.peek_mut()?.label = Some(Label::Typed(DynSolType::Uint(256)));
        }

        //TODO signextend & byte
        StepResult {
            op: op::ISZERO,
            args: [elabel!(label @ Label::Typed(DynSolType::Bool)), ..],
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(label);
        }

        StepResult {
            op: op::SIGNEXTEND,
            args: [_, elabel!(label @ Label::Typed(_)), ..],
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(label);
        }

        StepResult {
            op: op::ADD | op::SUB,
            args: match_first_two!(elabel!(label @ Label::Keccak(_,_)), _),
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(label);
        }

        StepResult {
            op: opcode @ (op::SLOAD | op::TLOAD),
            args: [slot, ..],
            ..
        } => {
            let domain = if opcode == op::SLOAD {
                StorageDomain::Persistent
            } else {
                StorageDomain::Transient
            };
            *vm.stack.peek_mut()? = Element {
                label: Some(Label::Loaded(st.load(domain, slot))),
                data: VAL_1_B,
            };
        }

        StepResult {
            op: op::JUMPI,
            args: [fa, ..],
            ..
        } => {
            let other_pc = usize::try_from(fa).expect("set to usize in vm.rs");
            return Ok(Some(other_pc));
        }

        StepResult {
            op: op::CALLER | op::ORIGIN | op::ADDRESS,
            ..
        } => {
            *vm.stack.peek_mut()? = Element {
                label: Some(Label::Typed(DynSolType::Address)),
                data: VAL_1_B,
            };
        }

        StepResult {
            op: op::ISZERO,
            args: [elabel!(Label::Loaded(sl)), ..],
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(Label::IsZero(sl));
        }

        StepResult {
            op: op::ISZERO,
            args: [elabel!(Label::IsZero(sl)), ..],
            ..
        } => {
            // A bool read is masked (or shifted) first; double ISZERO of a raw word is a
            // `!= 0` test on a full-width value.
            let masked = {
                let b = sl.borrow();
                match b.last_and {
                    // A wider mask is a wider integer tested against zero.
                    Some(m) => m == U256::from(0xffu64),
                    None => b.rshift > 0,
                }
            };
            if masked {
                sl.borrow_mut().stype.set_type(DynSolType::Bool);
            }
        }

        StepResult {
            op: op::SIGNEXTEND,
            args: [s0, elabel!(Label::Loaded(sl)), ..],
            ..
        } => {
            if s0.data < VAL_32_B {
                let s0: u8 = s0.data[31];
                sl.borrow_mut()
                    .stype
                    .set_type(DynSolType::Int((s0 as usize + 1) * 8));
            }
        }

        StepResult {
            op: op::BYTE,
            args: [_, elabel!(Label::Loaded(sl)), ..],
            ..
        } => sl.borrow_mut().stype.set_type(DynSolType::FixedBytes(32)),

        StepResult {
            op: op::EQ,
            args: match_first_two!(elabel!(Label::Typed(tp)), elabel!(Label::Loaded(sl))),
            ..
        } => {
            sl.borrow_mut().stype.set_type(tp);
        }

        StepResult {
            op: op::OR,
            args:
                match_first_two!(elabel!(Label::Loaded(sl)), tt @ Element{label: Some(Label::Typed(_) | Label::Constant), ..} ),
            ..
        } => {
            sl.borrow_mut().last_or2 = Some(tt);
            vm.stack.peek_mut()?.label = Some(Label::Loaded(sl));
        }

        // A field or'd into a word cleared for it, when the analysis knows nothing about the field.
        StepResult {
            op: op::OR,
            args: [a, b, ..],
            ..
        } if rebuild_rank(&a).is_some() || rebuild_rank(&b).is_some() => {
            let (a, b) = (rebuild_rank(&a), rebuild_rank(&b));
            let best = match (a, b) {
                (Some(a), Some(b)) => Some(if b.1 > a.1 { b } else { a }),
                (a, b) => a.or(b),
            };
            if let Some((sl, _)) = best {
                vm.stack.peek_mut()?.label = Some(Label::Rewritten(sl));
            }
        }

        // A second field cleared from a word already being rebuilt.
        StepResult {
            op: op::AND,
            args:
                match_first_two!(elabel!(Label::Rewritten(sl)), ot @ Element{label: Some(Label::Constant), ..} ),
            ..
        } => {
            let mask: U256 = ot.into();
            if cleared_bytes(mask).is_some() {
                let mut load = sl.borrow_mut();
                load.kept = load.kept.map(|kept| kept & mask);
            }
            vm.stack.peek_mut()?.label = Some(Label::Rewritten(sl));
        }

        StepResult {
            op: op::AND,
            args: match_first_two!(elabel!(label @ Label::Typed(_)), _),
            ..
        } => {
            vm.stack.peek_mut()?.label = Some(label);
        }

        StepResult {
            op: op::AND,
            args:
                match_first_two!(elabel!(Label::Loaded(sl)), ot @ Element{label: Some(Label::Constant), ..} ),
            ..
        } => {
            let mask: U256 = ot.into();
            sl.borrow_mut().last_and = Some(mask);
            keep(&mut sl.borrow_mut(), mask);

            if let Some(t) = and_mask_to_type(mask) {
                sl.borrow_mut().stype.set_type(t);
            } else if mask == VAL_1 && sl.borrow().rshift == 0 {
                // string, check for SSO (only at rshift 0, not within packed fields)
                sl.borrow_mut().stype.set_type(DynSolType::String);
            }
            vm.stack.peek_mut()?.label = Some(Label::Loaded(sl));
        }

        StepResult {
            op: opcode @ (op::SSTORE | op::TSTORE),
            args: [slot, value, ..],
            ..
        } => {
            let domain = if opcode == op::SSTORE {
                StorageDomain::Persistent
            } else {
                StorageDomain::Transient
            };

            // A packed field is written in place: its slot is loaded, the field's bytes are
            // cleared, the new value is or'd in and the word is stored back. The store is then a
            // write of the cleared bytes, and the load is not a read of anything.
            let (target, canonical_slot, target_type) = normalize_slot_expr(&slot_expr_of(&slot));
            let load = rebuild_rank(&value).map(|(sl, _)| sl).filter(|sl| {
                let load = sl.borrow();
                load.domain == domain && load.slot_key == target
            });
            let packed = load.is_some() && canonical_slot.is_some();
            if let (Some(load), Some(to_slot)) = (&load, canonical_slot) {
                let cleared = load.borrow().kept.and_then(cleared_bytes).unwrap_or(0);
                if target_type.is_container() && cleared != 0 {
                    // A write to an element belongs to the container at offset zero.
                    st.packed.push((domain, to_slot, 0, 1));
                } else {
                    for (from, to) in byte_runs(cleared) {
                        st.packed.push((domain, to_slot, from, to));
                    }
                }
                // With a value the analysis knows nothing about, the load stays for what its
                // masks say about the variable.
                if matches!(value.label, Some(Label::Rewritten(_))) {
                    load.borrow_mut().quiet = true;
                }
            }

            if let Some(Label::Loaded(ref sl)) = value.label
                && sl.borrow().domain == domain
            {
                let written_back = {
                    let load = sl.borrow();
                    let in_place = load.last_and.is_some()
                        && load.last_or2.is_some()
                        && load.slot_key == target;
                    !load.extracted && (packed || in_place)
                };
                st.remove(sl, written_back);
            }

            let whole_word_write = !packed
                && matches!(
                    value.label,
                    Some(Label::Typed(
                        DynSolType::Uint(256) | DynSolType::Int(256) | DynSolType::FixedBytes(32)
                    ))
                );
            let written = match value.label {
                Some(Label::Typed(t)) => st.store(domain, slot, 0, t),
                Some(Label::Loaded(sl)) => {
                    let sbr = sl.borrow();
                    if let Some(lor) = &sbr.last_or2 {
                        if let Some(land) = sbr.last_and {
                            let tv = land.trailing_ones();

                            let shifted_mask = land >> tv;
                            let sz = shifted_mask.trailing_zeros();

                            let dt = match &lor.label {
                                Some(Label::Typed(tp)) => tp.clone(),
                                Some(Label::Loaded(sl2)) => sl2.borrow().stype.get_internal_type(),
                                _ => {
                                    if sz == 160 {
                                        DynSolType::Address
                                    } else {
                                        DynSolType::Uint(sz)
                                    }
                                }
                            };
                            st.store(domain, slot, (tv / 8) as u8, dt)
                        } else {
                            st.store(domain, slot, 0, sbr.stype.get_internal_type())
                        }
                    } else {
                        st.store(domain, slot, 0, sbr.stype.get_internal_type())
                    }
                }
                _ => st.store(domain, slot, 0, DynSolType::Uint(256)),
            };
            let mut written = written.borrow_mut();
            written.quiet = packed;
            written.whole_word_write = whole_word_write;
        }

        StepResult {
            op: op::DIV,
            args: [elabel!(Label::Loaded(sl)), ot, ..],
            ..
        } => {
            let mask: U256 = ot.into();

            if mask > VAL_1
                && (mask & (mask - VAL_1)).is_zero()
                && (mask.bit_len() - 1).is_multiple_of(8)
            {
                let slot = {
                    let storage = sl.borrow();
                    storage_slot_element(&storage)
                };
                let domain = sl.borrow().domain;
                let nl = st.load(domain, slot);
                let bl = mask.bit_len() - 1;
                nl.borrow_mut().rshift = (bl / 8) as u8;
                vm.stack.peek_mut()?.label = Some(Label::Loaded(nl));

                // TODO: postprocess this
                // sl.borrow_mut().stype.set_type(if bl == 160 { DynSolType::Address } else { DynSolType::Uint(bl) });
            } else {
                if mask == U256::from(2) {
                    note_halved(&sl.borrow());
                }
                vm.stack.peek_mut()?.label = Some(Label::Loaded(sl));
            }
        }

        StepResult {
            op: op::SHR,
            args: [shift_amount, elabel!(Label::Loaded(sl)), ..],
            ..
        } => {
            let shift: U256 = (&shift_amount).into();
            if !shift.is_zero() && shift.bit_len() <= 9 {
                let bits: usize = shift.to();
                if bits.is_multiple_of(8) {
                    let slot = {
                        let storage = sl.borrow();
                        storage_slot_element(&storage)
                    };
                    let domain = sl.borrow().domain;
                    let nl = st.load(domain, slot);
                    nl.borrow_mut().rshift = (bits / 8) as u8;
                    vm.stack.peek_mut()?.label = Some(Label::Loaded(nl));
                } else {
                    if bits == 1 {
                        note_halved(&sl.borrow());
                    }
                    vm.stack.peek_mut()?.label = Some(Label::Loaded(sl));
                }
            } else {
                vm.stack.peek_mut()?.label = Some(Label::Loaded(sl));
            }
        }

        StepResult {
            op: op::KECCAK256,
            args: [fa, sa, ..],
            ..
        } => {
            let off = u32::try_from(fa)?;
            let sz = u32::try_from(sa)?;
            // A real storage-slot preimage is a key and a 32-byte base, at most a few words.
            if sz > MAX_KECCAK_PREIMAGE {
                return Err("keccak preimage too large".into());
            }
            let (data, used) = vm.memory.load(off, sz);
            let constant_hash = known_constant_hash(&data, &used.chunks);

            if let Some(hash) = constant_hash {
                vm.stack.peek_mut()?.data = hash;
            }

            let mut depth = 0;
            let mut slot_expr = constant_hash.map_or_else(
                || SlotExpr::UnknownHash {
                    size: sz,
                    preimage: data.clone(),
                },
                |hash| SlotExpr::HashedConst {
                    hash,
                    preimage: data.clone(),
                },
            );

            if sz == 64 {
                // Solidity hashes (key, slot). Vyper hashes (slot, key).
                let (key_off, slot_off) = match st.dialect {
                    StorageDialect::Solidity => (off, off + 32),
                    StorageDialect::Vyper => (off + 32, off),
                };
                let (_, used) = vm.memory.load_element(key_off);
                let (sval, sused) = vm.memory.load_element(slot_off);
                let key_type = match full_word_label(&used.chunks, 32) {
                    Some(Label::Typed(tp)) => tp.clone(),
                    _ => DynSolType::Uint(256),
                };
                let key_depth = match full_word_label(&used.chunks, 32) {
                    Some(Label::Keccak(d, _)) => d + 1,
                    _ => 0,
                };
                let (base_expr, base_depth) = word_slot_expr(sval.data, &sused.chunks);
                depth = key_depth.max(base_depth);
                if depth < 6 {
                    slot_expr = SlotExpr::Mapping {
                        key_type,
                        base: Box::new(base_expr),
                    };
                }
            } else if sz > 32 && st.dialect == StorageDialect::Solidity {
                let key_size = sz - 32;
                let (sval, sused) = vm.memory.load_element(off + key_size);
                let (base_expr, base_depth) = word_slot_expr(sval.data, &sused.chunks);
                let key_depth = used
                    .chunks
                    .iter()
                    .filter(|chunk| chunk.dst_range.start < key_size as usize)
                    .filter_map(|chunk| match chunk.src_label {
                        Label::Keccak(d, _) => Some(d + 1),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0);
                let key_type = typed_dynamic_key_type(&used.chunks, key_size as usize)
                    .unwrap_or(DynSolType::String);
                let tail_looks_like_slot = full_word_label(&sused.chunks, 32).is_some()
                    || sval.data[..31].iter().all(|b| *b == 0);
                depth = key_depth.max(base_depth);
                if tail_looks_like_slot && depth < 6 {
                    slot_expr = SlotExpr::Mapping {
                        key_type,
                        base: Box::new(base_expr),
                    };
                }
            } else if sz == 32 && st.dialect == StorageDialect::Solidity {
                let (val, used) = vm.memory.load_element(off); // value
                let (base_expr, base_depth) = word_slot_expr(val.data, &used.chunks);
                depth = base_depth;
                if depth < 6 {
                    slot_expr = SlotExpr::DynamicArray {
                        base: Box::new(base_expr),
                    };
                }
            }
            vm.stack.peek_mut()?.label = Some(Label::Keccak(depth, slot_expr));
        }
        _ => (),
    };
    Ok(None)
}

fn max_depth() -> u32 {
    thread_local! {
        static D: u32 = const { 8 };
    }
    D.with(|c| *c)
}

fn mem_cap() -> usize {
    thread_local! {
        static CAP: usize = const { 2048 };
    }
    CAP.with(|c| *c)
}

fn analyze_rec(
    mut vm: Vm<Label, CallDataImpl<Label>>,
    st: &mut Storage,
    gas_limit: u32,
    depth: u32,
) -> u32 {
    let mut gas_used = 0;

    while !vm.stopped {
        let ret = match vm.step() {
            Ok(v) => v,
            Err(_e) => {
                // println!("{}", _e);
                break;
            }
        };
        gas_used += ret.gas_used;
        if gas_used > gas_limit || crate::deadline::expired() {
            break;
        }
        // The VM memory is a write log that loops grow without bound; every load and fork walks
        // it, so a path with a huge log costs far more than its gas says.
        if vm.memory.data.len() > mem_cap() {
            break;
        }

        match analyze(&mut vm, st, ret) {
            Err(_) => {
                // println!("errbrk");
                break;
            }
            Ok(Some(other_pc)) => {
                if depth < max_depth()
                    && other_pc < vm.code.len()
                    && !crate::deadline::expired_now()
                {
                    let mut cloned = vm.fork();
                    cloned.pc = other_pc;
                    gas_used += analyze_rec(cloned, st, (gas_limit - gas_used) / 2, depth + 1);
                }
            }
            Ok(None) => {}
        }
    }

    gas_used
}

fn analyze_one_function(
    code: &[u8],
    selector: Selector,
    arguments: &[DynSolType],
    is_fallback: bool,
    gas_limit: u32,
    dialect: StorageDialect,
) -> Storage {
    let calldata = CallDataImpl::<Label>::new(selector, arguments);
    let mut vm = Vm::new(code, &calldata);

    let mut st = Storage {
        dialect,
        ..Storage::default()
    };
    let mut gas_used = 0;

    if !is_fallback {
        if let Some(g) = execute_until_function_start(&mut vm, gas_limit) {
            gas_used += g;
        } else {
            return st;
        }
    }

    #[allow(unused_assignments)]
    if gas_used < gas_limit {
        gas_used += analyze_rec(vm, &mut st, gas_limit - gas_used, 0);
    }

    // A mapping or dynamic array slot holds no packed fields: an access at an offset is one to a
    // field of a value it holds, so it is an access to the variable.
    for e in st.loaded.values().flatten().chain(&st.copied) {
        let mut e = e.borrow_mut();
        if e.stype.is_container() {
            e.rshift = 0;
        }
    }

    st.loaded = st
        .loaded
        .into_iter()
        .map(|(k, v)| {
            // Filter out impossible packed entries: full-slot/container types cannot start mid-slot.
            let v: Vec<_> = v
                .into_iter()
                .filter(|e| {
                    let br = e.borrow();
                    !(br.rshift > 0 && br.stype.requires_zero_offset())
                })
                .collect();
            (k, unify_container_slot(v))
        })
        .collect();
    st
}

/// A slot seen as a string or a mapping is that one variable. Accesses to it typed otherwise (a
/// length word written as an integer, say) take its type, so their selectors are kept.
fn unify_container_slot(v: Vec<Rc<RefCell<StorageElement>>>) -> Vec<Rc<RefCell<StorageElement>>> {
    let is_root_map = |e: &StorageElement| e.rshift == 0 && matches!(e.stype, StorageType::Map(..));
    let string = v
        .iter()
        .map(|e| e.borrow())
        .find(|e| e.stype.is_string_like())
        .map(|e| e.stype.clone());
    let is_string = string.is_some();
    let Some(container) = string.or_else(|| {
        v.iter()
            .map(|e| e.borrow())
            .find(|e| is_root_map(e))
            .map(|e| e.stype.clone())
    }) else {
        return v;
    };
    v.into_iter()
        .filter(|e| e.borrow().rshift == 0)
        .inspect(|e| {
            let same_family = {
                let e = e.borrow();
                if is_string {
                    e.stype.is_string_like()
                } else {
                    is_root_map(&e)
                }
            };
            if !same_family {
                e.borrow_mut().stype = container.clone();
            }
        })
        .collect()
}

type SlotRecords = BTreeMap<(Slot, u8), Vec<(Selector, StorageElement)>>;

#[derive(Default)]
struct DomainSlotRecords {
    persistent: SlotRecords,
    transient: SlotRecords,
    persistent_copied: CopiedReads,
    transient_copied: CopiedReads,
    persistent_packed: PackedWrites,
    transient_packed: PackedWrites,
}

/// Readers of values that went on into a store, by slot and offset.
type CopiedReads = BTreeMap<(Slot, u8), BTreeSet<Selector>>;
type WholeWordWrites = BTreeMap<(Slot, u8), (u8, BTreeSet<Selector>)>;

/// Writers of bytes `[from, to)` of a slot, from packed writes.
type PackedWrites = Vec<(Slot, u8, u8, Selector)>;

pub(crate) struct StorageLayouts {
    pub storage: Vec<StorageRecord>,
    pub transient_storage: Vec<StorageRecord>,
}

fn collect_slot_records(records: &mut DomainSlotRecords, selector: Selector, st: Storage) {
    for (domain, slot, from, to) in st.packed {
        let packed = match domain {
            StorageDomain::Persistent => &mut records.persistent_packed,
            StorageDomain::Transient => &mut records.transient_packed,
        };
        packed.push((slot, from, to, selector));
    }
    for element in st.copied {
        let value = element.borrow();
        let Some(slot) = value.slot else {
            continue;
        };
        let copied = match value.domain {
            StorageDomain::Persistent => &mut records.persistent_copied,
            StorageDomain::Transient => &mut records.transient_copied,
        };
        copied
            .entry((slot, value.rshift))
            .or_default()
            .insert(selector);
    }
    for elements in st.loaded.into_values() {
        for element in elements {
            let value = element.borrow();
            let Some(slot) = value.slot else {
                continue;
            };
            let domain_records = match value.domain {
                StorageDomain::Persistent => &mut records.persistent,
                StorageDomain::Transient => &mut records.transient,
            };
            domain_records
                .entry((slot, value.rshift))
                .or_default()
                .push((selector, value.clone()));
        }
    }
}

fn finalize_slot_records(
    slot_records: SlotRecords,
    copied: CopiedReads,
    packed: PackedWrites,
    fallback_selector: Selector,
) -> Vec<StorageRecord> {
    let mut normalized_slot_records = BTreeMap::new();
    let mut grouped_by_slot: BTreeMap<Slot, Vec<_>> = BTreeMap::new();

    for ((slot, offset), entries) in slot_records {
        grouped_by_slot
            .entry(slot)
            .or_default()
            .push((offset, entries));
    }

    for (slot, groups) in grouped_by_slot {
        let flattened: Vec<_> = groups
            .iter()
            .flat_map(|(_, entries)| entries.iter().cloned())
            .collect();

        if looks_like_opaque_bitfield_slot(&flattened) {
            let collapsed_entries = flattened
                .into_iter()
                .map(|(selector, mut entry)| {
                    entry.rshift = 0;
                    entry.stype = StorageType::Base(DynSolType::FixedBytes(32));
                    (selector, entry)
                })
                .collect();
            normalized_slot_records.insert((slot, 0), collapsed_entries);
        } else {
            for (offset, entries) in groups {
                normalized_slot_records.insert((slot, offset), entries);
            }
        }
    }

    let mut records = Vec::with_capacity(normalized_slot_records.len());
    let mut whole_word_writers = BTreeMap::new();
    for ((slot, offset), entries) in normalized_slot_records {
        let mut reads = BTreeSet::new();
        let mut writes = BTreeSet::new();
        let mut whole_writes = BTreeSet::new();
        let mut best_type = StorageType::Base(DynSolType::Uint(256));
        let mut best_score = best_type.get_score();

        for (selector, element) in entries {
            if selector != fallback_selector && (!element.quiet || element.extracted) {
                if element.is_write {
                    writes.insert(selector);
                    if element.whole_word_write {
                        whole_writes.insert(selector);
                    }
                } else {
                    reads.insert(selector);
                }
            }

            let score = element.stype.get_score();
            if score > best_score {
                best_type = element.stype;
                best_score = score;
            }
        }

        // Only for variables the type analysis found: a copied load does not make one.
        if let Some(selectors) = copied.get(&(slot, offset)) {
            reads.extend(selectors.iter().filter(|&&s| s != fallback_selector));
        }

        if !whole_writes.is_empty() {
            let width = match best_type {
                StorageType::Base(DynSolType::Uint(bits) | DynSolType::Int(bits)) => {
                    (bits / 8) as u8
                }
                StorageType::Base(DynSolType::FixedBytes(bytes)) => bytes as u8,
                _ => 0,
            };
            whole_word_writers.insert((slot, offset), (offset.saturating_add(width), whole_writes));
        }
        records.push(StorageRecord {
            slot,
            offset,
            r#type: format!("{best_type:?}"),
            reads: reads.into_iter().collect(),
            writes: writes.into_iter().collect(),
        });
    }

    credit_packed_writes(&mut records, packed, &whole_word_writers, fallback_selector);
    records
}

/// Credits variables starting in the written range. An interior write without a starting
/// variable belongs to a wider field only when another selector stores a typed whole word there.
fn credit_packed_writes(
    records: &mut [StorageRecord],
    packed: PackedWrites,
    whole_word_writers: &WholeWordWrites,
    fallback_selector: Selector,
) {
    for (slot, from, to, selector) in packed {
        if selector == fallback_selector {
            continue;
        }
        let first = records.partition_point(|r| (r.slot, r.offset) < (slot, from));
        let end = records.partition_point(|r| (r.slot, r.offset) < (slot, to));
        let has_whole_word = first == end
            && first > 0
            && records[first - 1].slot == slot
            && whole_word_writers
                .get(&(slot, records[first - 1].offset))
                .is_some_and(|(end, writers)| {
                    to <= *end && writers.iter().any(|&writer| writer != selector)
                });
        let start = first - usize::from(has_whole_word);
        for record in &mut records[start..end] {
            if let Err(at) = record.writes.binary_search(&selector) {
                record.writes.insert(at, selector);
            }
        }
    }
}

pub(crate) fn contract_storage<I, D>(
    code: &[u8],
    functions: I,
    gas_limit: u32,
    dialect: StorageDialect,
) -> StorageLayouts
where
    I: IntoIterator<Item = (Selector, usize, D)>,
    D: AsRef<[DynSolType]>,
{
    let real_gas_limit = if gas_limit == 0 { 4_000_000 } else { gas_limit };

    let mut slot_records = DomainSlotRecords::default();

    let functions: Vec<_> = functions.into_iter().collect();
    let selectors: BTreeSet<Selector> = functions.iter().map(|(sel, _, _)| *sel).collect();
    let mut fallback_selector: Selector = [0xff, 0xff, 0xff, 0xff];
    while selectors.contains(&fallback_selector) {
        let val = u32::from_be_bytes(fallback_selector) - 1;
        fallback_selector = val.to_be_bytes();
    }

    let nfun = functions.len() + 1;
    for (idx, &(selector, _, ref arguments)) in functions.iter().enumerate() {
        if let Some(g) = crate::deadline::global() {
            let now = crate::deadline::now();
            if now >= g {
                crate::deadline::mark_hit();
                break;
            }
            // Fair share of the remaining budget for this function (leftovers roll forward).
            let share = (g - now) / ((nfun - idx) as u64);
            crate::deadline::set_local(Some(now.saturating_add(share.saturating_mul(2))));
        }
        let st = analyze_one_function(
            code,
            selector,
            arguments.as_ref(),
            false,
            real_gas_limit,
            dialect,
        );
        collect_slot_records(&mut slot_records, selector, st);
    }

    crate::deadline::set_local(None);
    let fallback =
        analyze_one_function(code, fallback_selector, &[], true, real_gas_limit, dialect);
    collect_slot_records(&mut slot_records, fallback_selector, fallback);

    StorageLayouts {
        storage: finalize_slot_records(
            slot_records.persistent,
            slot_records.persistent_copied,
            slot_records.persistent_packed,
            fallback_selector,
        ),
        transient_storage: finalize_slot_records(
            slot_records.transient,
            slot_records.transient_copied,
            slot_records.transient_packed,
            fallback_selector,
        ),
    }
}
