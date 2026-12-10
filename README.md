<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.png">
    <img src="assets/banner-light.png" alt="laymark, by Erratum" width="100%">
  </picture>
</p>

<p align="center">Recovers a contract's storage layout (slot, offset, width, kind, readers and writers) from deployed EVM bytecode.</p>

<p align="center">
  <a href="https://github.com/erratumxyz/laymark/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/erratumxyz/laymark/ci.yml?branch=main&style=flat-square&labelColor=141210&color=5D564C"></a>
  <a href="https://github.com/erratumxyz/laymark/releases"><img alt="Release" src="https://img.shields.io/github/v/release/erratumxyz/laymark?style=flat-square&labelColor=141210&color=5D564C"></a>
  <a href="#licence"><img alt="Licence" src="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-5D564C?style=flat-square&labelColor=141210"></a>
</p>

---

Point laymark at a contract's runtime bytecode and it tells you where every variable lives: the slot, the byte offset, the width, the kind, and which functions read and write it. No source, no ABI, no verification needed. It is fast enough (about 20 ms a contract) to run over contracts in bulk, including the ones nobody ever verified.

A storage layout is what an indexer reads, what a fork test overrides, what an upgrade has to keep in place, and what a monitor watches. Plenty of contracts holding real value were never verified, and for those the layout is the only map you get. laymark draws it from the code alone, as JSON or a table, from a command line, a Rust library, or an MCP server an agent can call.

## Install

```sh
cargo install --locked laymark
```

Or from a clone, which you will also want for the benchmark below:

```sh
git clone https://github.com/erratumxyz/laymark
cd laymark
cargo install --locked --path .
```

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

It reads packed variables (each field with its own offset and width), mappings, dynamic arrays, strings and bytes, ERC-7201 namespaces, and Solidity from both the legacy and via-IR pipelines. It also lists the selectors that read and write each variable. It will not invent variable names, reach inside a mapping to recover a struct, or follow a delegatecall: point it at the implementation for the implementation's layout. Vyper works too, at lower accuracy and without selectors.

`laymark --help` has the rest. `--serve` reads one bytecode per line and prints one JSON array per line, for batch jobs. The analysis stops at a wall-clock budget (40 ms by default, `--budget-ms`), so a busy machine can return a little less and two runs can differ on a few contracts.

### As a library

```rust
let code = laymark::hex_decode(hex).unwrap();
for v in laymark::recover(&code) {
    println!("{} +{} {}B {:?}", v.slot, v.offset, v.width, v.kind);
}
```

### As an MCP server

`laymark mcp` serves two tools over stdio: `storage_layout` takes bytecode, and `storage_layout_at` takes an RPC URL and an address and fetches the code for you. In a client that reads an `mcpServers` block:

```json
{ "mcpServers": { "laymark": { "command": "laymark", "args": ["mcp"] } } }
```

Because the endpoint can come from an untrusted caller, both `--rpc` and `storage_layout_at` refuse a URL that resolves to a loopback, private, link-local or unique-local address, and do not follow redirects, so neither can be aimed at your own network or a cloud metadata service. Set `LAYMARK_ALLOW_PRIVATE_RPC=1` to reach a node on such an address, like a local devnet.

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

[Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. laymark builds on [evmole](https://github.com/cdump/evmole): its function-selector, argument and state-mutability extraction and the symbolic EVM come from evmole, and the storage pass starts from evmole's storage records. evmole's MIT licence is kept as [LICENSE-evmole](LICENSE-evmole).

## Say hello

If you use laymark, we would love to hear what for, and what it got wrong. Open an issue with a contract it misreads and we will take a look. Pull requests welcome; [CONTRIBUTING.md](CONTRIBUTING.md) has the checks a change needs to pass.
