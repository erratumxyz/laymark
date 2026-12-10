//! Wall-clock budget for one request: analysis loops poll `expired()` and stop early.
use std::cell::Cell;
use std::time::Instant;

thread_local! {
    static GLOBAL: Cell<Option<Instant>> = const { Cell::new(None) };
    static LOCAL: Cell<Option<Instant>> = const { Cell::new(None) };
    static TICK: Cell<u32> = const { Cell::new(0) };
    static HIT: Cell<bool> = const { Cell::new(false) };
}

pub fn set_global(d: Option<Instant>) {
    GLOBAL.with(|g| g.set(d));
    LOCAL.with(|g| g.set(None));
    HIT.with(|h| h.set(false));
}

pub fn global() -> Option<Instant> {
    GLOBAL.with(|g| g.get())
}

pub fn set_local(d: Option<Instant>) {
    LOCAL.with(|g| g.set(d));
}

pub fn was_hit() -> bool {
    HIT.with(|h| h.get())
}

/// Cheap poll: reads the clock once every 64 calls.
#[inline]
pub fn expired() -> bool {
    let t = TICK.with(|t| {
        let v = t.get().wrapping_add(1);
        t.set(v);
        v
    });
    if t & 63 != 0 {
        return false;
    }
    expired_now()
}

pub fn expired_now() -> bool {
    let now = Instant::now();
    let g = GLOBAL.with(|g| g.get());
    let l = LOCAL.with(|g| g.get());
    let e = g.is_some_and(|d| now >= d) || l.is_some_and(|d| now >= d);
    if e {
        HIT.with(|h| h.set(true));
    }
    e
}
