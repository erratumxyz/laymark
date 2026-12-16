//! Storage layout recovery for EVM contracts, from runtime bytecode alone.
//!
//! [`recover`] returns every storage variable it finds: its slot, byte offset, width and kind
//! (scalar, mapping, dynamic array, bytes or string), with the selectors of the functions that
//! read and write it. [`detect_proxy`] says whether the code only forwards to another contract,
//! in which case the layout to ask for is the implementation's.
//!
//! ```
//! // examples/Packed.sol: owner, paused and stamp share slot 0, a mapping sits at slot 2.
//! let code = laymark::hex_decode(include_str!("../examples/Packed.hex").trim()).unwrap();
//! let layout = laymark::recover(&code).unwrap();
//! assert!(!layout.truncated);
//! let vars = layout.variables;
//! assert_eq!((vars[1].offset, vars[1].width), (20, 1)); // bool paused
//! assert_eq!(vars[4].kind, laymark::Kind::Map);
//! ```
//!
//! # Features
//!
//! `cli` (on by default) builds the `laymark` binary, with its RPC client (`ureq`) and MCP
//! server. A library user turns it off with `default-features = false`.

// Style lints the analysis code does not follow.
#![allow(clippy::type_complexity, clippy::needless_range_loop)]

mod arguments;
mod collections;
mod contract_info;
mod control_flow_graph;
mod deadline;
mod evm;
mod metadata;
mod proxy;
mod selectors;
mod state_mutability;
mod storage;
mod utils;

mod arrays;
mod engine;
mod fields;
mod forward;
mod ns_table;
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

/// The variables recovered from one contract.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Layout {
    /// Every variable found, ordered by slot and offset, with readers and writers sorted.
    pub variables: Vec<Variable>,
    /// The budget ran out before the analysis finished, so the variables may be incomplete.
    /// A larger budget (or a larger [`Options::steps`]) can find more.
    pub truncated: bool,
}

/// Why a layout could not be recovered.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// There is no code: an account without code, or an empty input.
    EmptyCode,
    /// The code is longer than [`MAX_CODE_LEN`].
    TooLarge {
        /// The length of the code, in bytes.
        len: usize,
        /// The most laymark reads, in bytes.
        max: usize,
    },
    /// The code is not EVM bytecode: it starts with `0xef`, which EIP-3541 reserves (an EIP-7702
    /// delegation designator or an EOF container).
    NotEvm,
    /// The analysis panicked on this input. This is a bug in laymark; the input is worth
    /// reporting.
    Panic,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::EmptyCode => f.write_str("empty code: there are no bytes to analyse"),
            Error::TooLarge { len, max } => {
                write!(f, "code is {len} bytes, more than the {max} laymark reads")
            }
            Error::NotEvm => f.write_str(
                "not EVM bytecode: it starts with 0xef (an EIP-7702 delegation or an EOF container)",
            ),
            Error::Panic => f.write_str("the analysis failed on this input"),
        }
    }
}

impl std::error::Error for Error {}

/// Analysis options.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Wall-clock budget for the analysis of one contract, in milliseconds. A loaded machine
    /// can finish less in the same time, so two runs can differ on a few contracts.
    pub budget_ms: u64,
    /// A budget counted in steps of work (about one per interpreted instruction) instead of time. When set it replaces
    /// `budget_ms`, and the same version with the same budget gives the same output.
    pub steps: Option<u64>,
}

impl Options {
    /// The defaults: a 40 ms budget, which keeps a bulk run fast. The command line analysing one
    /// contract on its own, and the MCP server, use 2000 ms; set it here with `with_budget_ms`.
    pub fn new() -> Self {
        Options {
            budget_ms: 40,
            steps: None,
        }
    }

    /// Sets the wall-clock budget, in milliseconds (0 counts as 1).
    pub fn with_budget_ms(mut self, ms: u64) -> Self {
        self.budget_ms = ms;
        self
    }

