# Larger held-out set: registration

Written on 2026-12-10, before laymark or any rival was scored on a contract of this set. (The only run before it was an unscored three-contract smoke test of the Gigahorse build, on rows of the first benchmark.) It replaces the 262-contract table with a set of about 2,000 contracts, built so that the slices readers asked about (the newest compilers, ERC-7201 namespaces, Vyper) are large enough to say something. The earlier [PREREGISTRATION.md](PREREGISTRATION.md) and [EXTENSION-PREREGISTRATION.md](EXTENSION-PREREGISTRATION.md) stay as written; their numbers are reported beside the new ones. Nothing below changes after the first scored run; anything decided later is reported as such.

## Why

On the first benchmark, the lead over Gigahorse on the newest compilers was 136 contracts wide with an interval of -1.0 to 8.4, and the namespaced and Vyper slices held 35 and 38 contracts. A larger set should turn each of these into a result or an honest loss. If the lead shrinks, or a rival wins a slice, the README says so.

## Data

All contracts are verified on Sourcify, read from its parquet export of 2026-12-10 (newest compilation 2026-12-10T02:08Z). Common filters:

- Solidity needs an exact runtime match; Vyper needs any runtime match.
- The contract is deployed on a mainnet chain (118 chain ids are classed as mainnets) at or after the first block of 2026-11-01 UTC on that chain. 17 chains have no keyless RPC that answers for that block and are left out: 314, 592, 964, 988, 1101, 1135, 1285, 1329, 1597, 1875, 2020, 2222, 2288, 3637, 32769, 48900 and 81457.
- One contract per distinct runtime code. The order within a part is `sha256("20261210:<chain>:<address>")`, the same order as before, so the first benchmark's rows keep their places.

The set has four parts. A compilation's date is the date Sourcify first compiled that source.

1. **After the cutoff.** Compilations created after 2026-12-08T02:10:33Z, which is when laymark's development data was last drawn. 1,889 candidates: 1,342 legacy, 545 via-IR and 2 Vyper, of which 201 are built with one of the newest solc releases. Every one is a census row.
2. **Newer-compiler extension.** The 327 candidates of the earlier extension: contracts built with solc 0.8.32 or 0.8.36 to 0.8.39, verified between 2026-12-03 and 2026-12-08, drawn from the pool that excluded the pre-release builds. Every one is a census row.
3. **Before 3 December: ERC-7201 top-up and fillers.** Compilations created from 2026-11-01 to 2026-12-03T00:00Z form a frame of 32,067 candidates (23,391 legacy, 8,632 via-IR, 44 Vyper, 3,407 on the newest solc releases). They are walked in hash order and fetched, up to 3,000 of them. A contract whose sources mention `erc7201` is compiled, and kept as a namespaced top-up if it labels with a namespace, up to 250 of them. The others are fillers, described below.
4. **Vyper census.** Every Vyper contract of the whole window, 2026-11-01 up to the export (53 distinct codes before labelling), whichever part it falls in. The pre-release builds were Solidity only.

