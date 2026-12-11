//! One analysis, shared by the command line, `--serve` and the MCP server: recover the layout,
//! notice code that only forwards to another contract, optionally follow it over RPC, and collect
//! the notes a caller needs to read an empty or partial answer correctly.

use laymark::{Options, Proxy, ProxyKind, Source, Variable};

use crate::rpc;

/// A chain the code was read from, so that a proxy's implementation can be read from it too.
pub struct Chain<'a> {
    pub url: &'a str,
    /// The code's address.
    pub address: [u8; 20],
    /// A normalised block ([`rpc::normalize_block`]).
    pub block: &'a str,
}

/// What `--serve` and the MCP server send back for a layout, in this field order.
#[derive(serde::Serialize)]
pub struct Answer<'a> {
    pub variables: &'a [Variable],
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What a caller gets back.
pub struct Report {
    pub variables: Vec<Variable>,
    /// The budget ran out, so the layout may be incomplete.
    pub truncated: bool,
    /// Things to read next to the layout: that the code is a proxy, that it has no storage.
    pub notes: Vec<String>,
}

/// Where the call came from, for how a note names the switch and the other tool.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Cli,
    /// `--serve`: bytecode on stdin, no chain to read from.
    Serve,
    Mcp,
}

impl Surface {
    fn follow(self) -> &'static str {
        match self {
            Surface::Cli | Surface::Serve => "pass --follow-proxy",
            Surface::Mcp => "pass follow_proxy: true",
        }
    }

    fn read_chain(self) -> &'static str {
        match self {
            Surface::Cli => "pass --rpc to read it",
            Surface::Serve => "run laymark --rpc on its address to read it",
            Surface::Mcp => "storage_layout_at can read it",
        }
    }
}

/// How many proxies in a row `follow` walks through.
const MAX_HOPS: usize = 3;

/// The budget for a contract analysed on its own: the command line given code or an address, and
/// the MCP server. Someone is waiting for that one answer, and 2 s lets all but a few large
/// contracts finish (the 40 ms of `--serve` and the library cuts short about half of a typical
/// set). Bulk runs (`--serve`) keep the shorter budget.
pub const SINGLE_BUDGET_MS: u64 = 2000;

/// `implementation()`, the question a beacon answers. The library keeps its own copy for
/// recognising the call in code; this copy is checked by the test below, the library's by its own.
const BEACON_SELECTOR: [u8; 4] = [0x5c, 0x60, 0xda, 0x1b];

fn address_hex(a: &[u8; 20]) -> String {
    format!("0x{}", rpc::hex_of(a))
}

/// A slot as text: leading zeros dropped (`0x2`), and a long one shortened (`0x9016…ac00`).
pub fn short_slot(slot: &str) -> String {
    let h = slot.trim_start_matches("0x").trim_start_matches('0');
    let h = if h.is_empty() { "0" } else { h };
    if h.len() > 12 {
        format!("0x{}…{}", &h[..4], &h[h.len() - 4..])
    } else {
        format!("0x{h}")
    }
}

/// The implementation a proxy forwards to, read from the chain when it is not in the code.
/// `Ok(None)` means it could not be traced or its slot is empty.
fn resolve(chain: &Chain, p: &Proxy) -> Result<Option<[u8; 20]>, String> {
    let target = match &p.source {
        None => return Ok(None),
        Some(Source::Fixed(a)) => rpc::parse_address(a)?,
        Some(Source::Slot { slot, offset }) => {
            let word = rpc::get_storage_at(chain.url, &chain.address, slot, chain.block)?;
            let off = usize::from(*offset);
            let Some(bytes) =
                word.get(32usize.saturating_sub(off + 20)..32usize.saturating_sub(off))
            else {
                return Ok(None);
            };
            let a: [u8; 20] = bytes
                .try_into()
                .map_err(|_| "bad storage offset".to_string())?;
            if a == [0; 20] {
                return Ok(None);
            }
            a
        }
        // A kind of source this version does not know.
        Some(_) => return Ok(None),
    };
    if p.kind == ProxyKind::Beacon {
        let w = rpc::call_word(chain.url, &target, &BEACON_SELECTOR, chain.block)?;
        let a: [u8; 20] = w[12..].try_into().expect("20 bytes");
        return Ok((a != [0; 20]).then_some(a));
    }
    Ok(Some(target))
}

/// What the code of a proxy says about its implementation when nothing is read from a chain.
fn fixed_target(p: &Proxy) -> Option<[u8; 20]> {
    match &p.source {
        Some(Source::Fixed(a)) if p.kind != ProxyKind::Beacon => rpc::parse_address(a).ok(),
        _ => None,
    }
}

