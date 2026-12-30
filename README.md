<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/banner-dark.png">
    <img src="https://raw.githubusercontent.com/erratumxyz/laymark/main/assets/banner-light.png" alt="laymark, by Erratum" width="100%">
  </picture>
</p>

<p align="center">Storage layout from deployed EVM bytecode.</p>

<p align="center">
  <a href="https://github.com/erratumxyz/laymark/actions/workflows/ci.yml"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/actions/workflow/status/erratumxyz/laymark/ci.yml?branch=main&style=flat-square&labelColor=5D564C&color=D9D0C0"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/erratumxyz/laymark/ci.yml?branch=main&style=flat-square&labelColor=141210&color=5D564C"></picture></a>
  <a href="https://github.com/erratumxyz/laymark/releases"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/v/release/erratumxyz/laymark?style=flat-square&labelColor=5D564C&color=D9D0C0"><img alt="Release" src="https://img.shields.io/github/v/release/erratumxyz/laymark?style=flat-square&labelColor=141210&color=5D564C"></picture></a>
  <a href="#licence"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-D9D0C0?style=flat-square&labelColor=5D564C"><img alt="Licence" src="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-5D564C?style=flat-square&labelColor=141210"></picture></a>
</p>

---

Point laymark at a contract's runtime bytecode and it tells you where every variable lives: the slot, the byte offset, the width, the kind, and which functions read and write it. It needs no source, no ABI and no verification, takes a median of 17 ms a contract on our benchmark, and runs as a command line, a Rust library or an MCP server.

## Install

