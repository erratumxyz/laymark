//! Storage layout recovery for EVM contracts, from runtime bytecode alone.
//!
//! [`recover`] returns every storage variable it finds: its slot, byte offset, width and kind
//! (scalar, mapping, dynamic array, bytes or string), with the selectors of the functions that
//! read and write it.
//!
//! ```
//! // examples/Packed.sol: owner, paused and stamp share slot 0, a mapping sits at slot 2.
//! let code = laymark::hex_decode(include_str!("../examples/Packed.hex").trim()).unwrap();
//! let vars = laymark::recover(&code);
//! assert_eq!((vars[1].offset, vars[1].width), (20, 1)); // bool paused
//! assert_eq!(vars[4].kind, laymark::Kind::Map);
//! ```

// Style lints the analysis code does not follow.
#![allow(clippy::type_complexity, clippy::needless_range_loop)]

#[allow(dead_code)]
mod arguments;
#[allow(dead_code)]
mod collections;
#[allow(dead_code)]
mod contract_info;
#[allow(dead_code)]
mod control_flow_graph;
#[allow(dead_code)]
mod deadline;
#[allow(dead_code)]
mod evm;
#[allow(dead_code)]
mod metadata;
#[allow(dead_code)]
mod proxy;
#[allow(dead_code)]
mod selectors;
#[allow(dead_code)]
mod state_mutability;
#[allow(dead_code)]
mod storage;
#[allow(dead_code)]
mod utils;

#[allow(dead_code)]
mod arrays;
mod df_table;
#[allow(dead_code)]
mod engine;
#[allow(dead_code)]
mod fields;
mod ns_table;
#[allow(dead_code)]
mod vyper;
mod vyper_tables;

pub use engine::hex_decode;

pub(crate) use contract_info::{ContractInfoArgs, SelectorDispatch, contract_info};
pub(crate) use metadata::CborMetadata;
pub(crate) use proxy::ProxySource;
pub(crate) use storage::{StorageRecord, take_halved};

pub(crate) type Selector = [u8; 4];
pub(crate) type Address = [u8; 20];
pub(crate) type Word = [u8; 32];
pub(crate) type Slot = [u8; 32];
pub(crate) type StateMutability = alloy_dyn_abi::parser::StateMutability;
pub(crate) type DynSolType = alloy_dyn_abi::DynSolType;

/// What a storage variable holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Kind {
    /// A value type packed into one word (integers, addresses, booleans, fixed bytes).
    Scalar,
    /// A mapping, reported at its base slot.
    Map,
    /// A dynamic array, reported at its length slot.
    DynArray,
    /// `bytes` or `string`.
    Bytes,
}

/// One recovered storage variable.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Variable {
    /// The 32-byte slot, as 0x-prefixed lowercase hex.
    pub slot: String,
    /// Byte offset inside the slot, counted from the least significant byte.
    pub offset: u8,
    /// Width in bytes (32 for mappings, arrays and bytes).
    pub width: u8,
    /// What the variable holds.
    pub kind: Kind,
    /// Selectors of the functions that read it, as 0x-prefixed hex.
    pub readers: Vec<String>,
    /// Selectors of the functions that write it, as 0x-prefixed hex.
    pub writers: Vec<String>,
}

/// Analysis options.
#[derive(Clone, Debug)]
pub struct Options {
    /// Wall-clock budget for the analysis of one contract, in milliseconds.
    pub budget_ms: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options { budget_ms: 40 }
    }
}

/// The largest code laymark analyses, in bytes; longer input gives an empty layout. Deployed
/// runtime code is at most 24,576 bytes (EIP-170).
pub const MAX_CODE_LEN: usize = 128 * 1024;

/// Recovers the storage layout of `code` with the default options.
pub fn recover(code: &[u8]) -> Vec<Variable> {
    recover_with(code, &Options::default())
}

/// Recovers the storage layout of `code`.
pub fn recover_with(code: &[u8], opts: &Options) -> Vec<Variable> {
    serde_json::from_str(&recover_json(code, opts)).unwrap_or_default()
}

/// Recovers the storage layout of `code` as a JSON array, the format the CLI prints.
///
/// The budget is wall-clock time, so a loaded machine can return slightly less than an idle one.
/// A budget of 0 counts as 1 ms.
pub fn recover_json(code: &[u8], opts: &Options) -> String {
    if code.len() > MAX_CODE_LEN {
        return "[]".to_string();
    }
    let budget = opts.budget_ms.max(1);
    let r = std::panic::catch_unwind(|| engine::recover_json(code, budget));
    r.unwrap_or_else(|_| "[]".to_string())
}

/// The most bytes a single line of the `--serve` and MCP stdio protocols may hold: a 128 KiB code
/// as hex is 256 KiB, plus room for a JSON envelope. Longer lines are truncated to this.
pub const MAX_LINE: usize = 2 * MAX_CODE_LEN + 1024;

/// Read one line from `r` into `buf` (newline excluded), keeping at most [`MAX_LINE`] bytes and
/// draining the rest of an over-long line from the stream, so an untrusted client cannot force an
/// unbounded allocation with a single line that never ends. Returns `false` at end of input.
pub fn read_line_bounded<R: std::io::BufRead>(
    r: &mut R,
    buf: &mut String,
) -> std::io::Result<bool> {
    buf.clear();
    let mut kept: Vec<u8> = Vec::new();
    let mut any = false;
    loop {
        let avail = match r.fill_buf() {
            Ok(a) => a,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if avail.is_empty() {
            break; // end of input
        }
        any = true;
        let alen = avail.len();
        let newline = avail.iter().position(|&b| b == b'\n');
        let upto = newline.unwrap_or(alen);
        if kept.len() < MAX_LINE {
            let take = (MAX_LINE - kept.len()).min(upto);
            kept.extend_from_slice(&avail[..take]);
        }
        match newline {
            Some(i) => {
                r.consume(i + 1);
                *buf = String::from_utf8_lossy(&kept).into_owned();
                return Ok(true);
            }
            None => r.consume(alen),
        }
    }
    if any {
        *buf = String::from_utf8_lossy(&kept).into_owned();
    }
    Ok(any)
}
