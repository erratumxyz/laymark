//! Detects code that forwards its calls to another contract, so that a caller who gets an empty
//! layout from a proxy is told where the real code is.
//!
//! Two kinds of evidence, in this order: the exact EIP-1167 minimal-proxy and EIP-7702
//! delegation byte patterns, and a symbolic run of the fallback (the same probe that finds the
//! DELEGATECALL target and where it comes from). A contract that merely names a standard slot
//! and uses DELEGATECALL somewhere, like a UUPS implementation, is not a proxy.

use alloy_primitives::hex;

use crate::proxy::{ProxySource, ProxyValue, StorageRef, contract_proxy};

/// `bytes32(uint256(keccak256("eip1967.proxy.implementation")) - 1)`.
pub const EIP1967_IMPLEMENTATION_SLOT: [u8; 32] =
    hex!("360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc");
/// `bytes32(uint256(keccak256("eip1967.proxy.beacon")) - 1)`. Beacons are found by the
/// `implementation()` call, so only the tests name this slot.
#[cfg(test)]
const EIP1967_BEACON_SLOT: [u8; 32] =
    hex!("a3f0ad74e5423aebfd80d3ef4346578335a9a72aeaee59ff6cb3582b35133d50");
/// `keccak256("PROXIABLE")`, the EIP-1822 slot.
pub const EIP1822_SLOT: [u8; 32] =
    hex!("c5f16f0fcc639fa48a6947836d9850f504798523bf8c9a3a87d5876cf622bcf7");
/// `keccak256("org.zeppelinos.proxy.implementation")`, OpenZeppelin's slot before EIP-1967 (USDC).
pub const OPENZEPPELIN_SLOT: [u8; 32] =
    hex!("7050c9e0f4ca769c69bd3a8ef740bc37934f8e2c036e5a723fd8ee048ed3f8c3");
/// `implementation()`, what a beacon is asked.
const BEACON_SELECTOR: [u8; 4] = hex!("5c60da1b");

/// The kind of forwarding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProxyKind {
    /// An EIP-1167 minimal proxy (a clone): the implementation is in the code.
    Minimal,
    /// An EIP-1967 proxy: the implementation is in the standard storage slot.
    Eip1967,
    /// An EIP-1822 proxy: the implementation is in the `PROXIABLE` slot.
    Eip1822,
    /// An OpenZeppelin proxy from before EIP-1967 (`org.zeppelinos.proxy.implementation`), as
    /// USDC is.
    OpenZeppelin,
    /// An EIP-1967 beacon proxy: a beacon contract says what the implementation is.
    Beacon,
    /// An EIP-7702 account that delegates to another contract's code.
    Eip7702,
    /// A diamond or router: a different target for each function selector.
    Diamond,
    /// Any other code that DELEGATECALLs its calldata onward.
    Delegatecall,
}

impl std::fmt::Display for ProxyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ProxyKind::Minimal => "an EIP-1167 minimal proxy",
            ProxyKind::Eip1967 => "an EIP-1967 proxy",
            ProxyKind::Eip1822 => "an EIP-1822 proxy",
            ProxyKind::OpenZeppelin => "an OpenZeppelin (pre-EIP-1967) proxy",
            ProxyKind::Beacon => "an EIP-1967 beacon proxy",
            ProxyKind::Eip7702 => "an EIP-7702 delegation",
            ProxyKind::Diamond => "a diamond-style proxy",
            ProxyKind::Delegatecall => "a delegatecall forwarder",
        })
    }
}

/// Where an address that the proxy forwards to comes from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Source {
    /// A fixed address in the code, as 0x-prefixed hex.
    Fixed(String),
    /// An address held in the proxy's own storage: read `slot` (0x-prefixed hex) and take the 20
    /// bytes that start `offset` bytes from the low end of the word.
    Slot {
        /// The 32-byte slot.
        slot: String,
        /// Bytes from the least significant end.
        offset: u8,
    },
}

/// Code that forwards to another contract.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Proxy {
    /// What kind of proxy it is.
    pub kind: ProxyKind,
    /// Where the forwarding target comes from. For [`ProxyKind::Beacon`] the target is the
    /// beacon, which answers `implementation()` with the implementation. `None` when there is no
    /// single target (a diamond) or the probe could not trace it.
    pub source: Option<Source>,
}

fn fixed(a: &[u8]) -> Source {
    let mut word = [0u8; 20];
    word[20 - a.len()..].copy_from_slice(a);
    Source::Fixed(hex::encode_prefixed(word))
}

