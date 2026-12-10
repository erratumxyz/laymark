# Pre-registration

Written on 2026-12-10 at 03:06 UTC, before any tool ran on a contract of this benchmark, and amended at 03:20 UTC, still before any run, to add Gigahorse. Nothing below changed after the first scored run.

## Data

The frame is every contract with an exact runtime match on Sourcify (any runtime match for Vyper) whose compilation entered Sourcify after 2026-12-08 02:10 UTC and that was deployed on a mainnet on or after 2026-11-01, one per distinct runtime code, read from the Sourcify export of 2026-12-10. The order is `sha256("20261210:<chain>:<address>")`. Each contract is fetched from Sourcify and recompiled, and labelled with the compiler's storage layout (solc `storageLayout`, `vyper -f layout`, ERC-7201 structs expanded from their annotations), keeping the variables the source shows an external function reading or writing.

Excluded before scoring: any contract whose runtime code, with the metadata stripped, equals that of a contract in laymark's development data.

Slices:

1. **Legacy** and **via-IR** Solidity: the first 150 labelled contracts of each pipeline in sampled order.
2. **Namespaced**: every labelled contract in the frame whose layout holds an ERC-7201 namespace, up to 50.
3. **Compiler releases laymark was not built on**: every labelled contract built with solc 0.8.32, 0.8.36, 0.8.37, 0.8.38 or 0.8.39. A census, not a sample.
4. **Vyper**: the frame holds too few Vyper contracts for a slice, so this is the census of Vyper contracts deployed on a mainnet since 2026-11-01 and verified by 2026-12-10. It overlaps an earlier Vyper census used to check laymark, so it is reported apart.

The headline is slices 1 and 2 pooled. The rarity weight counts the benchmark's own contracts.

## Rivals, each at the settings that favour it

- heimdall-rs 0.9.3, the latest release: `decompile --include-yul --skip-resolving`, offline.
- evmole 0.10.1, the latest release: no time cap of its own, a 60 s ceiling per contract.
- storage-layout-extractor at `61f31ae`, the latest commit (it has no releases), with a 60 s watchdog. Its untyped slots are scored both as full words and left out; the better one counts.
- sevm 0.7.4, the latest release: variables as full words and mappings as maps (it reports no byte offsets).
- Gigahorse at its latest commit, through a client over its storage modelling, if that maps to slot, offset, width and kind, with the same 60 s ceiling.

The best rival is the one with the highest headline score.

## Analysis

Per contract, the rarity-weighted score: true variables weighted 1/df, an extra prediction costs 1. Paired bootstrap over contracts, 2,000 draws, seed 7, 95% percentile intervals of the mean difference, for the headline and for each slice.

Release gate: a headline lower bound at least 5 points above the best rival, and a lower bound above zero on legacy, via-IR and the compiler-release slice. Namespaced and Vyper are reported with their intervals and not gated.

Speed: wall time per contract, request to response, one tool and one contract at a time after a warm-up, on one machine; median, p99 and max.

Also reported, not gated: precision, recall and F1 of variables; reader and writer overlap (Jaccard); and the scores without contracts whose selector set is a near-duplicate (Jaccard at least 0.8, at least 4 selectors) of a contract in laymark's development data.
