//! Builds the Vyper getter-width tables `w1.bin`, `w20.bin` and `w32.bin` from `src/namedict/words.txt`.
//!
//! `src/vyper.rs` includes the three files from `OUT_DIR`. Each is a sorted list of big-endian 4-byte
//! function selectors; a selector in `w1.bin` belongs to a getter that implies a 1-byte value, in
//! `w20.bin` a 20-byte one (an address), in `w32.bin` a 32-byte one. The steps:
//!
//! 1. The 252 words of `src/namedict/words.txt` are joined with 26 prefixes (`future_`, `total_`,
//!    `is_`, `max_`, and so on), and the lowercase words are joined with each other, which gives
//!    about 600,000 names.
//! 2. A name `n` becomes the first four bytes of `keccak256("n()")`.
//! 3. A name is kept when its naming convention implies a width: `is_*` and `paused` give 1, a role
//!    such as `owner` or `admin` gives 20, and a fee, rate, time, amount or supply gives 32.
//!
//! Nothing here reads a dataset, a network or a file outside the crate. The output sizes and a hash of
//! each file are pinned by a test in `src/vyper.rs`, so a change to this file or the word list that
//! alters a table fails the build's tests.

use sha3::{Digest, Keccak256};
use std::collections::BTreeSet;
use std::{env, fs, path::PathBuf};

const PREFIXES: [&str; 26] = [
    "", "future_", "pending_", "new_", "last_", "next_", "total_", "max_", "min_", "is_",
    "initial_", "admin_", "default_", "current_", "base_", "reward_", "fee_", "old_", "initial",
    "future", "last", "total", "max", "min", "is", "current",
];
/// The prefixes that are also put in front of a joined pair (`a_b`).
const PAIR_PREFIXES: usize = 12;

const ROLE: &[&str] = &[
    "owner",
    "admin",
    "governance",
    "guardian",
    "keeper",
    "keepers",
    "manager",
    "management",
    "operator",
    "receiver",
    "recipient",
    "treasury",
    "distributor",
    "minter",
    "deployer",
    "creator",
    "strategist",
    "authority",
    "signer",
    "relayer",
    "feeTo",
    "feeToSetter",
    "emergency",
];
const BOOL: &[&str] = &[
    "paused",
    "killed",
    "shutdown",
    "initialized",
    "enabled",
    "active",
    "locked",
];
const NUM: &[&str] = &[
    "fee",
    "fees",
    "rate",
    "rates",
    "time",
    "timestamp",
    "deadline",
    "epoch",
    "delay",
    "period",
    "duration",
    "supply",
    "balance",
    "amount",
    "limit",
    "cap",
    "max",
    "min",
    "nonce",
    "count",
    "counter",
    "index",
    "id",
    "length",
    "size",
    "debt",
    "ratio",
    "factor",
    "multiplier",
    "precision",
    "A",
    "gamma",
    "D",
    "price",
    "prices",
    "profit",
    "apy",
    "apr",
    "interest",
    "threshold",
    "penalty",
    "bonus",
    "weight",
    "checkpoint",
    "slope",
    "bias",
    "shares",
    "assets",
    "totalAssets",
    "totalDebt",
    "totalSupply",
    "depositLimit",
    "maxDebt",
    "minDebt",
    "debtRatio",
    "rateLimit",
    "lastReport",
    "activation",
    "start",
    "end",
    "inflation",
    "emission",
    "emissions",
    "window",
    "cooldown",
    "heartbeat",
    "round",
    "step",
    "adjustment",
    "version",
];

fn is_lower_or_digit(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}

/// Splits one `_`-free piece of a name into words at lower-to-upper changes: `totalAssets` gives
/// `total`, `Assets`; `feeTo` gives `fee`, `To`; a run of capitals (`ETH`, `A`) stays whole.
fn camel_words(p: &str) -> Vec<&str> {
    let b = p.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let upper = b[i].is_ascii_uppercase();
        let j = if upper { i + 1 } else { i };
        if j < b.len() && is_lower_or_digit(b[j]) {
            let mut k = j;
            while k < b.len() && is_lower_or_digit(b[k]) {
                k += 1;
            }
            out.push(&p[i..k]);
            i = k;
            continue;
        }
        if upper {
            let mut k = i;
            while k < b.len() && b[k].is_ascii_uppercase() {
                k += 1;
            }
            // A capital that starts a lowercase word belongs to that word, so give it back.
            let mut m = k;
            while m > i && m < b.len() && b[m].is_ascii_lowercase() {
                m -= 1;
            }
            if m > i {
                out.push(&p[i..m]);
                i = m;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn tokens(name: &str) -> Vec<&str> {
    let mut t = Vec::new();
    for p in name.split('_') {
        let w = camel_words(p);
        if w.is_empty() {
            t.push(p);
        } else {
            t.extend(w);
        }
    }
    t.retain(|x| !x.is_empty());
    t
}

/// The width a getter named `name` implies, or `None` when its name says nothing.
fn width(name: &str) -> Option<u8> {
    let t = tokens(name);
    let last = t.last().copied().unwrap_or(name);
    let lower = last.to_lowercase();
    let b = name.as_bytes();
    let is_camel = b.len() > 2 && name.starts_with("is") && b[2].is_ascii_uppercase();
    if name == "decimals"
        || name.starts_with("is_")
        || is_camel
        || BOOL.contains(&name)
        || (t.len() > 1 && BOOL.contains(&last) && (t[0] == "is" || t[0] == "emergency"))
    {
        Some(1)
    } else if ROLE.contains(&last) || ROLE.contains(&lower.as_str()) {
        Some(20)
    } else if NUM.contains(&last) || NUM.contains(&lower.as_str()) || NUM.contains(&name) {
        Some(32)
    } else {
        None
    }
}

fn names(words: &[&str]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for w in words {
        for p in PREFIXES {
            names.insert(format!("{p}{w}"));
        }
    }
    let core: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !w.contains('_') && w.chars().next().is_some_and(|c| c.is_lowercase()))
        .collect();
    for a in &core {
        for b in &core {
            let mut cap = b.chars();
            let head: String = cap
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .collect();
            names.insert(format!("{a}_{b}"));
            names.insert(format!("{a}{head}{}", cap.as_str()));
            for p in &PREFIXES[..PAIR_PREFIXES] {
                names.insert(format!("{p}{a}_{b}"));
            }
        }
    }
    names.into_iter().collect()
}

fn selector(name: &str) -> u32 {
    let h = Keccak256::digest(format!("{name}()").as_bytes());
    u32::from_be_bytes([h[0], h[1], h[2], h[3]])
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/namedict/words.txt");
    let text = fs::read_to_string("src/namedict/words.txt").expect("read src/namedict/words.txt");
    let mut words: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    words.sort_unstable();
    words.dedup();
    assert_eq!(
        words.len(),
        252,
        "src/namedict/words.txt holds 252 distinct words"
    );

    let (mut w1, mut w20, mut w32) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for n in names(&words) {
        match width(&n) {
            Some(1) => w1.insert(selector(&n)),
            Some(20) => w20.insert(selector(&n)),
            Some(32) => w32.insert(selector(&n)),
            _ => false,
        };
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    for (file, set) in [("w1.bin", w1), ("w20.bin", w20), ("w32.bin", w32)] {
        let bytes: Vec<u8> = set.iter().flat_map(|s| s.to_be_bytes()).collect();
        fs::write(out.join(file), bytes).expect("write table");
    }
}
