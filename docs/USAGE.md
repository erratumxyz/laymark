# Using laymark

The README has the install steps and the two commands most people start with. This page has the rest: installing from an archive, what a layout is for, what laymark reads, what an empty answer means, proxies, the output, batches, repeatable runs, the library and the MCP server.

- [Installing from an archive](#installing-from-an-archive)
- [What a layout is for](#what-a-layout-is-for)
- [What it reads](#what-it-reads)
- [An empty answer always says why](#an-empty-answer-always-says-why)
- [Proxies](#proxies)
- [Output](#output)
- [What the selectors are for](#what-the-selectors-are-for)
- [Batches](#batches)
- [Repeatable runs](#repeatable-runs)
- [As a library](#as-a-library)
- [Use from an agent](#use-from-an-agent)
- [Versions](#versions)

## Installing from an archive

Check the archive against `sha256.sum` as the README shows. `shasum` also prints `WARNING: 1 line is improperly formatted`, because the file ends with a blank line; the line to look for is `laymark-…: OK`. Then unpack the archive and put the binary on your `PATH`. On macOS (Apple silicon here; the folder is named after the archive):

```sh
tar -xJf laymark-aarch64-apple-darwin.tar.xz
sudo mkdir -p /usr/local/bin      # it may not exist on Apple silicon
sudo install laymark-aarch64-apple-darwin/laymark /usr/local/bin/
laymark --version
```

Without `sudo`, use `~/.local/bin` instead: `mkdir -p ~/.local/bin`, `install` into it, and add it to your `PATH`. On Linux the steps are the same with the Linux archive (`laymark-x86_64-unknown-linux-gnu.tar.xz`), and `tar -xJf` needs `xz` (`sudo apt-get install xz-utils` on Debian and Ubuntu).

If macOS refuses a binary from an archive you downloaded in a browser, run `xattr -d com.apple.quarantine laymark` on it once. Archives fetched with `curl` or `gh`, the installer script and `cargo install` do not need this.

On Windows, compare the output of `Get-FileHash laymark-x86_64-pc-windows-msvc.zip` with the line for that file in `sha256.sum` (the hash there is lowercase, PowerShell prints it uppercase), then unpack it and put `laymark.exe` in a folder on your `PATH`:

```powershell
Expand-Archive laymark-x86_64-pc-windows-msvc.zip -DestinationPath laymark
laymark\laymark.exe --version
```

## What a layout is for

A storage layout is what an indexer reads, what a fork test overrides, what an upgrade has to keep in place, and what a monitor watches. Plenty of contracts holding real value were never verified, and for those the layout is the only map you get. laymark draws it from the code alone, as JSON or a table, from a command line, a Rust library, or an MCP server an agent can call.

## What it reads

It reads packed variables (each field with its own offset and width), mappings, dynamic arrays, strings and bytes, ERC-7201 namespaces, and Solidity from both the legacy and via-IR pipelines. It also lists the selectors that read and write each variable. It will not invent variable names or reach inside a mapping to recover a struct. Vyper works too, at lower accuracy: measured on 0.1.6, 73.7 on 41 contracts and 58.4 on a held-out set of 352 (see [the report](../benchmark/REPORT.md#vyper)).

A contract analysed on its own (on the command line, as code or an address, or through the MCP server) gets a 2000 ms budget, enough for all but a few large contracts to finish. `--serve` and the library get 40 ms, so a bulk run stays fast; the benchmark runs `laymark --serve`, so it is measured at 40 ms. `--budget-ms` (`budget_ms` in MCP) sets either one.

`laymark --help` has the rest.

## An empty answer always says why

An empty list is never silent. laymark writes what you need to know to stderr, so stdout stays valid JSON, and exits 2 when there is nothing to analyse.

| You gave it | laymark says | Exit |
| --- | --- | ---: |
| `0x`, or an empty input | `empty code: there are no bytes to analyse` | 2 |
| An address with no code (a wallet, or a contract that was never deployed or has self-destructed) | `no code at 0x…: it is a wallet …` | 2 |
| A proxy, or an EIP-7702 wallet | where the implementation is, and how to follow it (next section) | 0, or 2 for a 7702 wallet |
| A contract with code but no storage variables | `no storage variables found` | 0 |
| A contract the budget cut short | `the analysis hit its 2000 ms budget before it finished, so the layout may be incomplete` | 0 |

## Proxies

A proxy keeps almost none of the state: the layout you want is its implementation's. laymark recognises EIP-1167 clones, EIP-1967 proxies (transparent, UUPS and beacon), EIP-1822, OpenZeppelin's older implementation slot, EIP-7702 delegations, and any other code that only forwards by `DELEGATECALL`. It says so and names the implementation. With `--rpc`, `--follow-proxy` reads the implementation from the chain and analyses that instead, through up to three proxies in a row.

USDC on Ethereum is a proxy:

```console
$ laymark --rpc https://ethereum-rpc.publicnode.com 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48
[]
laymark: looks like an OpenZeppelin (pre-EIP-1967) proxy; implementation 0x43506849d7c04f9138d1a2050bbf3a0c054402dd; rerun on it or pass --follow-proxy

$ laymark --table --follow-proxy --rpc https://ethereum-rpc.publicnode.com 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48
slot  offset  width  kind       readers  writers
0x0        0     20  scalar           7        2
0x1        0     20  scalar          21        2
0x1       20      1  scalar          17        2
0x2        0     20  scalar           4        2
0x3        0     32  map              1        1
0x4        0     32  bytes           12        2
0x5        0     32  bytes            3        2
0x6        0      1  scalar           2        1
…
laymark: followed an OpenZeppelin (pre-EIP-1967) proxy at 0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48 to its implementation 0x43506849d7c04f9138d1a2050bbf3a0c054402dd
```

Without `--rpc` (bytecode only), laymark reads what the code says: a clone gives its implementation address, and a slot proxy names the slot to read.

## Output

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

## What the selectors are for

laymark has no ABI and invents no names. What it has is the 4-byte selectors of the functions that read and write each slot, and that is enough to map slots to functions. Look a selector up in a signature database and a slot gets a meaning. In USDC's implementation, slot 0 at offset 0, 20 bytes wide, is read by `0x8da5cb5b` and written by `0xf2fde38b`:

```console
$ cast 4byte 0x8da5cb5b
owner()
$ cast 4byte 0xf2fde38b
transferOwnership(address)
```

So it is the owner. A selector can have more than one candidate signature (the second lookup also returns a junk one); take the one that fits. The same lookup tells you what a mapping holds (`balanceOf(address)` reads `0x70a08231`) and which function to call to move a variable in a fork test.

## Batches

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

Measured with laymark 0.1.0 on an Apple M4 (4 performance and 6 efficiency cores) over the 371 contracts of the first benchmark set (`benchmark/data/first/holdout.jsonl`), RPC reads not included: one `--serve` process does about 49 contracts a second at the default 40 ms budget (7.6 s for the set), and about 12 a second with `--steps 100000000` (30.5 s), the setting that cuts none of them short. Eight processes finished the set in 1.4 s at the default budget and in 8.0 s at 100 million steps. The split gives each process the same number of lines, not the same amount of work, so a few big contracts in one part set the finish time and the speedup is less than linear.

## Repeatable runs

By default the budget is wall-clock time (2000 ms for a contract on its own, 40 ms a contract under `--serve`; `--budget-ms` sets either), so a slower or busier machine gets less done in the same time, and two runs can differ on contracts big enough to use it up. When that happens the answer says so (`truncated`, or the stderr line), and a larger budget finds more. The budget is also shared out between the functions of a contract, so a flag can mean that one function used up its share while the rest of the budget was still unspent; the flag errs toward warning.

For a backfill that has to give the same bytes every time, count work instead of time:

```sh
laymark --serve --steps 100000000 < codes.txt
```

`--steps N` budgets N steps of work across all of the analysis, about one per interpreted EVM instruction. The same bytecode, the same laymark version and the same N give the same output, byte for byte. Readers, writers and variables are sorted, so equal analyses are equal bytes. On the 371 contracts of the first benchmark set, 100 million steps matches an unbounded run on every one (30 million cuts 5 of them short, 10 million cuts 54), and this Mac runs about 14 million steps a second, so `--serve`'s default 40 ms is roughly 0.6 million. If you would rather keep time as the budget, `--budget-ms 5000` also matched an unbounded run on all 371; `--budget-ms 1000` left 3 contracts different, and 40 ms (the `--serve` default) leaves 83 (195 report `truncated`, and every one that differs is among them). A big budget costs time only on the few big contracts that use it: the set takes 32 s with no ceiling and 7.6 s at 40 ms.

## As a library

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

## Use from an agent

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

## Versions

laymark is 0.x. The JSON fields and the MCP tool names may change between minor versions (0.1 to 0.2), and the release notes list the changes.
