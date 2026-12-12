# Data in `src/`

Everything here was made by us. None of it comes from a third party, so none carries another licence: it falls under the repository's own.

## The name tables: `words.txt` and `../../build.rs`

`src/vyper.rs` guesses how wide a Vyper public getter is from its name. It reads three sorted lists of big-endian 4-byte function selectors: a selector in the first list is 1 byte wide (booleans, `decimals`), in the second 20 bytes (addresses, roles), in the third 32 bytes (amounts, times, rates, supplies). They hold no names, only selectors: 46,259, 54,028 and 170,438 of them.

The lists are not stored in the repository. `build.rs` writes them into Cargo's build directory from `words.txt` alone, in a couple of seconds, on every clean build and again whenever `build.rs` or `words.txt` changes. The two files are the whole recipe:

1. `words.txt` has 252 generic getter words (`owner`, `fee`, `paused`, `balance`, `deadline`, `reward`, and so on), one per line, sorted. It is not taken from any dataset or signature database.
2. `build.rs` combines each word with a short set of prefixes (`future_`, `pending_`, `total_`, `max_`, `is_`, `last_`, and a few more) and combines the lowercase words with each other, which gives about 600,000 names.
3. Each name `n` becomes the first four bytes of `keccak256("n()")`.
4. A name is kept when its naming convention implies a width: `is_*` and `paused` give 1, a role such as `owner` or `admin` gives 20, and a fee, rate, time, amount or supply gives 32. The kept selectors are sorted, with duplicates dropped, and written one file per width.

To look at the output, build once and find `w1.bin`, `w20.bin` and `w32.bin` with `find target -name 'w*.bin'`.

The test `namedict_tables_are_the_pinned_ones` in `src/vyper.rs` pins each table by its selector count, its strict ordering and the keccak256 of its bytes, and CI runs it as its own step, so a change to `words.txt` or `build.rs` that alters a single byte fails the build. These are the pinned values, with the SHA-256 of the same bytes for checking with a standard tool. The tables are byte for byte the files that releases 0.1.0 to 0.1.4 shipped as `w1.bin`, `w20.bin` and `w32.bin`:

| Table | Selectors | Bytes | SHA-256 | keccak256 |
| --- | ---: | ---: | --- | --- |
| `w1` | 46,259 | 185,036 | `9f40c67e8787b6d90da7f3056b70a9f7d3fd53967a46d568dc8e7f7f03f0788e` | `b4e1e2b6ad689afdcba0cfa1d269bf7cd25448c4c4b0edcad04e5c0f1b7cb2ba` |
| `w20` | 54,028 | 216,112 | `045327542d8aff43fd9222240f4aaf5791323b9ef5eb0bfb7683b18a73c69052` | `0b7220c9417b8c0fa2662800184e21214e8625150c4ca506499abf23df17ec34` |
| `w32` | 170,438 | 681,752 | `1ecaffc8cea9d9a0d6471a78be153dc60c4e85b3fa726da5884634a011e9a006` | `217e4d80df465d4a1581f29be8f582e6d2142a137389c2bd0dd2d84ab32ef5dd` |

## `../false_positive_slots.txt`

Hash-like constants that the analysis can read as hashed storage slots but that are not declared variables, one 32-byte value per line in hex with a comment saying what it is. `src/engine.rs` ignores them. The comments are in that file. The rules that cover the other values that used to be listed, and the measured effect of the whole list, are in the "About the false-positive list" section of [`benchmark/REPORT.md`](../../benchmark/REPORT.md).