fn slot_source(r: &StorageRef) -> Source {
    Source::Slot {
        slot: hex::encode_prefixed(r.slot),
        offset: r.offset,
    }
}

/// The implementation of an EIP-1167 minimal proxy, in the canonical form and in the vanity forms
/// that push a shorter address, for the classic and the PUSH0 (EIP-7511) variants.
fn minimal_proxy(code: &[u8]) -> Option<&[u8]> {
    const CLASSIC: ([u8; 9], [u8; 9], [u8; 4]) = (
        hex!("363d3d373d3d3d363d"),
        hex!("5af43d82803e903d91"),
        hex!("57fd5bf3"),
    );
    const PUSH0: ([u8; 8], [u8; 7], [u8; 8]) = (
        hex!("365f5f375f5f365f"),
        hex!("5af43d5f5f3e60"),
        hex!("573d5ffd5b3d5ff3"),
    );
    // PUSHn <address>, n = 1..=20.
    fn take_address(rest: &[u8]) -> Option<(&[u8], &[u8])> {
        let (&push, rest) = rest.split_first()?;
        let n = usize::from(push.checked_sub(0x5f)?);
        ((1..=20).contains(&n) && rest.len() >= n).then(|| rest.split_at(n))
    }
    if let Some(rest) = code.strip_prefix(&CLASSIC.0)
        && let Some((addr, rest)) = take_address(rest)
        && let Some(rest) = rest.strip_prefix(&CLASSIC.1)
        && let Some((&p, rest)) = rest.split_first()
        && let Some((&jump, rest)) = rest.split_first()
        && p == 0x60
        && rest.starts_with(&CLASSIC.2)
        && usize::from(jump) + (20 - addr.len()) == 0x2b
    {
        return Some(addr);
    }
    if let Some(rest) = code.strip_prefix(&PUSH0.0)
        && let Some((addr, rest)) = take_address(rest)
        && let Some(rest) = rest.strip_prefix(&PUSH0.1)
        && let Some((&jump, rest)) = rest.split_first()
        && rest.starts_with(&PUSH0.2)
        && usize::from(jump) + (20 - addr.len()) == 0x29
    {
        return Some(addr);
    }
    None
}

fn kind_of_slot(slot: &[u8; 32]) -> Option<ProxyKind> {
    match *slot {
        EIP1967_IMPLEMENTATION_SLOT => Some(ProxyKind::Eip1967),
        EIP1822_SLOT => Some(ProxyKind::Eip1822),
        OPENZEPPELIN_SLOT => Some(ProxyKind::OpenZeppelin),
        _ => None,
    }
}

fn classify(sources: &[ProxySource]) -> Option<Proxy> {
    // A standard implementation slot names the kind outright.
    for s in sources {
        if let ProxySource::Storage(r) = s
            && r.size == 20
            && let Some(kind) = kind_of_slot(&r.slot)
        {
            return Some(Proxy {
                kind,
                source: Some(slot_source(r)),
            });
        }
    }
    // A beacon: another contract, asked `implementation()` with no arguments.
    for s in sources {
        if let ProxySource::Call {
            address,
            selector: Some(sel),
            args,
        } = s
            && *sel == BEACON_SELECTOR
            && args.is_empty()
        {
            let source = match address {
                ProxyValue::Constant(a) => Some(fixed(a)),
                ProxyValue::Storage(r) => Some(slot_source(r)),
            };
            return Some(Proxy {
                kind: ProxyKind::Beacon,
                source,
            });
        }
    }
    for s in sources {
        if let ProxySource::Address(a) = s {
            return Some(Proxy {
                kind: ProxyKind::Delegatecall,
                source: Some(fixed(a)),
            });
        }
    }
    for s in sources {
        if let ProxySource::Storage(r) = s {
            return Some(Proxy {
                kind: ProxyKind::Delegatecall,
                source: Some(slot_source(r)),
            });
        }
    }
    for s in sources {
        if matches!(s, ProxySource::PerSelector) {
            return Some(Proxy {
                kind: ProxyKind::Diamond,
                source: None,
            });
        }
    }
    // A lookup the probe cannot name still forwards.
    sources.first().map(|_| Proxy {
        kind: ProxyKind::Delegatecall,
        source: None,
    })
}

