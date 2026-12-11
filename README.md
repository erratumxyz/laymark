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

Point laymark at a contract's runtime bytecode and it tells you where every variable lives: the slot, the byte offset, the width, the kind, and which functions read and write it. No source, no ABI, no verification needed. It is fast enough (about 20 ms a contract) to run over contracts in bulk, including the ones nobody ever verified.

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

Measured on an Apple M4 (4 performance and 6 efficiency cores) over the 371 contracts of the benchmark set (`benchmark/data/holdout.jsonl`), RPC reads not included: one `--serve` process does about 49 contracts a second at the default 40 ms budget (7.6 s for the set), and about 12 a second with `--steps 100000000` (30.5 s), the setting that cuts none of them short. Eight processes finished the set in 1.4 s at the default budget and in 8.0 s at 100 million steps. The split gives each process the same number of lines, not the same amount of work, so a few big contracts in one part set the finish time and the speedup is less than linear.

### Repeatable runs

By default the budget is wall-clock time (2000 ms for a contract on its own, 40 ms a contract under `--serve`; `--budget-ms` sets either), so a slower or busier machine gets less done in the same time, and two runs can differ on contracts big enough to use it up. When that happens the answer says so (`truncated`, or the stderr line), and a larger budget finds more. The budget is also shared out between the functions of a contract, so a flag can mean that one function used up its share while the rest of the budget was still unspent; the flag errs toward warning.

For a backfill that has to give the same bytes every time, count work instead of time:

```sh
laymark --serve --steps 100000000 < codes.txt
```

`--steps N` budgets N steps of work across all of the analysis, about one per interpreted EVM instruction, and counts them the same on any machine. The same bytecode with the same N gives the same output, byte for byte, on any run and any machine. Readers, writers and variables are sorted, so equal analyses are equal bytes. On the 371 benchmark contracts, 100 million steps matches an unbounded run on every one (30 million cuts 5 of them short, 10 million cuts 54), and this Mac runs about 14 million steps a second, so `--serve`'s default 40 ms is roughly 0.6 million. If you would rather keep time as the budget, `--budget-ms 5000` also matched an unbounded run on all 371; `--budget-ms 1000` left 3 contracts different, and 40 ms (the `--serve` default) leaves 83 (195 report `truncated`, and every one that differs is among them). A big budget costs time only on the few big contracts that use it: the set takes 32 s with no ceiling and 7.6 s at 40 ms.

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

We tested laymark on 262 contracts verified on Sourcify between 8 and 10 December 2026, deployed across 13 chains, none sharing runtime code with the data laymark was built on. Each is labelled with the compiler's own storage layout (struct members, static-array elements and ERC-7201 namespaces expanded), keeping the variables an external function reads or writes. The score weights each true variable by how rare it is across the set: it is the weight of the variables found exactly (slot, offset, width and kind all right) over the weight of all true variables, with every wrong extra charged as a full variable. Each rival runs at its latest release (its latest commit for Gigahorse, which has no release) with the settings that score best for it; see [benchmark/rivals](benchmark/rivals/README.md). Time is the median per contract, relative to laymark on the same machine.

<!-- benchmark:start -->
| Tool | Version | Score (%) | 95% CI | Time (relative) |
| --- | --- | ---: | ---: | ---: |
| laymark | 0.1.0 | 93.6 | 91.1, 95.8 | 1.00x |
| Gigahorse | 96a8bb7 | 80.1 | 76.1, 83.8 | 376.91x |
| heimdall-rs | 0.9.3 | 69.9 | 65.2, 74.3 | 81.85x |
| evmole | 0.10.1 | 68.1 | 63.5, 72.8 | 0.57x |
| laymark minus Gigahorse | | 13.5 | 9.9, 17.2 | |
<!-- benchmark:end -->

The Gigahorse row is scored from predictions shipped in `benchmark/data/gigahorse.jsonl`, because Gigahorse needs Docker and hours to run; its time ratio is the one measured when they were made, and `benchmark/rivals/gigahorse/run.sh` rebuilds them from source. evmole is the one rival faster than laymark (0.57x); the table shows it.

Where it leads, and where it does not:

- It leads every rival on the headline set, and on the legacy, via-IR and namespaced slices (over Gigahorse by 9.8, 14.9 and 29.3 points).
- On the newest solc releases the picture is honest: on 136 contracts built with solc 0.8.32 and 0.8.36 to 0.8.39, laymark and Gigahorse are level (a lead of 3.8 points, interval -1.0 to 8.4), so a lead over Gigahorse there is not established. Against evmole on the same rows laymark leads by 22.3 points (15.6, 29.1). A pre-registered extension of 198 more newer-compiler contracts ([benchmark/data/extension](benchmark/data/extension)) keeps laymark 20.9 points ahead of evmole across 334 pooled rows (17.1, 24.9); that extension compares against evmole only, since Gigahorse's benchmark build would not rebuild here, so its registered Gigahorse comparison went unrun.
- The selectors it lists are a secondary output, about level with evmole (87.2 against 86.1 on reader and writer overlap). On packed slots a write is sometimes credited to the neighbouring field.
- Vyper scores 58.6, below the Solidity numbers, on a census of recent Vyper contracts whose sources are not open-licensed and so are not in this repository, so that figure is not reproducible from here.
- In the full 318-contract headline benchmark, 29 contracts share at least 80% of their function selectors with a contract laymark was developed on (none shares runtime code). Dropping those 29, the lead over Gigahorse is 14.6 points (11.0, 18.1), up from 13.1 on the full set. The 262 contracts shipped in this repository lead by 13.5.

[benchmark/REPORT.md](benchmark/REPORT.md) has every slice, every rival, the full set, precision and recall, and the rows that licensing keeps out of this repository.

### Reproduce the table

```sh
git clone https://github.com/erratumxyz/laymark
cd laymark
bash benchmark/run.sh && python3 benchmark/check.py
```

You need `rustup` (the first build fetches the toolchain pinned in `rust-toolchain.toml`), Python 3.10 or newer with `venv` (`python3-venv` on Debian and Ubuntu), `curl`, `shasum`, and network access to fetch evmole and heimdall-rs once. On Linux, heimdall-rs runs offline under `unshare -rn`. A run takes about 15 minutes on an Apple M4, peaks around 7 GB (heimdall-rs on its slowest contract), and leaves about 300 MB of build output. `check.py` passes when every score and interval end is within 1 point of the table and every time ratio is at most twice the table's and on the same side of 1x; the wall-clock budget means a rerun can move the headline by about 0.3 points.

## Licence

[Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. laymark builds on [evmole](https://github.com/cdump/evmole): its function-selector, argument and state-mutability extraction and the symbolic EVM come from evmole, and the storage pass starts from evmole's storage records. evmole's MIT licence is kept as [LICENSE-evmole](LICENSE-evmole), and each source file taken from evmole carries a header that says so and that it was modified.

## Say hello

If you use laymark, we would love to hear what for, and what it got wrong. Open an issue with a contract it misreads and we will take a look. Pull requests welcome; [CONTRIBUTING.md](CONTRIBUTING.md) has the checks a change needs to pass.