If the labelled total of parts 1, 2 and 4 plus the namespaced top-up is below 2,000, the fillers (the contracts of part 3's walk that are not top-ups) are compiled in hash order until the total reaches 2,000. The fillers count with parts 1 and 2 in the headline; the namespaced top-up rows of part 3 do not.

Compilations created between 2026-12-03 and 2026-12-08T02:10:33Z are left out, except the 327 of part 2. laymark's pre-release builds were drawn from the days before the cutoff and their list was not kept; the earliest contract of the pool that was kept (the 327) was verified on 3 December, so everything from 3 December on stays out. Vyper is the one exception, in part 4, because those builds were Solidity only.

The frame lists are reproducible from the export: the after-the-cutoff list has SHA-256 `eb6df93bb0649ba89a27158c5ef0cca8cc0faf83982a7e91c2945a2c8ac607de`, the before-3-December list `91debac4d01cdc6c8fd3347ea05c46d62c8f2a65396ce87267814244e77152c2`, and the per-chain block cutoffs `a2298b19ec9b10f76f9a56a0e93079522999c6d5a4c4221e6ca10ed48338326e`.

## Leakage

Dropped, by metadata-stripped runtime code or by chain and address, before any scoring: every contract in laymark's development data (the storage-layout training and holdout sets of every version, the sets built from them, an earlier internal benchmark, the pre-release recompilation sets). That is 3,580 distinct codes and 4,269 addresses; the lists have SHA-256 `f603bdb813c9c0f5b50fcfea4598f2b023e0254bfe06a20655af4fa48b04f9c9` (codes) and `2320f368c5664dadb278081bcaf9c3645cd55842cbfb5b430713cd986d377037` (addresses). A contract that was verified before the cutoff and again after it is dropped as well.

Not dropped, only flagged: a contract whose set of dispatch selectors (PUSH4 values compared by EQ, at least 4) has a Jaccard index of at least 0.8 with that of a development contract. Every table is reported with and without the flagged rows.

## Labels and licences

Unchanged from the first benchmark: the compiler's storage layout (struct members, static-array elements and ERC-7201 namespaces expanded), kept for a variable the source shows an external function reading or writing, readers and writers from the same source scan. A row ships in `data/holdout.jsonl` only if every source file carries an open-source SPDX identifier; the rest are scored in the full-set report and stay out of the repository. The share of candidates that lose their labels (no externally reachable variable, compile failure) is reported by part.

## Slices and sizes

Target about 2,000 labelled contracts. Minimum sizes, below which the slice is reported as rough: headline 1,500, legacy 300, via-IR 300, newest solc releases 300, ERC-7201 namespaced 200, Vyper as many as the window holds (under 100 is a rough figure).

- **Headline**: Solidity census rows of parts 1 and 2, with the fillers.
- **Legacy** and **via-IR**: the headline by pipeline.
- **Newest compilers**: headline rows built with solc 0.8.32, 0.8.36, 0.8.37, 0.8.38 or 0.8.39.
- **Namespaced**: every labelled contract of any part whose layout holds an ERC-7201 namespace.
- **Vyper**: part 4.
- **Regime-balanced headline**: the mean of the legacy and via-IR slice scores, so the larger regime does not decide it.

The rarity weight counts the contracts of the scored set (all labelled rows for the full-set report, the shipped rows for the README table).

## Tools

Each at its latest release, at the settings that score best for it, as before, one contract at a time with a 60 s ceiling; a contract that reaches the ceiling scores as an empty answer, and is also reported with those contracts left out for every tool.

- laymark, default budget, the binary built from `main` at the first run (commit recorded in the report).
- evmole 0.10.1: `contract_info` with storage on, no time cap of its own. It has no storage settings; the README says so.
- heimdall-rs 0.9.3: `decompile --include-yul --skip-resolving`, offline.
- storage-layout-extractor at `61f31ae`, conflicted and unknown types dropped.
- sevm 0.7.4, storage variables as full words and mappings as maps.
- Gigahorse at `96a8bb7`, the storage client over its storage modelling library, built the same way as for the shipped predictions.

evmole's time is also measured in process, through its Rust crate, for the storage pass alone.

## Metrics

1. **Score**, as before: true variables weighted 1/df over the set, every wrong extra costing one variable, averaged per contract. It is a rarity-weighted score, not the percent of variables right.
2. **Plain per-variable precision, recall and F1**: a variable counts as right when slot, offset, width and kind all match. Precision is right variables over predicted variables and recall is right over true variables, both summed over the slice's contracts; F1 is their harmonic mean. The per-contract means are reported too.
3. **Selector overlap**: the reader and writer Jaccard of the first benchmark.
4. **Time**: median, p99 and maximum per contract; the table shows the ratio to laymark.

## Intervals

The primary interval is a cluster bootstrap. Contracts of the full labelled set whose dispatch selectors have a Jaccard index of at least 0.8 (at least 4 selectors each) are joined into clusters, transitively. Each of 2,000 draws samples as many clusters as there are, with replacement, and takes the mean over the contracts in the drawn clusters; differences between tools use the same draws; seed 7; 95% percentile intervals. The plain contract-level bootstrap of the first benchmark is reported beside it, so the effect of clustering shows.

## What counts as a lead

For a slice and a rival, laymark leads when the lower end of the 95% cluster interval of the paired difference is above zero, loses when the upper end is below zero, and is level otherwise. The best rival is the one with the highest headline score. The release bar of the first benchmark stands: a headline lower bound of at least 5 points over the best rival, and a lead over it on legacy, via-IR and the newest compilers. The namespaced and Vyper slices are reported with their intervals and are not gated.

## Checks that the score cannot be gamed

Before the first scored run, on the set's labels: an empty answer, and the most common tuples of the other rows given to every contract (leave-one-out, 3, 8 and 20 of them), must score close to zero. The results are in the report.

## Reporting

The report gives the old and the new numbers side by side, the size of every slice (total, shipped, flagged), the plain metrics, both intervals, the time ratios and the evmole timeout. The README table is the shipped part of the headline; CI reruns it, or a fixed sample of it listed in the repository if the full run takes more than 40 minutes.

## Amendments

- 2026-12-10, before any scored run: the first version of this file counted 4,008 codes and 4,869 addresses in the development lists. That count wrongly included contracts recompiled under solc 0.9.0 for an exploratory slice, which are benchmark and extension contracts, not development data. The counts and digests above are the corrected ones. Part 1 holds the 1,887 Solidity candidates of the after-the-cutoff frame; its two Vyper candidates are in part 4.
- 2026-12-10, before any scored run: the walk of part 3 stopped after 180 of the 2,700 candidates that follow its first 300, because Sourcify served about two contracts a minute by then and the rest would have taken a day. Of those 180, 11 mentioned ERC-7201 and labelled. The set holds 1,788 labelled contracts, not 2,000: 1,307 from part 1, 203 from part 2, 237 from part 3 (23 namespaced top-ups and 214 fillers, of the 426 fillers a full 2,000 would have needed) and 41 from part 4, after 153 duplicate runtime codes were dropped. Slices under their minimum are reported as rough: ERC-7201 namespaced holds 170 (119 shipped) against 200, and the shipped headline 1,490 against 1,500. Everything else is unchanged.
- 2026-12-11, after the scored runs. No label, filter, slice definition or scoring rule changed. What did change, and what was left out of the text above:
  - heimdall-rs was first run through a macOS sandbox launcher that cut its network. The launcher added about 1.3 s of start-up to every contract, so that run's times were not comparable with the other tools'. heimdall-rs was run again over the whole set with no sandbox, as every other tool runs (`--skip-resolving` already stops signature lookups). Its predictions are the same as the first run's on all 1,788 contracts, and the same two contracts did not finish; the run scored and timed is the one with the memory ceiling described in the next bullet. With the launcher gone the whole set takes about 9 minutes, so the Reporting section's fixed sample is not needed: CI runs heimdall-rs on every shipped contract.
  - heimdall-rs also has a memory ceiling of 2 GB of resident memory, checked every tenth of a second by the adapter. On two contracts it does not finish, it passes 7 GB when left alone (the same two reached the 60 s ceiling in the first run). The adapter stops it at the ceiling and the contract scores as an empty answer, as for a timeout, so the scores do not change; the ceiling lets the run fit a 7 GB CI runner.
  - evmole has no storage settings, so "the settings that score best for it" applies to the other tools. The in-process evmole timing is built with the release profile evmole itself ships (link-time optimisation, one codegen unit), which a first build left out.
  - laymark's first run used `main` at `e28ec2b`. laymark and evmole were run again on `main` at `bb46644`, and those are the scored runs. The two builds differ in source and the two runs in machine load; 15 of 1,788 layouts differ between them.
  - The pooled selector overlap, in which a variable's readers and writers form one set, is reported next to the registered reader and writer overlap, as an extra. Clusters for the shipped table are formed among the shipped rows, and for the full-set tables among all labelled rows, not over the full labelled set for both.
  - The regime-balanced headline above is reported in the report and the README.