/// Whether `code` forwards its calls to another contract, and where to.
///
/// Recognises EIP-1167 minimal proxies and EIP-7702 delegations by their bytes, and anything
/// else that DELEGATECALLs the incoming calldata onward from its fallback (EIP-1967 transparent
/// and UUPS proxies, EIP-1822, OpenZeppelin's older slot, beacon proxies, diamonds, hand-written
/// forwarders). It reads no chain state: where the target sits in storage is reported, not
/// resolved.
pub fn detect_proxy(code: &[u8]) -> Option<Proxy> {
    if let Some(addr) = minimal_proxy(code) {
        return Some(Proxy {
            kind: ProxyKind::Minimal,
            source: Some(fixed(addr)),
        });
    }
    if let Some((prefix, addr)) = code.split_last_chunk::<20>()
        && prefix == [0xef, 0x01, 0x00]
    {
        return Some(Proxy {
            kind: ProxyKind::Eip7702,
            source: Some(fixed(addr)),
        });
    }
    // Nothing forwards without a DELEGATECALL, so most contracts stop here.
    if !code.contains(&0xf4) {
        return None;
    }
    let sources = std::panic::catch_unwind(|| contract_proxy(code)).unwrap_or_default();
    classify(&sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy_primitives::keccak256;

    #[test]
    fn slot_constants_match_their_definitions() {
        let minus_one = |name: &str| {
            let mut v = alloy_primitives::U256::from_be_bytes(keccak256(name).0);
            v -= alloy_primitives::U256::from(1);
            v.to_be_bytes::<32>()
        };
        assert_eq!(
            minus_one("eip1967.proxy.implementation"),
            EIP1967_IMPLEMENTATION_SLOT
        );
        assert_eq!(minus_one("eip1967.proxy.beacon"), EIP1967_BEACON_SLOT);
        assert_eq!(keccak256("PROXIABLE").0, EIP1822_SLOT);
        assert_eq!(
            keccak256("org.zeppelinos.proxy.implementation").0,
            OPENZEPPELIN_SLOT
        );
        assert_eq!(&keccak256("implementation()").0[..4], &BEACON_SELECTOR);
    }

    fn clone_code(addr: &str) -> Vec<u8> {
        hex::decode(format!(
            "363d3d373d3d3d363d73{addr}5af43d82803e903d91602b57fd5bf3"
        ))
        .unwrap()
    }

    #[test]
    fn minimal_proxy_forms() {
        let addr = "bebebebebebebebebebebebebebebebebebebebe";
        let p = detect_proxy(&clone_code(addr)).unwrap();
        assert_eq!(p.kind, ProxyKind::Minimal);
        assert_eq!(p.source, Some(Source::Fixed(format!("0x{addr}"))));
        // The vanity form pushes 16 bytes and moves the jump target.
        let short = hex::decode(
            "363d3d373d3d3d363d6fbebebebebebebebebebebebebebebebe5af43d82803e903d91602757fd5bf3",
        )
        .unwrap();
        assert_eq!(
            detect_proxy(&short).unwrap().source,
            Some(Source::Fixed(
                "0x00000000bebebebebebebebebebebebebebebebe".into()
            ))
        );
        // The PUSH0 variant (EIP-7511).
        let push0 = hex::decode(format!(
            "365f5f375f5f365f73{addr}5af43d5f5f3e6029573d5ffd5b3d5ff3"
        ))
        .unwrap();
        assert_eq!(detect_proxy(&push0).unwrap().kind, ProxyKind::Minimal);
        // A clone with a wrong jump target is not the minimal proxy, though it still forwards.
        let mut bad = clone_code(addr);
        bad[33] = 0x2c;
        assert_eq!(detect_proxy(&bad).unwrap().kind, ProxyKind::Delegatecall);
    }

    #[test]
    fn eip7702_delegation() {
        let code = hex::decode("ef0100".to_string() + &"11".repeat(20)).unwrap();
        let p = detect_proxy(&code).unwrap();
        assert_eq!(p.kind, ProxyKind::Eip7702);
        assert_eq!(
            p.source,
            Some(Source::Fixed(format!("0x{}", "11".repeat(20))))
        );
    }

    #[test]
    fn plain_code_is_no_proxy() {
        assert_eq!(detect_proxy(&[]), None);
        assert_eq!(detect_proxy(&[0x00]), None);
        assert_eq!(detect_proxy(&hex::decode("5f5ff3").unwrap()), None);
    }

    /// `PUSH32 slot; SLOAD`, then forward the calldata to it, as a one-slot proxy does.
    fn forward_from(slot: &[u8; 32]) -> Vec<u8> {
        let mut c = vec![0x7f];
        c.extend_from_slice(slot);
        c.push(0x54);
        c.extend(hex::decode("365f5f375f5f365f845af400").unwrap());
        c
    }

    #[test]
    fn standard_slots_name_the_kind() {
        for (slot, kind) in [
            (EIP1967_IMPLEMENTATION_SLOT, ProxyKind::Eip1967),
            (EIP1822_SLOT, ProxyKind::Eip1822),
            (OPENZEPPELIN_SLOT, ProxyKind::OpenZeppelin),
        ] {
            let p = detect_proxy(&forward_from(&slot)).unwrap();
            assert_eq!(p.kind, kind);
            assert_eq!(
                p.source,
                Some(Source::Slot {
                    slot: hex::encode_prefixed(slot),
                    offset: 0
                })
            );
        }
        // Any other slot is a plain delegatecall forwarder that still says where to read.
        let p = detect_proxy(&forward_from(&[0u8; 32])).unwrap();
        assert_eq!(p.kind, ProxyKind::Delegatecall);
    }

    /// Staticcalls `implementation()` on the beacon the push leaves, then delegates the calldata
    /// to the address it answers.
    fn beacon(push_beacon: &str) -> Vec<u8> {
        hex::decode(format!(
            "635c60da1b60e01b6080526020608060046080{push_beacon}5afa50365f5f375f5f365f6080515af400"
        ))
        .unwrap()
    }

    #[test]
    fn fixed_target_forwarder() {
        let code = hex::decode(format!("365f5f375f5f365f73{}5af400", "cd".repeat(20))).unwrap();
        let p = detect_proxy(&code).unwrap();
        assert_eq!(p.kind, ProxyKind::Delegatecall);
        assert_eq!(
            p.source,
            Some(Source::Fixed(format!("0x{}", "cd".repeat(20))))
        );
    }

    #[test]
    fn beacon_proxies() {
        // The beacon address in a storage slot, as OpenZeppelin 4 keeps it.
        let slot_push = format!("7f{}54", hex::encode(EIP1967_BEACON_SLOT));
        let p = detect_proxy(&beacon(&slot_push)).unwrap();
        assert_eq!(p.kind, ProxyKind::Beacon);
        assert_eq!(
            p.source,
            Some(Source::Slot {
                slot: hex::encode_prefixed(EIP1967_BEACON_SLOT),
                offset: 0
            })
        );
        // The beacon address in the code, as OpenZeppelin 5 keeps it (an immutable).
        let p = detect_proxy(&beacon(&format!("73{}", "ab".repeat(20)))).unwrap();
        assert_eq!(p.kind, ProxyKind::Beacon);
        assert_eq!(
            p.source,
            Some(Source::Fixed(format!("0x{}", "ab".repeat(20))))
        );
    }

    #[test]
    fn a_target_packed_beside_other_data_reports_its_offset() {
        // delegatecall(gas, (sload(0) >> 8) & 0xff..ff, ...): the address sits one byte up.
        let code = hex::decode(format!(
            "365f5f375f5f365f5f5460081c73{}165af400",
            "ff".repeat(20)
        ))
        .unwrap();
        let p = detect_proxy(&code).unwrap();
        assert_eq!(p.kind, ProxyKind::Delegatecall);
        assert_eq!(
            p.source,
            Some(Source::Slot {
                slot: format!("0x{}", "00".repeat(32)),
                offset: 1
            })
        );
    }

    #[test]
    fn a_diamond_has_no_single_target() {
        // delegatecall(gas, sload(keccak256(msg.sig . 0)), ...): a facet per selector.
        let code =
            hex::decode("5f3563ffffffff60e01b165f52600160205260405f2054365f5f375f5f365f845af400")
                .unwrap();
        let p = detect_proxy(&code).unwrap();
        assert_eq!(p.kind, ProxyKind::Diamond);
        assert_eq!(p.source, None);
    }

    #[test]
    fn a_contract_that_only_names_the_slot_is_no_proxy() {
        // A UUPS implementation has the EIP-1967 slot and a DELEGATECALL (in upgradeToAndCall),
        // but its fallback does not forward. This one is a real 893-byte build, so it is small
        // enough that a rule keyed on size and the slot constant would call it a proxy.
        let code = hex::decode(include_str!("../tests/fixtures/uups_small.hex").trim()).unwrap();
        assert!(code.windows(32).any(|w| w == EIP1967_IMPLEMENTATION_SLOT));
        assert!(code.contains(&0xf4));
        assert_eq!(detect_proxy(&code), None);
        // Padded to a large contract, it is still not one.
        let mut padded = code.clone();
        padded.resize(8000, 0x5b);
        assert_eq!(detect_proxy(&padded), None);
    }
}
