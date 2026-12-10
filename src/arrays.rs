//! Fixed-size storage arrays, read from the bytecode. The labels expand `T[N]` into N element
//! variables (base + i / per, offset (i % per) * w). A symbolic stack over straight-line code
//! (kept across `JUMPI INVALID JUMPDEST`, legacy's bounds-check continuation) tracks an index
//! value i bounded by `i < N` (LT/GT against a constant), `i / per` (DIV or SHR), and
//! `base + i` or `base + i / per`; reaching SLOAD/SSTORE (or, for packed arrays only, a JUMP to
//! a via-IR helper) names an array (base, N, per).

use std::collections::HashMap;

use alloy_primitives::U256;

#[derive(Clone, Copy)]
enum V {
    C(U256),
    S(u32),
    Div(u32, u32),
    Arr(u32, u32, u32),
    /// index * stride (struct elements)
    Mul(u32, u32),
    /// base + index * stride (+ member)
    SArr(u32, u32, u32),
}

/// (word/packed arrays (base, n, per), struct arrays (base, n, stride)).
pub fn fixed_arrays(code: &[u8]) -> (Vec<(u32, u32, u32)>, Vec<(u32, u32, u32)>) {
    let mut st: Vec<V> = Vec::with_capacity(64);
    let mut nid: u32 = 0;
    let mut bound: HashMap<u32, U256> = HashMap::new();
    let mut found: Vec<(u32, u32, u32, bool)> = Vec::new();
    let mut prev: [u8; 3] = [0; 3];
    // A forward JUMPI's stack, restored at its target (bounds check `JUMPI <panic call> JUMPDEST`).
    let mut saved: Option<(usize, Vec<V>)> = None;
    let mut sfound: Vec<(u32, u32, u32)> = Vec::new();
    // Total stack entries this scan will clone at forward JUMPIs. Real contracts clone a few
    // thousand; the cap only stops crafted push-heavy code from making the scan quadratic.
    let mut clone_budget: usize = 1 << 22;
    let mut i = 0;
    macro_rules! fresh {
        () => {{
            nid += 1;
            V::S(nid)
        }};
    }
    macro_rules! pop {
        () => {
            match st.pop() {
                Some(v) => v,
                None => fresh!(),
            }
        };
    }
    while i < code.len() {
        let op = code[i];
        prev = [prev[1], prev[2], op];
        if (0x60..=0x7f).contains(&op) {
            let n = (op - 0x5f) as usize;
            let end = (i + 1 + n).min(code.len());
            let mut buf = [0u8; 32];
            let imm = &code[i + 1..end];
            buf[32 - n..32 - n + imm.len()].copy_from_slice(imm);
            st.push(V::C(U256::from_be_bytes(buf)));
            i += n + 1;
            continue;
        }
        i += 1;
        match op {
            0x5f => st.push(V::C(U256::ZERO)),
            0x5b => {
                if prev[0] == 0x57 && prev[1] == 0xfe {
                } else if let Some((t, s)) = &saved
                    && *t == i - 1
                {
                    st = s.clone();
                } else {
                    st.clear();
                }
            }
            0x57 => {
                let t = pop!();
                pop!();
                if let V::C(t) = t
                    && t > U256::from(i - 1)
                    && t <= U256::from(i + 24)
                    && st.len() <= clone_budget
                {
                    clone_budget -= st.len();
                    saved = Some((t.to::<usize>(), st.clone()));
                }
            }
            0xfe => {}
            0x56 => {
                pop!();
                for v in &st {
                    if let V::Arr(b, id, per) = *v {
                        found.push((b, id, per, true));
                    }
                }
                st.clear();
            }
            0x00 | 0xf3 | 0xfd | 0xff => st.clear(),
            0x80..=0x8f => {
                let k = (op - 0x7f) as usize;
                let v = if st.len() >= k {
                    st[st.len() - k]
                } else {
                    fresh!()
                };
                st.push(v);
            }
            0x90..=0x9f => {
                let k = (op - 0x8f) as usize;
                while st.len() < k + 1 {
                    let f = fresh!();
                    st.insert(0, f);
                }
                let l = st.len();
                st.swap(l - 1, l - 1 - k);
            }
            0x01..=0x07 | 0x0a | 0x0b | 0x10..=0x14 | 0x16..=0x18 | 0x1a..=0x1d | 0x20 => {
                let a = pop!();
                let c = pop!();
                if let (V::C(x), V::C(y)) = (a, c) {
                    let r = match op {
                        0x01 => Some(x.wrapping_add(y)),
                        0x02 => Some(x.wrapping_mul(y)),
                        0x03 => Some(x.wrapping_sub(y)),
                        0x04 => Some(if y.is_zero() { U256::ZERO } else { x / y }),
                        0x06 => Some(if y.is_zero() { U256::ZERO } else { x % y }),
                        0x0a if y < U256::from(300) => Some(x.pow(y)),
                        0x1b => Some(if x < U256::from(256) {
                            y << x.to::<usize>()
                        } else {
                            U256::ZERO
                        }),
                        0x1c => Some(if x < U256::from(256) {
                            y >> x.to::<usize>()
                        } else {
                            U256::ZERO
                        }),
                        0x16 => Some(x & y),
                        0x17 => Some(x | y),
                        0x18 => Some(x ^ y),
                        _ => None,
                    };
                    match r {
                        Some(r) => st.push(V::C(r)),
                        None => st.push(fresh!()),
                    }
                    continue;
                }
                let mut r: Option<V> = None;
                match (op, a, c) {
                    (0x10, V::S(id), V::C(n)) => {
                        bound.insert(id, n);
                    }
                    (0x11, V::C(n), V::S(id)) => {
                        bound.insert(id, n);
                    }
                    (0x04, V::S(id), V::C(p)) if p > U256::from(1) && p <= U256::from(32) => {
                        r = Some(V::Div(id, p.to::<u32>()));
                    }
                    (0x1c, V::C(s), V::S(id)) if s >= U256::from(1) && s <= U256::from(5) => {
                        r = Some(V::Div(id, 1 << s.to::<u32>()));
                    }
                    (0x02, _, _) => {
                        for (p, q) in [(a, c), (c, a)] {
                            if let (V::S(id), V::C(k)) = (p, q)
                                && k > U256::from(1)
                                && k <= U256::from(64)
                            {
                                r = Some(V::Mul(id, k.to::<u32>()));
                            }
                        }
                    }
                    (0x01, _, _) => {
                        for (p, q) in [(a, c), (c, a)] {
                            if let V::C(b) = q
                                && b < U256::from(1u64 << 16)
                            {
                                let b = b.to::<u32>();
                                match p {
                                    V::S(id) => r = Some(V::Arr(b, id, 1)),
                                    V::Div(id, per) => r = Some(V::Arr(b, id, per)),
                                    V::Mul(id, k) => r = Some(V::SArr(b, id, k)),
                                    V::SArr(b0, id, k) => r = Some(V::SArr(b0 + b, id, k)),
                                    _ => {}
                                }
                            }
                        }
                    }
                    _ => {}
                }
                match r {
                    Some(v) => st.push(v),
                    None => st.push(fresh!()),
                }
            }
            0x54 | 0x55 => {
                let a = pop!();
                if let V::Arr(b, id, per) = a {
                    found.push((b, id, per, false));
                }
                if let V::SArr(b, id, k) = a {
                    sfound.push((b, id, k));
                }
                if op == 0x55 {
                    pop!();
                } else {
                    st.push(fresh!());
                }
            }
            _ => {
                let (a, r) = match op {
                    0x15 | 0x19 | 0x51 | 0x35 | 0x31 | 0x3b | 0x3f | 0x40 | 0x5c => (1, 1),
                    0x52 | 0x53 | 0x5d => (2, 0),
                    0x50 => (1, 0),
                    0x08 | 0x09 => (3, 1),
                    0x37 | 0x39 | 0x3e | 0x5e => (3, 0),
                    0xf1 => (7, 1),
                    0xfa | 0xf4 => (6, 1),
                    0xa0..=0xa4 => ((op - 0xa0) as usize + 2, 0),
                    0x30
                    | 0x32
                    | 0x33
                    | 0x34
                    | 0x36
                    | 0x38
                    | 0x3a
                    | 0x3d
                    | 0x41..=0x48
                    | 0x58
                    | 0x59
                    | 0x5a => (0, 1),
                    _ => {
                        st.clear();
                        continue;
                    }
                };
                for _ in 0..a {
                    pop!();
                }
                for _ in 0..r {
                    st.push(fresh!());
                }
            }
        }
    }
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    for (b, id, per, via_jump) in found {
        // A word-per-slot index reaching a JUMP is as often a loop counter as an array slot.
        if via_jump && per == 1 {
            continue;
        }
        if let Some(n) = bound.get(&id)
            && *n > U256::from(1)
            && *n <= U256::from(4096)
        {
            out.push((b, n.to::<u32>(), per));
        }
    }
    out.sort_unstable();
    out.dedup();
    // Struct arrays: member accesses base + i*stride + k; the array starts at the lowest base
    // among accesses with the same bound and stride that lie within one stride of each other.
    let mut sa: Vec<(u32, u32, u32)> = Vec::new();
    for (b, id, k) in sfound {
        if let Some(n) = bound.get(&id)
            && *n > U256::from(1)
            && *n <= U256::from(1024)
        {
            sa.push((n.to::<u32>(), k, b));
        }
    }
    sa.sort_unstable();
    sa.dedup();
    let mut souts: Vec<(u32, u32, u32)> = Vec::new();
    let mut j = 0;
    while j < sa.len() {
        let (n, k, b0) = sa[j];
        let mut last = b0;
        j += 1;
        while j < sa.len() && sa[j].0 == n && sa[j].1 == k && sa[j].2 < b0 + k {
            last = sa[j].2;
            j += 1;
        }
        let _ = last;
        souts.push((b0, n, k));
    }
    (out, souts)
}
