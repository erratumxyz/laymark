//! The browser end of laymark: a few functions with a plain C interface, so the page needs no
//! bindgen glue. Bytes go in through [`lm_alloc`]; every answer is JSON in a buffer that
//! [`lm_out`] points to and the returned length sizes.
//!
//! The wasm target has no clock, so the analysis always runs on a step budget, never a time one.

use std::cell::RefCell;

use laymark::Options;

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Steps allowed for one contract. About as much work as the command line does in its 2 s budget.
const STEPS: u64 = 20_000_000;

fn answer(json: String) -> usize {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        *o = json.into_bytes();
        o.len()
    })
}

/// A buffer of `len` bytes for the page to write into.
#[unsafe(no_mangle)]
pub extern "C" fn lm_alloc(len: usize) -> *mut u8 {
    // A boxed slice has exactly `len` bytes, which `lm_free` relies on to give them back.
    Box::into_raw(vec![0u8; len.max(1)].into_boxed_slice()).cast::<u8>()
}

/// Frees a buffer from [`lm_alloc`].
///
/// # Safety
/// `ptr` and `len` must be exactly what [`lm_alloc`] was given and returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lm_free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller passes the pointer `lm_alloc` returned and the length it was given.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len.max(1))) });
}

/// Where the last answer starts.
#[unsafe(no_mangle)]
pub extern "C" fn lm_out() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

/// Whether `len` bytes of code at `ptr` are Vyper and the name tables have not been loaded, so an
/// answer would lack them. Fetch `names.bin`, pass it to [`lm_set_names`], then recover.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lm_needs_names(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: the caller guarantees the range.
    let code = unsafe { std::slice::from_raw_parts(ptr, len) };
    u32::from(laymark::needs_name_tables(code))
}

/// Loads the name tables from `names.bin`: three little-endian u32 lengths, then the `w1`, `w20`
/// and `w32` tables of that many bytes each. Returns 1 when they were taken.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lm_set_names(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: the caller guarantees the range.
    let b = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Some((head, rest)) = b.split_first_chunk::<12>() else {
        return 0;
    };
    let n =
        |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize;
    let (a, b20, c) = (n(0), n(4), n(8));
    if a.checked_add(b20).and_then(|x| x.checked_add(c)) != Some(rest.len()) {
        return 0;
    }
    let (w1, rest) = rest.split_at(a);
    let (w20, w32) = rest.split_at(b20);
    u32::from(laymark::set_name_tables(w1, w20, w32))
}

/// Recovers the layout of `len` bytes of code at `ptr`. The answer is
/// `{"variables": [...], "truncated": bool}` or `{"error": "..."}`.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lm_recover(ptr: *const u8, len: usize) -> usize {
    // SAFETY: the caller guarantees the range.
    let code = unsafe { std::slice::from_raw_parts(ptr, len) };
    let opts = Options::new().with_steps(STEPS);
    let json = match laymark::recover_with(code, &opts) {
        Ok(layout) => serde_json::to_string(&layout),
        Err(e) => serde_json::to_string(&Failure {
            error: e.to_string(),
        }),
    };
    answer(json.expect("an answer serializes"))
}

/// Whether the code only forwards to another contract: the proxy as JSON, or `null`.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lm_proxy(ptr: *const u8, len: usize) -> usize {
    // SAFETY: the caller guarantees the range.
    let code = unsafe { std::slice::from_raw_parts(ptr, len) };
    let proxy = laymark::detect_proxy(code);
    answer(serde_json::to_string(&proxy).expect("a proxy serializes"))
}

#[derive(serde::Serialize)]
struct Failure {
    error: String,
}
