//! Static packed-field reads, independent of evmole: a tiny constant/stack evaluator over each
//! straight-line block tracks `sload(S) >> sh` (SHR by a constant or DIV by 2^sh) and records
//! * `(S, sh/8 + o, w)` when that value is masked with one contiguous run of 0xff bytes at o;
//! * `(S, sh/8, 32 - sh/8)` when it is used unmasked (the topmost field of the word; via-IR
//!   only: legacy code can leave a narrower top field unmasked).
//!
//! Only shifted reads (sh > 0) count: an unshifted AND is as often a write's keep-mask.

use alloy_primitives::U256;

#[derive(Clone, Copy)]
enum V {
    U,
    C(U256),
    Ld(u32, u16),
}

/// Byte runs of 0xff in a mask made of whole 0x00/0xff bytes: (offset, width); None if mixed.
fn runs(m: U256) -> Option<Vec<(u8, u8)>> {
    let b = m.to_le_bytes::<32>();
    let mut out = Vec::new();
    let mut i = 0;
    while i < 32 {
        match b[i] {
            0xff => {
                let s = i;
                while i < 32 && b[i] == 0xff {
                    i += 1;
                }
                out.push((s as u8, (i - s) as u8));
            }
            0 => i += 1,
            _ => return None,
        }
    }
    Some(out)
}

/// (shifted reads, unshifted low reads `sload(S) & (2^(8w)-1)` as (S, 0, w)).
pub fn shifted_field_reads(
    code: &[u8],
    allow_top: bool,
) -> (Vec<(u32, u8, u8)>, Vec<(u32, u8, u8)>) {
    let mut out: Vec<(u32, u8, u8)> = Vec::new();
    let mut low: Vec<(u32, u8, u8)> = Vec::new();
    let mut st: Vec<V> = Vec::with_capacity(64);
    let mut i = 0;
    let pop = |st: &mut Vec<V>| st.pop().unwrap_or(V::U);
    let top_use = |v: V, out: &mut Vec<(u32, u8, u8)>| {
        if let V::Ld(s, sh) = v
            && allow_top
            && sh > 0
            && sh % 8 == 0
            && sh < 256
        {
            out.push((s, (sh / 8) as u8, 32 - (sh / 8) as u8));
        }
    };
    while i < code.len() {
        let op = code[i];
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
            0x80..=0x8f => {
                let k = (op - 0x7f) as usize;
                let v = if st.len() >= k {
                    st[st.len() - k]
                } else {
                    V::U
                };
                st.push(v);
            }
            0x90..=0x9f => {
                let k = (op - 0x8f) as usize;
                while st.len() < k + 1 {
                    st.insert(0, V::U);
                }
                let l = st.len();
                st.swap(l - 1, l - 1 - k);
            }
            0x54 => {
                let a = pop(&mut st);
                st.push(match a {
                    V::C(c) if c < U256::from(1u64 << 16) => V::Ld(c.to::<u32>(), 0),
                    _ => V::U,
                });
            }
            0x1b => {
                let s = pop(&mut st);
                let v = pop(&mut st);
                st.push(match (s, v) {
                    (V::C(s), V::C(v)) if s < U256::from(256) => V::C(v << s.to::<usize>()),
                    _ => V::U,
                });
            }
            0x1c => {
                let s = pop(&mut st);
                let v = pop(&mut st);
                st.push(match (s, v) {
                    (V::C(s), V::Ld(sl, sh)) if s < U256::from(256) && s.to::<u16>() % 8 == 0 => {
                        V::Ld(sl, sh + s.to::<u16>())
                    }
                    (V::C(s), V::C(v)) if s < U256::from(256) => V::C(v >> s.to::<usize>()),
                    _ => V::U,
                });
            }
            0x04 => {
                let a = pop(&mut st);
                let c = pop(&mut st);
                st.push(match (a, c) {
                    (V::Ld(sl, sh), V::C(c))
                        if c > U256::ZERO && c.is_power_of_two() && c.bit_len() % 8 == 1 =>
                    {
                        V::Ld(sl, sh + (c.bit_len() - 1) as u16)
                    }
                    (V::C(a), V::C(c)) if c > U256::ZERO => V::C(a / c),
                    _ => V::U,
                });
            }
            0x0a => {
                let a = pop(&mut st);
                let c = pop(&mut st);
                st.push(match (a, c) {
                    (V::C(a), V::C(c)) if c < U256::from(64) => V::C(a.pow(c)),
                    _ => V::U,
                });
            }
            0x03 | 0x01 | 0x02 | 0x17 => {
                let a = pop(&mut st);
                let c = pop(&mut st);
                st.push(match (a, c) {
                    (V::C(a), V::C(c)) => V::C(match op {
                        0x03 => a.wrapping_sub(c),
                        0x01 => a.wrapping_add(c),
                        0x02 => a.wrapping_mul(c),
                        _ => a | c,
                    }),
                    _ => V::U,
                });
            }
            0x19 => {
                let a = pop(&mut st);
                st.push(match a {
                    V::C(a) => V::C(!a),
                    _ => V::U,
                });
            }
            0x16 => {
                let mut a = pop(&mut st);
                let mut c = pop(&mut st);
                if let V::C(_) = a {
                    std::mem::swap(&mut a, &mut c);
                }
                match (a, c) {
                    (V::Ld(sl, sh), V::C(m)) => {
                        if sh > 0
                            && sh % 8 == 0
                            && sh < 256
                            && let Some(r) = runs(m)
                            && r.len() == 1
                        {
                            let (o, w) = r[0];
                            let off = o as u16 + sh / 8;
                            if off + w as u16 <= 32 {
                                out.push((sl, off as u8, w));
                            }
                        } else if sh == 0
                            && let Some(r) = runs(m)
                            && r.len() == 1
                            && r[0].0 == 0
                            && r[0].1 < 32
                        {
                            low.push((sl, 0, r[0].1));
                        }
                        st.push(V::U);
                    }
                    (V::C(a), V::C(c)) => st.push(V::C(a & c)),
                    _ => st.push(V::U),
                }
            }
            // Block boundaries: forget the stack.
            // A shifted load left on the stack at a JUMP is an internal call's argument (unmasked).
            0x56 => {
                {
                    pop(&mut st);
                    for v in st.drain(..) {
                        top_use(v, &mut out);
                    }
                }
                st.clear();
            }
            0x5b | 0x57 | 0x00 | 0xf3 | 0xfd | 0xfe | 0xff => st.clear(),
            // No inputs, one output.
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
            | 0x5a => st.push(V::U),
            _ => {
                let (a, r) = match op {
                    0x15 | 0x51 | 0x35 => (1, 1),
                    0x10..=0x14 | 0x18 | 0x1a | 0x1d | 0x05..=0x07 | 0x20 => (2, 1),
                    0x08 | 0x09 => (3, 1),
                    0x52 | 0x55 => (2, 0),
                    0x50 => (1, 0),
                    0x0b => {
                        pop(&mut st);
                        pop(&mut st);
                        st.push(V::U);
                        continue;
                    }
                    _ => {
                        st.clear();
                        continue;
                    }
                };
                for _ in 0..a {
                    let v = pop(&mut st);
                    top_use(v, &mut out);
                }
                for _ in 0..r {
                    st.push(V::U);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    low.sort_unstable();
    low.dedup();
    (out, low)
}