On macOS and Linux, the installer from the latest release picks the build for your machine, puts `laymark` in `$CARGO_HOME/bin` (`~/.cargo/bin` by default) and adds that folder to your shell profile, so open a new shell or run `source ~/.cargo/env` before the first use. It needs `curl`, and `xz` on Linux (`apt-get install xz-utils`):

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/erratumxyz/laymark/releases/latest/download/laymark-installer.sh | sh
```

Or build it from crates.io (Rust 1.90 or newer):

```sh
cargo install --locked laymark
```

Or take an archive from the [releases page](https://github.com/erratumxyz/laymark/releases/latest) and check it against `sha256.sum`:

- `laymark-aarch64-apple-darwin.tar.xz`: macOS, Apple silicon
- `laymark-x86_64-apple-darwin.tar.xz`: macOS, Intel
- `laymark-x86_64-unknown-linux-gnu.tar.xz`: Linux, x86_64
- `laymark-aarch64-unknown-linux-gnu.tar.xz`: Linux, arm64
- `laymark-x86_64-pc-windows-msvc.zip`: Windows, x86_64

```sh
sha256sum -c --ignore-missing sha256.sum        # Linux
shasum -a 256 -c --ignore-missing sha256.sum    # macOS
```

From 0.1.5 on, each archive and the installer also carry a build attestation, which ties the file to the release workflow run that built it from the tagged source: `gh attestation verify <file> -R erratumxyz/laymark`.

Unpack it and put `laymark` on your `PATH`; [docs/USAGE.md](docs/USAGE.md#installing-from-an-archive) has the steps, the Windows checksum and the macOS quarantine note.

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

Without `--table` you get JSON, with the full selector lists (slots shortened here, and only the first of the five variables shown):

```console
$ laymark --rpc https://ethereum-rpc.publicnode.com 0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2
[{"slot":"0x0000…0000","offset":0,"width":32,"kind":"bytes","readers":["0x06fdde03"],"writers":[]},…]
```

Or hand it bytecode directly, as hex, `@file`, or `-` for stdin.

Or try it in the browser, with nothing to install: [erratumxyz.github.io/laymark](https://erratumxyz.github.io/laymark/).

It reads packed variables, mappings, dynamic arrays, strings and bytes, ERC-7201 namespaces, and Solidity from both the legacy and via-IR pipelines; Vyper works at lower accuracy: measured on 0.1.6, 73.7 on 41 contracts and 58.4 on a held-out set of 352 (see [benchmark/REPORT.md](benchmark/REPORT.md#vyper)). It does not invent variable names. [docs/USAGE.md](docs/USAGE.md) has the rest:

- `laymark --serve` reads one bytecode per line and writes one JSON line each, for bulk runs: [Batches](docs/USAGE.md#batches).
- `laymark mcp` is an MCP server on stdio, so an agent can ask for a layout by address: [Use from an agent](docs/USAGE.md#use-from-an-agent). MCP Registry name: `mcp-name: io.github.erratumxyz/laymark`
- `laymark::recover` is the Rust library call: [As a library](docs/USAGE.md#as-a-library).

Proxies, empty answers, the output fields and the budgets are there too, and `laymark --help` lists every option.

## Try the MCP server

[![erratumxyz/laymark MCP server](https://glama.ai/mcp/servers/erratumxyz/laymark/badges/score.svg)](https://glama.ai/mcp/servers/erratumxyz/laymark)

The server is listed on [Glama](https://glama.ai/mcp/servers/erratumxyz/laymark), where you can browse its two tools, check its quality score and call it from the MCP Inspector before installing.

## How accurate is it

We scored laymark and three rival tools on 1,490 contracts verified on Sourcify between 1 November and 10 December 2026, deployed across 25 chains, each labelled with the compiler's own storage layout, keeping a variable only when an external function reads or writes it. A variable counts by how rare it is across the set, every wrong extra variable costs one, and the table is the mean over contracts, so a tool that guesses too much loses points. On the headline laymark scores 93.5 and Gigahorse, the best of the other three, 89.5: a lead of 3.9 points (95% CI 2.1, 6.0; near-duplicate contracts are resampled together). The plain measure is closer. laymark has precision 94.8, recall 96.4 and F1 95.6, and Gigahorse 97.1, 92.0 and 94.5, so Gigahorse's precision is higher and laymark's lead comes from recall; on the via-IR and newest-compiler slices Gigahorse's F1 is the higher one. evmole's maintainer also ran the benchmark on the hosted evmole.com decompiler: in [their run](https://github.com/cdump/evmole/issues/39#issuecomment-8150052473), which we have not reproduced, it is about level with laymark on the score (93.0) and ahead on precision, recall, F1 and reader and writer overlap.

<!-- benchmark:start -->
| Tool | Score | 95% CI | Time |
| --- | ---: | ---: | ---: |
| laymark | 93.5 | 91.9, 94.7 | 1.00x |
| Gigahorse | 89.5 | 87.0, 91.7 | 168x |
| evmole | 76.1 | 72.2, 79.5 | 0.64x |
| heimdall-rs | 72.3 | 66.7, 78.0 | 12x |
| laymark minus Gigahorse | 3.9 | 2.1, 6.0 | |
<!-- benchmark:end -->

The table runs laymark at the 40 ms budget of `--serve`, which cut 763 of the 1,490 contracts short (51%); with no cut-off (`--steps 100000000`) it scores 93.3. On the full headline (1,724 contracts) laymark scores 91.4, 3.7 ahead of Gigahorse; on the shipped headline without its 278 near-duplicates of development contracts, 92.7, 4.5 ahead.

Time is the median per contract, relative to laymark. Gigahorse's comes from an earlier run on its own over a sample of 300 of these contracts (3.1 s against laymark's 18.5 ms on them); the others are timed in the run. [benchmark/REPORT.md](benchmark/REPORT.md) has the method, every slice and rival, the plain precision and recall, where laymark is weaker (the evmole library is faster, Vyper scores lower) and how to rerun the table. The score leaves out five fixed storage slots for every tool, as proposed in [nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231), and Gigahorse is run at its latest commit, `e5a3a26`; the notes at the top of the report give both, with the earlier correction to how our adapter reads static arrays.

laymark also lists the functions that read and write each variable, scored by how far each list overlaps the labelled one. On the 1,490 contracts above that overlap is 93.1 for 0.1.8 and 88.7 for 0.1.7, and evmole.com's run of 28 December scores 96.3. The median on them, none a Vyper contract, is 17 ms at the 40 ms budget, against 9 ms for the evmole library 0.10.2 (the table above ran 0.10.1).

On 600 contracts outside the benchmark (200 Vyper, releases 0.3.10 to 0.4.3, and 400 Solidity across 31 chains, testnets included), with no time budget, overlap is 89.25 for 0.1.8 on the 590 contracts where it can be scored and 81.84 for the evmole library 0.10.2 on its 553; on the 551 they share, laymark's lead is 7.32 points (95% CI 5.96, 8.62). The Vyper lists raise laymark's median there from 15.56 to 44.44 ms, and on the Vyper contracts from 0.24 to 9.07 ms. The library is faster overall (a median of 21.11 ms against 44.44) and on Solidity (19.17 against 92.94 ms), and laymark is faster on Vyper (9.07 against 39.64 ms). The figures and the known limits are in [benchmark/REPORT.md](benchmark/REPORT.md).

## Licence

[Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. laymark builds on [evmole](https://github.com/cdump/evmole): its function-selector, argument and state-mutability extraction and the symbolic EVM come from evmole, and the storage pass starts from evmole's storage records. evmole's MIT licence is kept as [LICENSE-evmole](LICENSE-evmole), and each source file taken from evmole carries a header that says so, and says it was modified where laymark changed it.

## Say hello

If you use laymark, we would love to hear what for, and what it got wrong. Open an issue with a contract it misreads and we will take a look. Pull requests welcome; [CONTRIBUTING.md](CONTRIBUTING.md) has the checks a change needs to pass.

laymark is made by [Erratum](https://github.com/erratumxyz).
