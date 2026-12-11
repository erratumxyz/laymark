# Data files in `src/`

All four were made by us. None comes from a third party, so none carries another licence: they fall under the repository's own.

## `w1.bin`, `w20.bin`, `w32.bin`

Sorted lists of big-endian 4-byte function selectors. `src/vyper.rs` reads them to guess how wide a Vyper public getter is from its name: a selector in `w1.bin` is 1 byte wide (booleans, `decimals`), in `w20.bin` 20 bytes (addresses, roles), in `w32.bin` 32 bytes (amounts, times, rates, supplies). They hold no names, only selectors, and there are 46,259, 54,028 and 170,438 of them.

How they were built:

1. A list of 252 generic getter words (`owner`, `fee`, `paused`, `totalSupply`, `deadline`, `reward`, and so on) is the starting point. It is not taken from any dataset or signature database.
2. Each word was combined with a short set of prefixes (`future_`, `pending_`, `total_`, `max_`, `is_`, `last_`, and a few more), and the lowercase words were combined with each other, which gives about 600,000 names.
3. Each name `n` became the first four bytes of `keccak256("n()")`.
4. A name was kept when its naming convention implies a width: `is_*` and `paused` give 1, a role such as `owner` or `admin` gives 20, and a fee, rate, time, amount or supply gives 32. The kept selectors were sorted and written, one file per width.

## `../large_blacklist.txt`

39 32-byte values, one per line in hex. The analysis can read a large constant in the code (a hash or a packed constant, say) as if it were a hashed storage slot. These are the recurring false positives, which `src/engine.rs` ignores. We collected them while developing laymark.
