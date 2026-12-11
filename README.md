<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/banner-dark.png">
    <img src="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/banner-light.png" alt="laymark, by Erratum" width="100%">
  </picture>
</p>

<p align="center">Recovers a contract's storage layout (slot, offset, width, kind, readers and writers) from deployed EVM bytecode.</p>

<p align="center">Built on <a href="https://github.com/cdump/evmole">evmole</a> (MIT licence): its symbolic EVM and function-selector extraction are modified and extended here.</p>

<p align="center">
  <a href="https://github.com/erratumxyz/laymark/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/erratumxyz/laymark/ci.yml?branch=main&style=flat-square&labelColor=141210&color=5D564C"></a>
  <a href="https://github.com/erratumxyz/laymark/releases"><img alt="Release" src="https://img.shields.io/github/v/release/erratumxyz/laymark?style=flat-square&labelColor=141210&color=5D564C"></a>
  <a href="#licence"><img alt="Licence" src="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-5D564C?style=flat-square&labelColor=141210"></a>
</p>

---

Point laymark at a contract's runtime bytecode and it tells you where every variable lives: the slot, the byte offset, the width, the kind, and which functions read and write it. No source, no ABI, no verification needed. It is fast enough (a median of 17 ms a contract on our benchmark) to run over contracts in bulk, including the ones nobody ever verified.

A storage layout is what an indexer reads, what a fork test overrides, what an upgrade has to keep in place, and what a monitor watches. Plenty of contracts holding real value were never verified, and for those the layout is the only map you get. laymark draws it from the code alone, as JSON or a table, from a command line, a Rust library, or an MCP server an agent can call.

## Install