    /// Sets a deterministic budget, in steps of work (about one per interpreted instruction; 0 counts as 1), in place of the
    /// wall-clock one.
    pub fn with_steps(mut self, steps: u64) -> Self {
        self.steps = Some(steps);
        self
    }

    fn budget(&self) -> deadline::Budget {
        match self.steps {
            Some(n) => deadline::Budget::Steps(n.max(1)),
            None => deadline::Budget::Millis(self.budget_ms.max(1)),
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options::new()
    }
}

/// The largest code laymark analyses, in bytes. Deployed runtime code is at most 24,576 bytes
/// (EIP-170).
pub const MAX_CODE_LEN: usize = 128 * 1024;

/// Recovers the storage layout of `code` with the default options.
pub fn recover(code: &[u8]) -> Result<Layout, Error> {
    recover_with(code, &Options::default())
}

/// Recovers the storage layout of `code`.
///
/// Code with no storage variables is `Ok` with an empty list. A budget that runs out is `Ok` with
/// [`Layout::truncated`] set.
pub fn recover_with(code: &[u8], opts: &Options) -> Result<Layout, Error> {
    if code.is_empty() {
        return Err(Error::EmptyCode);
    }
    if code.len() > MAX_CODE_LEN {
        return Err(Error::TooLarge {
            len: code.len(),
            max: MAX_CODE_LEN,
        });
    }
    if code[0] == 0xef {
        return Err(Error::NotEvm);
    }
    let budget = opts.budget();
    std::panic::catch_unwind(|| engine::recover(code, budget))
        .map(|(variables, truncated)| Layout {
            variables,
            truncated,
        })
        .map_err(|_| Error::Panic)
}

/// Recovers the storage layout of `code` as a JSON array of [`Variable`], the format the CLI
/// prints.
pub fn recover_json(code: &[u8], opts: &Options) -> Result<String, Error> {
    let layout = recover_with(code, opts)?;
    Ok(serde_json::to_string(&layout.variables).expect("variables serialize"))
}

pub use forward::{Proxy, ProxyKind, Source, detect_proxy};

/// Vyper's getter-width tables supplied by the caller instead of compiled in, for a build where
/// size matters (the browser playground). Off by default; see the `external-names` feature.
#[cfg(feature = "external-names")]
pub use vyper::{needs_name_tables, set_name_tables};

/// The most bytes a single line of the `--serve` and MCP stdio protocols may hold: a 128 KiB code
/// as hex is 256 KiB, plus room for a JSON envelope. Longer lines are truncated to this.
pub const MAX_LINE: usize = 2 * MAX_CODE_LEN + 1024;

/// What [`read_line_bounded`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// End of input.
    Eof,
    /// A whole line, in the buffer.
    Complete,
    /// A line longer than [`MAX_LINE`]: the buffer holds its first [`MAX_LINE`] bytes and the rest
    /// was read and dropped.
    TooLong,
}

/// Read one line from `r` into `buf` (newline excluded), keeping at most [`MAX_LINE`] bytes and
/// draining the rest of an over-long line from the stream, so an untrusted client cannot force an
/// unbounded allocation with a single line that never ends.
pub fn read_line_bounded<R: std::io::BufRead>(
    r: &mut R,
    buf: &mut String,
) -> std::io::Result<Line> {
    buf.clear();
    let mut kept: Vec<u8> = Vec::new();
    let mut any = false;
    let mut dropped = false;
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
        let take = (MAX_LINE - kept.len()).min(upto);
        kept.extend_from_slice(&avail[..take]);
        dropped |= take < upto;
        match newline {
            Some(i) => {
                r.consume(i + 1);
                *buf = String::from_utf8_lossy(&kept).into_owned();
                return Ok(if dropped {
                    Line::TooLong
                } else {
                    Line::Complete
                });
            }
            None => r.consume(alen),
        }
    }
    if !any {
        return Ok(Line::Eof);
    }
    *buf = String::from_utf8_lossy(&kept).into_owned();
    Ok(if dropped {
        Line::TooLong
    } else {
        Line::Complete
    })
}