/// The note for a proxy that was not followed.
fn looks_like(p: &Proxy, target: Option<[u8; 20]>, on_chain: bool, s: Surface) -> String {
    let kind = p.kind;
    if let Some(t) = target {
        let tail = if on_chain {
            format!("rerun on it or {}", s.follow())
        } else {
            "analyse that contract's code instead".to_string()
        };
        return format!(
            "looks like {kind}; implementation {}; {tail}",
            address_hex(&t)
        );
    }
    if p.kind == ProxyKind::Diamond {
        return format!(
            "looks like {kind}: it picks a target per function selector, so there is no single \
implementation to follow"
        );
    }
    match (&p.source, on_chain) {
        (Some(Source::Slot { slot, .. }), true) if p.kind == ProxyKind::Beacon => format!(
            "looks like {kind}, but its beacon (slot {}) is empty or names no implementation",
            short_slot(slot)
        ),
        (Some(Source::Slot { slot, .. }), true) => format!(
            "looks like {kind}, but its implementation slot {} is empty or not an address",
            short_slot(slot)
        ),
        (Some(Source::Slot { slot, .. }), false) if p.kind == ProxyKind::Beacon => format!(
            "looks like {kind}; its beacon address is in storage slot {}, which names the \
implementation, so {}",
            short_slot(slot),
            s.read_chain()
        ),
        (Some(Source::Slot { slot, .. }), false) => format!(
            "looks like {kind}; its implementation address is in storage slot {}, so {}",
            short_slot(slot),
            s.read_chain()
        ),
        (Some(Source::Fixed(beacon)), true) if p.kind == ProxyKind::Beacon => {
            format!("looks like {kind}, but its beacon {beacon} names no implementation")
        }
        (Some(Source::Fixed(beacon)), false) if p.kind == ProxyKind::Beacon => format!(
            "looks like {kind}; its beacon {beacon} names the implementation, so {}",
            s.read_chain()
        ),
        _ => format!("looks like {kind}; laymark could not trace where it forwards to"),
    }
}

/// Recovers the layout of `code`, which was read from `chain` when that is given.
///
/// A proxy is reported in a note; with `follow` (which needs a chain) its implementation is read
/// and analysed instead, up to three proxies deep.
pub fn analyze(
    mut code: Vec<u8>,
    opts: &Options,
    chain: Option<&Chain>,
    follow: bool,
    surface: Surface,
) -> Result<Report, String> {
    let mut notes = Vec::new();
    // The code analysed is a proxy that was not followed: its own layout is rightly nearly empty.
    let mut stopped_at_proxy = false;
    let mut here = chain.map(|c| c.address);
    for hop in 0..=MAX_HOPS {
        let Some(p) = laymark::detect_proxy(&code) else {
            break;
        };
        let live = chain.zip(here).map(|(c, address)| Chain {
            url: c.url,
            address,
            block: c.block,
        });
        let target = match &live {
            Some(c) => match resolve(c, &p) {
                Ok(t) => t,
                // Resolving only adds a note, so a failed read is reported, not fatal, unless the
                // caller asked to follow.
                Err(e) if !follow => {
                    notes.push(format!(
                        "looks like {}; reading its implementation failed: {e}",
                        p.kind
                    ));
                    stopped_at_proxy = true;
                    break;
                }
                Err(e) => return Err(e),
            },
            None => fixed_target(&p),
        };
        if p.kind == ProxyKind::Eip7702 && !(follow && live.is_some()) {
            let to = target.map(|t| address_hex(&t)).unwrap_or_default();
            return Err(match live {
                Some(_) => format!(
                    "the account is an EIP-7702 wallet that delegates to {to}; rerun on that \
address or {}",
                    surface.follow()
                ),
                None => format!(
                    "the code is an EIP-7702 delegation to {to}, not a contract; analyse that \
address's code instead"
                ),
            });
        }
        if !follow {
            notes.push(looks_like(&p, target, live.is_some(), surface));
            stopped_at_proxy = true;
            break;
        }
        let (Some(live), Some(t)) = (live, target) else {
            notes.push(format!(
                "not followed: {}",
                looks_like(&p, target, true, surface)
            ));
            stopped_at_proxy = true;
            break;
        };
        if hop == MAX_HOPS {
            notes.push(format!("stopped after following {MAX_HOPS} proxies in a row; the last implementation is {}", address_hex(&t)));
            stopped_at_proxy = true;
            break;
        }
        code = rpc::get_code(live.url, &address_hex(&t), live.block)
            .map_err(|e| format!("the proxy's implementation: {e}"))?;
        notes.push(format!(
            "followed {} at {} to its implementation {}",
            p.kind,
            address_hex(&live.address),
            address_hex(&t)
        ));
        here = Some(t);
    }
    let layout = laymark::recover_with(&code, opts).map_err(|e| e.to_string())?;
    // An empty answer from a run that was cut short says nothing about the contract's storage.
    // The `truncated` flag (and the budget note the CLI and MCP add) is what the reader gets.
    if layout.variables.is_empty() && !stopped_at_proxy && !layout.truncated {
        notes.push("no storage variables found".to_string());
    }
    Ok(Report {
        variables: layout.variables,
        truncated: layout.truncated,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::{BEACON_SELECTOR, short_slot};

    #[test]
    fn the_beacon_selector_is_implementation() {
        let hash = alloy_primitives::keccak256("implementation()");
        assert_eq!(&hash.0[..4], &BEACON_SELECTOR);
    }

    #[test]
    fn long_slots_are_shortened() {
        assert_eq!(short_slot("0x1"), "0x1");
        // Leading zeros go, in a note as in the table.
        assert_eq!(short_slot(&format!("0x{:0>64}", "2")), "0x2");
        assert_eq!(short_slot(&format!("0x{:0>64}", "")), "0x0");
        assert_eq!(
            short_slot("0x9016d09d72d40fdae2fd8ceac6b6234c7706214fd39c1cd1e609a0528c199300"),
            "0x9016…9300"
        );
    }
}