Prebuilt binaries for macOS (Apple silicon and Intel) and Linux (x86_64) are on the [releases page](https://github.com/erratumxyz/laymark/releases/latest). Download the archive for your machine and `SHA256SUMS`, check it, and put `laymark` on your `PATH`:

```sh
shasum -a 256 -c --ignore-missing SHA256SUMS
tar -xJf laymark-aarch64-apple-darwin.tar.xz
sudo install laymark-aarch64-apple-darwin/laymark /usr/local/bin/
laymark --version
```

If macOS refuses a binary you downloaded in a browser, run `xattr -d com.apple.quarantine laymark` on it once.

Or build it from crates.io (Rust 1.90 or newer):

```sh
cargo install --locked laymark
```

A clone (`cargo install --locked --path .`) also gives you the benchmark below.

## Use it

Read a live contract through any JSON-RPC endpoint. Here is WETH on Ethereum:

```console
$ laymark --table --rpc https://ethereum-rpc.publicnode.com 0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2
slot  offset  width  kind       readers  writers
0x0        0     32  bytes            1        0
0x1        0     32  bytes            1        0
0x2        0      1  scalar           1        0
0x3        0     32  map              5        4
0x4        0     32  map              3        3
```

Or hand it bytecode directly, as hex, `@file`, or `-` for stdin. Without `--table` you get JSON, with the full selector lists:

```console
$ laymark @examples/Packed.hex
[{"slot":"0x0000…0000","offset":0,"width":20,"kind":"scalar","readers":["0x3825d828",…],"writers":["0x3825d828"]},…]
```

It reads packed variables (each field with its own offset and width), mappings, dynamic arrays, strings and bytes, ERC-7201 namespaces, and Solidity from both the legacy and via-IR pipelines. It also lists the selectors that read and write each variable. It will not invent variable names or reach inside a mapping to recover a struct. Vyper works too, at lower accuracy and without selectors.

A contract analysed on its own (on the command line, as code or an address, or through the MCP server) gets a 2000 ms budget, enough for all but a few large contracts to finish. `--serve` and the library get 40 ms, so a bulk run stays fast; the benchmark below runs `laymark --serve`, so it is measured at 40 ms. `--budget-ms` (`budget_ms` in MCP) sets either one.

`laymark --help` has the rest.

### An empty answer always says why

An empty list is never silent. laymark writes what you need to know to stderr, so stdout stays valid JSON, and exits 2 when there is nothing to analyse.

| You gave it | laymark says | Exit |
| --- | --- | ---: |
| `0x`, or an empty input | `empty code: there are no bytes to analyse` | 2 |
| An address with no code (a wallet, or a contract that was never deployed or has self-destructed) | `no code at 0x…: it is a wallet …` | 2 |
| A proxy, or an EIP-7702 wallet | where the implementation is, and how to follow it (next section) | 0, or 2 for a 7702 wallet |
| A contract with code but no storage variables | `no storage variables found` | 0 |
| A contract the budget cut short | `the analysis hit its 2000 ms budget before it finished, so the layout may be incomplete` | 0 |

### Proxies

A proxy keeps almost none of the state: the layout you want is its implementation's. laymark recognises EIP-1167 clones, EIP-1967 proxies (transparent, UUPS and beacon), EIP-1822, OpenZeppelin's older implementation slot, EIP-7702 delegations, and any other code that only forwards by `DELEGATECALL`. It says so and names the implementation. With `--rpc`, `--follow-proxy` reads the implementation from the chain and analyses that instead, through up to three proxies in a row.

USDC on Ethereum is a proxy:

```console
$ laymark --rpc https://ethereum-rpc.publicnode.com 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48
[]
laymark: looks like an OpenZeppelin (pre-EIP-1967) proxy; implementation 0x43506849d7c04f9138d1a2050bbf3a0c054402dd; rerun on it or pass --follow-proxy

$ laymark --table --follow-proxy --rpc https://ethereum-rpc.publicnode.com 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48
slot  offset  width  kind       readers  writers
0x0        0     20  scalar           6        2
0x1        0     20  scalar          21        3
0x1       20      1  scalar          17        1
0x2        0     20  scalar           3        2
0x3        0     32  map              1        1
0x4        0     32  bytes           12        0
0x5        0     32  bytes            3        0
0x6        0      1  scalar           2        1
…
laymark: followed an OpenZeppelin (pre-EIP-1967) proxy at 0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48 to its implementation 0x43506849d7c04f9138d1a2050bbf3a0c054402dd
```

Without `--rpc` (bytecode only), laymark reads what the code says: a clone gives its implementation address, and a slot proxy names the slot to read.

### Output

The JSON is an array with one object per variable, sorted by slot and then offset:

```json
{"slot":"0x…0003","offset":0,"width":32,"kind":"map","readers":["0x23b872dd","0x70a08231"],"writers":["0x23b872dd"]}
```

| Field | Meaning |
| --- | --- |
| `slot` | the 32-byte storage slot, as lowercase `0x` hex (`--table` shortens very long ones, like an ERC-7201 slot: `0x9016…ac00`; JSON keeps all of it) |
| `offset` | bytes from the low end of the slot, so a packed variable shows where it sits |
| `width` | bytes the variable takes: 1 to 32 for a scalar, always 32 for the other kinds |
| `kind` | `scalar`, `map`, `dyn_array` or `bytes` (below) |
| `readers`, `writers` | sorted 4-byte function selectors that read or write the variable |

- `scalar`: an integer, address, bool, enum or fixed-size `bytesN`, at its offset and width. A struct is its members; a fixed-size array is one `scalar` per element slot.
- `map`: a mapping, reported at its base slot. Its entries live at `keccak256(key . slot)` and are not listed.
- `dyn_array`: a dynamic array, reported at its length slot. Its elements start at `keccak256(slot)` and are not listed.
- `bytes`: `bytes` and `string` alike, at the slot that holds the short value or the length. laymark does not tell the two apart.

**Known limit:** an array of structs (Uniswap V3's `observations`, for example) comes out as several `scalar` rows, the members of its first elements, not as one array. A dynamic array of structs is one `dyn_array` row.

### What the selectors are for

laymark has no ABI and invents no names. What it has is the 4-byte selectors of the functions that read and write each slot, and that is enough to map slots to functions. Look a selector up in a signature database and a slot gets a meaning. In USDC's implementation, slot 0 at offset 0, 20 bytes wide, is read by `0x8da5cb5b` and written by `0xf2fde38b`:

```console
$ cast 4byte 0x8da5cb5b
owner()
$ cast 4byte 0xf2fde38b
transferOwnership(address)
```

So it is the owner. A selector can have more than one candidate signature (the second lookup also returns a junk one); take the one that fits. The same lookup tells you what a mapping holds (`balanceOf(address)` reads `0x70a08231`) and which function to call to move a variable in a fork test.

### Batches: `--serve`

`laymark --serve` reads one hex bytecode per line on stdin and writes exactly one JSON object per line on stdout, in order, so line N of the output answers line N of the input. It never skips a line. A line is one of:

```json
{"variables":[…],"truncated":false}
{"variables":[],"truncated":false,"note":"looks like an EIP-1167 minimal proxy; implementation 0x…; analyse that contract's code instead"}
{"error":"input is not hex"}
```

`note` appears only when there is something to say (a proxy, no storage), and `truncated` is `true` when the budget cut that contract short. An `error` line stands in for a blank line, bad hex, `0x`, code over 128 KiB, a line over 256 KiB or code laymark could not analyse. `--serve` takes `--budget-ms` or `--steps` like the single-contract form.

`--serve` runs one contract at a time on one core. For a bigger set, cut the input into parts of whole lines, run one process per part, and join the outputs in order:

```sh
lines=$(( ($(wc -l < codes.txt) + 7) / 8 ))        # 8 parts
split -l "$lines" codes.txt part.
for f in part.??; do laymark --serve --steps 100000000 < "$f" > "$f.out" & done
wait
cat part.??.out > layouts.jsonl                     # line N answers line N of codes.txt
```

Measured on an Apple M4 (4 performance and 6 efficiency cores) over the 371 contracts of the first benchmark set (`benchmark/data/first/holdout.jsonl`), RPC reads not included: one `--serve` process does about 49 contracts a second at the default 40 ms budget (7.6 s for the set), and about 12 a second with `--steps 100000000` (30.5 s), the setting that cuts none of them short. Eight processes finished the set in 1.4 s at the default budget and in 8.0 s at 100 million steps. The split gives each process the same number of lines, not the same amount of work, so a few big contracts in one part set the finish time and the speedup is less than linear.

### Repeatable runs

By default the budget is wall-clock time (2000 ms for a contract on its own, 40 ms a contract under `--serve`; `--budget-ms` sets either), so a slower or busier machine gets less done in the same time, and two runs can differ on contracts big enough to use it up. When that happens the answer says so (`truncated`, or the stderr line), and a larger budget finds more. The budget is also shared out between the functions of a contract, so a flag can mean that one function used up its share while the rest of the budget was still unspent; the flag errs toward warning.

For a backfill that has to give the same bytes every time, count work instead of time:

```sh
laymark --serve --steps 100000000 < codes.txt
```

`--steps N` budgets N steps of work across all of the analysis, about one per interpreted EVM instruction, and counts them the same on any machine. The same bytecode with the same N gives the same output, byte for byte, on any run and any machine. Readers, writers and variables are sorted, so equal analyses are equal bytes. On the 371 contracts of the first benchmark set, 100 million steps matches an unbounded run on every one (30 million cuts 5 of them short, 10 million cuts 54), and this Mac runs about 14 million steps a second, so `--serve`'s default 40 ms is roughly 0.6 million. If you would rather keep time as the budget, `--budget-ms 5000` also matched an unbounded run on all 371; `--budget-ms 1000` left 3 contracts different, and 40 ms (the `--serve` default) leaves 83 (195 report `truncated`, and every one that differs is among them). A big budget costs time only on the few big contracts that use it: the set takes 32 s with no ceiling and 7.6 s at 40 ms.

### As a library

```rust
let code = laymark::hex_decode(hex).unwrap();
match laymark::recover(&code) {
    Ok(layout) => {
        for v in &layout.variables {
            println!("{} +{} {}B {:?}", v.slot, v.offset, v.width, v.kind);
        }
        if layout.truncated {
            eprintln!("the budget ran out; the layout may be incomplete");
        }
    }
    Err(e) => eprintln!("{e}"), // empty code, too large, not EVM, or a panic
}
if let Some(proxy) = laymark::detect_proxy(&code) {
    println!("{} {:?}", proxy.kind, proxy.source);
}
```

`recover` budgets 40 ms, as `--serve` does; `recover_with` takes `Options::new().with_budget_ms(2000)` (what the command line gives one contract) or `.with_steps(n)`. Truncation is a flag on the returned `Layout`, not an error. The crate builds the command line, its RPC client and the MCP server under the default `cli` feature; a library user turns them off with `default-features = false` and keeps none of `ureq` or its TLS stack.

### Use from an agent

`laymark mcp` is a Model Context Protocol server on stdio. Add it to Claude Desktop (`~/Library/Application Support/Claude/claude_desktop_config.json` on macOS) or Cursor (`~/.cursor/mcp.json`, or `.cursor/mcp.json` in a project):

```json
{
  "mcpServers": {
    "laymark": {
      "command": "/usr/local/bin/laymark",
      "args": ["mcp"]
    }
  }
}
```

Use the absolute path (`which laymark` prints it): these apps do not read your shell's `PATH`. Restart the app after saving.

It serves two tools:

| Tool | Arguments |
| --- | --- |
| `storage_layout` | `bytecode` (runtime bytecode as hex); `budget_ms` (1 to 10000, default 2000) |
| `storage_layout_at` | `rpc_url`, `address`; `block` (a number or a tag, default `latest`); `budget_ms` (1 to 10000, default 2000); `follow_proxy` (read a proxy's implementation and analyse that, default `false`) |

A call, and what comes back:

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"storage_layout_at","arguments":{"rpc_url":"https://ethereum-rpc.publicnode.com","address":"0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"}}}
```

```json
{"jsonrpc":"2.0","id":1,"result":{
  "content":[{"type":"text","text":"{\"variables\":[…],\"truncated\":false}"}],
  "structuredContent":{
    "truncated":false,
    "variables":[
      {"slot":"0x0000000000000000000000000000000000000000000000000000000000000000","offset":0,"width":32,"kind":"bytes","readers":["0x06fdde03"],"writers":[]},
      {"slot":"0x0000000000000000000000000000000000000000000000000000000000000001","offset":0,"width":32,"kind":"bytes","readers":["0x95d89b41"],"writers":[]},
      {"slot":"0x0000000000000000000000000000000000000000000000000000000000000002","offset":0,"width":1,"kind":"scalar","readers":["0x313ce567"],"writers":[]},
      {"slot":"0x0000000000000000000000000000000000000000000000000000000000000003","offset":0,"width":32,"kind":"map","readers":["0x23b872dd","0x2e1a7d4d","0x70a08231","0xa9059cbb","0xd0e30db0"],"writers":["0x23b872dd","0x2e1a7d4d","0xa9059cbb","0xd0e30db0"]},
      {"slot":"0x0000000000000000000000000000000000000000000000000000000000000004","offset":0,"width":32,"kind":"map","readers":["0x23b872dd","0xa9059cbb","0xdd62ed3e"],"writers":["0x095ea7b3","0x23b872dd","0xa9059cbb"]}
    ]},
  "isError":false}}
```

`structuredContent` and the text hold the same JSON: `variables`, `truncated`, and a `note` when there is one (a proxy, no storage, a budget that ran out). `readers` and `writers` are 4-byte selectors without names, so a model that wants function names looks the selectors up. A bad argument comes back as a tool error that names it, for example `invalid argument "block": "banana" is not a block number (decimal or 0x hex) or one of latest, earliest, pending, safe, finalized`.

Because the endpoint can come from an untrusted caller, both `--rpc` and `storage_layout_at` refuse a URL that resolves to a loopback, private, link-local or unique-local address, and do not follow redirects, so neither can be aimed at your own network or a cloud metadata service. Reaching a node on such an address, like a local devnet, is a server-side setting: whoever runs `laymark mcp` sets `LAYMARK_ALLOW_PRIVATE_RPC=1` in its environment, and a tool call cannot change it.

## How accurate is it

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/benchmark-dark.svg">
    <img src="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/benchmark-light.svg" alt="Bar chart of storage-layout scores with 95% intervals: laymark 93.3 (91.7 to 94.6); Gigahorse 79.5 (74.4 to 84.4); heimdall-rs 69.9 (63.9 to 76.1); evmole 68.5 (63.3 to 73.9). Median time per contract, relative to laymark at 17 ms: Gigahorse 230x, heimdall-rs 13x, evmole 0.59x." width="600">
  </picture>
</p>

We tested laymark on 1,490 contracts verified on Sourcify between 1 November and 10 December 2026, deployed across 25 chains. Most are from the last days of the window: 1,119 of the 1,490 were verified on 8 to 10 December, 182 come from a pool built with the newest compilers (3 to 8 December), and 189 are fillers from 1 November to 3 December. Each is labelled with the compiler's own storage layout, keeping the variables an external function reads or writes. Struct members, static-array elements and ERC-7201 namespaces (a struct kept at a hashed slot, as upgradeable contracts do) are expanded.

Three sets appear in this section. The table scores the 1,490 headline contracts whose sources carry an open licence, the only ones this repository can ship. [benchmark/REPORT.md](benchmark/REPORT.md) also scores the full headline set of 1,724 and, with the namespaced extras and the Vyper contracts, all 1,788; those runs change the rarity weights and the scores, because the open-licence contracts are the easier ones: every tool scores higher on the shipped headline (laymark 93.3 against 91.3 on the full one), while laymark's lead over Gigahorse is about the same (13.8 points against 13.5). On each slice the order of the four tools is the same in the shipped and the full runs.

Each rival runs at its latest release (its latest commit for Gigahorse, which has no release) through an adapter we wrote; [benchmark/rivals](benchmark/rivals/README.md) lists every option, and evmole has no storage options to set. Time is the median per contract, relative to laymark on the same machine. laymark and evmole are timed over a pipe from request to answer, evmole through a Python process, which adds its call overhead; in a back-to-back pass over the shipped contracts, evmole's storage pass in process through its Rust crate takes 9.9 ms against 10.1 ms through Python and laymark's 16.4 ms. heimdall-rs starts a process for every contract. Gigahorse ran for hours beside other work, so its ratio is an upper bound. The time ratios also move with the machine and its load: across our reruns on the M4 heimdall-rs read 11x to 14x and evmole 0.59x to 0.62x; on the CI runner they read 7.7x and 0.67x. CI does not gate the time column.

<!-- benchmark:start -->
| Tool | Version | Score | 95% CI | Time (relative) |
| --- | --- | ---: | ---: | ---: |
| laymark | 0.1.0 | 93.3 | 91.7, 94.6 | 1.00x |
| Gigahorse | 96a8bb7 | 79.5 | 74.4, 84.4 | 230x |
| heimdall-rs | 0.9.3 | 69.9 | 63.9, 76.1 | 13x |
| evmole | 0.10.1 | 68.5 | 63.3, 73.9 | 0.59x |
| laymark minus Gigahorse | | 13.8 | 9.7, 18.3 | |
<!-- benchmark:end -->

The score is not the percent of variables found. Each true variable weighs by how rare it is across the set (1 over the number of contracts that hold the same slot, offset, width and kind). A contract's score is the weight found exactly, over the weight of all its true variables plus 1 for every wrong extra variable the tool reports; the table is the mean over contracts, so a tool that guesses too much loses points. Counting every variable the same, per-variable precision and recall (a variable is right when slot, offset, width and kind all match) are below. On the headline the plain measure orders the tools the same way as the score (by F1: laymark 95.6, Gigahorse 90.3, heimdall-rs 86.5, evmole 83.8). laymark has the highest recall (96.5) and F1, but not the highest precision: Gigahorse has 95.4 against laymark's 94.8. Within two slices it does reorder the rivals: legacy (rivals by score: Gigahorse 82.1, evmole 78.1, heimdall-rs 74.3; by F1: evmole 93.2, Gigahorse 92.7, heimdall-rs 89.7); ERC-7201 namespaced (rivals by score: Gigahorse 42.5, heimdall-rs 40.5, evmole 40.3; by F1: Gigahorse 89.4, evmole 84.6, heimdall-rs 78.2). laymark is first by both measures in each.

<!-- plain:start -->
| Tool | Precision | Recall | F1 |
| --- | ---: | ---: | ---: |
| laymark | 94.8 | 96.5 | 95.6 |
| Gigahorse | 95.4 | 85.7 | 90.3 |
| heimdall-rs | 93.8 | 80.2 | 86.5 |
| evmole | 79.2 | 89.0 | 83.8 |
<!-- plain:end -->

None of the 1,490 shares runtime code with the data laymark was built on. 278 of them do share at least 80% of their function selectors with a contract in that data (forks and clones), and the table without those 278 reads laymark 92.5, Gigahorse 76.1, heimdall-rs 65.9 and evmole 65.5. The registered regime-balanced headline (the mean of the legacy and via-IR slice scores, so the larger regime does not decide it) reads laymark 92.4, Gigahorse 78.0, heimdall-rs 67.2, evmole 62.8. The design and metrics were written before the run and are committed in this repository ([benchmark/registration-2k.md](benchmark/registration-2k.md); an earlier benchmark's [PREREGISTRATION.md](benchmark/PREREGISTRATION.md) and [EXTENSION-PREREGISTRATION.md](benchmark/EXTENSION-PREREGISTRATION.md) stay as they were; the extension's registered Gigahorse comparison was never run, and this benchmark runs Gigahorse on every contract). The intervals are cluster bootstraps: contracts whose selectors overlap by 0.8 or more resample together, so near-duplicates do not shrink them. Resampling clusters moves laymark's interval from (92.2, 94.3) to (91.7, 94.6) and its lead over Gigahorse from (11.9, 15.6) to (9.7, 18.3); it widens them, and no conclusion changes.

Where it leads, and where it does not:

- On the headline it leads every rival: 13.8 points over Gigahorse (interval 9.7 to 18.3), 23.4 over heimdall-rs and 24.8 over evmole.
- Against Gigahorse by slice (points, with whether the interval clears zero): legacy (solc's older pipeline) 12.7 (leads), via-IR (its newer one, through an intermediate representation) 16.1 (leads), ERC-7201 namespaced 31.0 (leads). On the legacy slice evmole scores 78.1, above heimdall-rs (74.3) and below Gigahorse (82.1).
- On the newest solc releases, 335 contracts built with solc 0.8.32 and 0.8.36 to 0.8.39 (releases absent from laymark's original development data), laymark leads Gigahorse: 11.3 points (interval 6.3 to 18.7); against evmole 25.0 points (interval 20.2 to 32.4).
- The selectors it lists are a secondary output, about level with evmole: 88.7 against 87.8 on reader and writer overlap, and 92.9 against 92.6 when each variable's readers and writers are pooled into one set (a variant we added after the registration). On packed slots a write is sometimes credited to the neighbouring field.
- evmole is the one rival faster than laymark: 0.59x laymark's median time in the table, and 9.9 ms in process against laymark's 16.4 ms. laymark is about 13x faster than heimdall-rs and up to about 230x faster than Gigahorse, which ran beside other work.
- Vyper scores 60.0 on 41 contracts (the rivals score 2.5 or less), below the Solidity numbers. Those contracts' sources are not open-licensed, so none ship here and that figure cannot be reproduced from this repository.
- Three counts are small: ERC-7201 namespaced has 119 shipped contracts (170 in the full set, against a registered minimum of 200) and laymark scores 73.5 there; Vyper has 41 contracts, none shipped (the registration calls under 100 rough); and the shipped headline is 1,490 against a registered minimum of 1,500. Treat those figures as rough.

The Gigahorse row is scored from predictions shipped in `benchmark/data` (Gigahorse needs Docker and several hours, so its predictions ship; laymark, evmole and heimdall-rs run live). [benchmark/REPORT.md](benchmark/REPORT.md) has every slice, every rival, the full set, the plain metrics, the near-duplicate runs and the speed tables.

### Reproduce the table

```sh
git clone https://github.com/erratumxyz/laymark
cd laymark
bash benchmark/run.sh && python3 benchmark/check.py
```

You need `rustup` (the first build fetches the toolchain pinned in `rust-toolchain.toml`), Python 3.10 or newer with `venv` (`python3-venv` on Debian and Ubuntu), `curl`, `shasum`, and network access to fetch evmole and heimdall-rs once. `run.sh` runs laymark, evmole and heimdall-rs on every shipped contract and scores them with Gigahorse's shipped predictions. A run takes about 8 minutes on an Apple M4, the build and downloads of a first run included, peaks around 2.4 GB of memory (heimdall-rs, which is stopped at 2 GB on the 2 contracts it cannot finish), and leaves about 310 MB of build output. `check.py` passes when every score and interval end is within 1 point of the tables and every time ratio is at most twice the table's and on the same side of 1x; the benchmark runs `--serve`, whose wall-clock budget is 40 ms (a single CLI or MCP lookup defaults to 2000 ms), so a rerun can move the headline a little (two runs on a quiet machine read 93.3 and 93.3 on the headline here, and one on a loaded machine 93.4).

## Licence

[Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. laymark builds on [evmole](https://github.com/cdump/evmole): its function-selector, argument and state-mutability extraction and the symbolic EVM come from evmole, and the storage pass starts from evmole's storage records. evmole's MIT licence is kept as [LICENSE-evmole](LICENSE-evmole), and each source file taken from evmole carries a header that says so and that it was modified.

## Say hello

If you use laymark, we would love to hear what for, and what it got wrong. Open an issue with a contract it misreads and we will take a look. Pull requests welcome; [CONTRIBUTING.md](CONTRIBUTING.md) has the checks a change needs to pass.
