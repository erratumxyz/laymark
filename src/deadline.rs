//! Budget for one request: analysis loops poll `expired()` and stop early.
//!
//! The budget is either wall-clock time or a count of polls ("steps": one per interpreted EVM
//! instruction across the passes, one per loop iteration in the Vyper reader, and one per
//! iteration of the string scan or hashing pass once past its floor). Both are read through one
//! monotonic clock so the passes that divide the remaining budget between functions work the same
//! in either mode. A step budget does not depend on the machine, so the same input and the same
//! budget give the same output.
use std::cell::Cell;
use std::time::Instant;

/// How much work one analysis may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    /// Wall-clock milliseconds.
    Millis(u64),
    /// Steps of work (about one per interpreted instruction).
    Steps(u64),
}

#[derive(Clone, Copy)]
enum Clock {
    Time(Instant),
    Steps,
}

thread_local! {
    static CLOCK: Cell<Clock> = const { Cell::new(Clock::Steps) };
    static GLOBAL: Cell<Option<u64>> = const { Cell::new(None) };
    static LOCAL: Cell<Option<u64>> = const { Cell::new(None) };
    static TICK: Cell<u64> = const { Cell::new(0) };
    static HIT: Cell<bool> = const { Cell::new(false) };
}

/// Starts the budget of one analysis on this thread.
pub fn start(budget: Budget) {
    let (clock, limit) = match budget {
        Budget::Millis(ms) => (
            Clock::Time(Instant::now()),
            ms.saturating_mul(1_000_000), // nanoseconds
        ),
        Budget::Steps(n) => (Clock::Steps, n),
    };
    CLOCK.with(|c| c.set(clock));
    GLOBAL.with(|g| g.set(Some(limit)));
    LOCAL.with(|g| g.set(None));
    TICK.with(|t| t.set(0));
    HIT.with(|h| h.set(false));
}

/// Removes the budget (for tests that run the passes directly).
#[cfg(test)]
pub fn clear() {
    GLOBAL.with(|g| g.set(None));
    LOCAL.with(|g| g.set(None));
}

/// The budget spent so far, in the clock's unit (nanoseconds or steps).
pub fn now() -> u64 {
    match CLOCK.with(|c| c.get()) {
        Clock::Time(t0) => u64::try_from(t0.elapsed().as_nanos()).unwrap_or(u64::MAX),
        Clock::Steps => TICK.with(|t| t.get()),
    }
}

/// The end of the whole budget, in the clock's unit.
pub fn global() -> Option<u64> {
    GLOBAL.with(|g| g.get())
}

/// A tighter end for one pass, in the clock's unit.
pub fn set_local(d: Option<u64>) {
    LOCAL.with(|g| g.set(d));
}

/// Records that the budget cut the analysis short, for a caller that stops on its own check.
pub fn mark_hit() {
    HIT.with(|h| h.set(true));
}

/// Whether the budget cut an analysis short since [`start`].
pub fn was_hit() -> bool {
    HIT.with(|h| h.get())
}

/// Cheap poll. A step budget counts every call; a time budget reads the clock once every 64.
#[inline]
pub fn expired() -> bool {
    let t = TICK.with(|t| {
        let v = t.get().wrapping_add(1);
        t.set(v);
        v
    });
    if matches!(CLOCK.with(|c| c.get()), Clock::Time(_)) && t & 63 != 0 {
        return false;
    }
    expired_now()
}

pub fn expired_now() -> bool {
    let now = now();
    let g = GLOBAL.with(|g| g.get());
    let l = LOCAL.with(|g| g.get());
    let e = g.is_some_and(|d| now >= d) || l.is_some_and(|d| now >= d);
    if e {
        HIT.with(|h| h.set(true));
    }
    e
}
