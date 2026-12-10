# Benchmark report

The README table is the 262 headline contracts of `data/holdout.jsonl`, which `run.sh` reruns from a fresh clone. This report covers the full benchmark: 471 contracts, 433 Solidity and 38 Vyper. 100 of them, the 38 Vyper contracts among them, have a source file without an open-source licence identifier and stay out of this repository. The design was fixed before any tool ran: [PREREGISTRATION.md](PREREGISTRATION.md).

## Data

Solidity contracts verified on Sourcify between 2026-12-08 02:10 UTC and 2026-12-10 and Vyper contracts verified by 2026-12-10, all deployed on a mainnet since 2026-11-01, one per distinct runtime code, recompiled and labelled with the compiler's storage layout, with struct members, static-array elements and ERC-7201 namespaces expanded. A variable is kept when the source shows an external function reading or writing it. 43 contracts whose runtime code matched laymark's development data were removed before scoring.

Each row of `data/holdout.jsonl` holds the chain, address, compiler, pipeline (`legacy` or `via_ir`), source licences, slice flags (`headline`, `random_sample`, `namespaced_sample`, `compiler_unseen`), the runtime code and the labelled variables. The shipped rows are the contracts whose every source file carries an open-source SPDX licence identifier.

## Score by slice, full set

Rarity-weighted score (%), each true variable weighted 1/df over the full set and every wrong extra costing one variable.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole | storage-layout-extractor | sevm |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Headline | 318 | 90.4 | 77.3 | 67.2 | 65.2 | 55.4 | 10.2 |
| Random sample | 300 | 91.5 | 79.5 | 68.8 | 66.9 | 57.6 | 10.6 |
| Legacy pipeline | 150 | 90.0 | 80.8 | 77.0 | 78.5 | 58.2 | 12.0 |
| Via-IR pipeline | 150 | 93.0 | 78.2 | 60.5 | 55.3 | 57.0 | 9.2 |
| Namespaced | 50 | 65.3 | 44.0 | 41.0 | 37.4 | 26.9 | 3.4 |
| Newer compiler releases | 146 | 90.9 | 85.5 | 76.5 | 67.7 | 71.0 | 9.9 |
| Headline without near-duplicates | 289 | 89.9 | 75.3 | 64.5 | 63.5 | 53.1 | 11.1 |
| Vyper census | 38 | 58.6 | 0.0 | 0.2 | 3.2 | 0.0 | 0.0 |

## laymark minus each rival, full set

Mean paired difference in points, with its 95% bootstrap interval (2,000 draws, seed 7).

| Slice | minus Gigahorse | minus heimdall-rs | minus evmole | minus storage-layout-extractor | minus sevm |
| --- | ---: | ---: | ---: | ---: | ---: |
| Headline | 13.1 (9.6, 16.6) | 23.2 (19.2, 27.4) | 25.1 (21.3, 29.2) | 34.9 (30.4, 39.6) | 80.2 (76.5, 83.9) |
| Random sample | 12.0 (8.4, 15.5) | 22.7 (18.5, 27.2) | 24.6 (20.6, 28.7) | 33.9 (29.3, 38.3) | 80.9 (77.0, 84.6) |
| Legacy pipeline | 9.2 (4.4, 13.9) | 13.0 (8.2, 17.9) | 11.5 (7.6, 15.9) | 31.8 (25.0, 38.5) | 78.0 (71.8, 83.6) |
| Via-IR pipeline | 14.8 (9.7, 19.9) | 32.5 (26.1, 38.9) | 37.7 (31.3, 43.9) | 36.0 (30.1, 41.9) | 83.8 (79.2, 88.0) |
| Namespaced | 21.4 (11.4, 31.3) | 24.4 (13.6, 35.0) | 27.9 (19.0, 36.7) | 38.4 (26.1, 50.9) | 61.9 (51.3, 72.5) |
| Newer compiler releases | 5.4 (0.3, 10.4) | 14.4 (9.3, 19.6) | 23.2 (16.5, 29.8) | 19.9 (13.6, 25.9) | 81.0 (74.6, 86.6) |
| Headline without near-duplicates | 14.6 (11.0, 18.1) | 25.4 (21.3, 29.8) | 26.4 (22.4, 30.5) | 36.8 (32.2, 41.4) | 78.9 (74.7, 82.8) |
| Vyper census | 58.6 (43.5, 73.4) | 58.4 (43.4, 73.3) | 55.4 (40.7, 69.8) | 58.6 (43.5, 73.4) | 58.6 (43.5, 73.4) |

## Release gate

The pre-registered bar is measured against the best rival, Gigahorse, on the full set: a headline lower bound at least 5 points above it, and a lower bound above zero on legacy, via-IR and the newer compiler releases. On the full set all four hold: +9.6, +4.4, +9.7 and +0.3. The last is a narrow pass: on the 146 contracts built with solc 0.8.32 and 0.8.36 to 0.8.39, releases absent from laymark's original development data, Gigahorse comes closest (85.5 against 90.9), and laymark is better on 28 of them and worse on 11.

On the shipped rows alone, which is what `run.sh` reproduces, that slice does not clear the bar: 136 contracts, a lead of 3.8 with an interval of -1.0 to 8.4. The ten unshipped contracts of the slice are ones where laymark leads by more (23.6 points on average), and the rarity weights count over 371 contracts instead of 471. Both results come from the same predictions; neither establishes a lead on the newest compiler releases with confidence.

Outside the gate, laymark and Gigahorse were also run on 404 contracts compiled with solc 0.8.32 and 0.8.36 to 0.8.39 from sources verified on Sourcify before 8 December 2026, none sharing runtime code with the benchmark: laymark scores 91.6 and Gigahorse 81.6, a lead of 10.0 (7.2, 13.0). These contracts were used while preparing the release, so they are not held out; the layout engine did not change as a result (only how selectors are reported did), and the benchmark rows were not used.

## Speed

Wall time per contract over the full benchmark of 471 contracts on one Apple M4, from the prediction files behind the full-set scores, one contract at a time. laymark, evmole, storage-layout-extractor and sevm are timed from request to answer over a pipe after a warm-up call; heimdall-rs includes starting its process (it has no server mode); Gigahorse is the sum of its logged stage times, inside Docker on the same machine. p99 is the nearest-rank value. The README's time ratios are taken over the 371 shipped contracts instead, so they differ a little from these medians.

| Tool | Median | p99 | Max | No answer |
| --- | ---: | ---: | ---: | ---: |
| laymark | 18 ms | 44 ms | 45 ms | 0 |
| Gigahorse | 7.2 s | 50.4 s | 152.1 s | 1 |
| heimdall-rs | 1.6 s | 2.4 s | 60.4 s | 1 |
| evmole | 14 ms | 238 ms | 60.0 s | 1 |
| storage-layout-extractor | 54 ms | 12.1 s | 45.1 s | 0 |
| sevm | 7 ms | 31 ms | 75 ms | 0 |

## Precision, recall and selectors

Headline contracts, full set. Precision, recall and F1 are per contract, then averaged. Selector overlap is the pre-registered reader and writer Jaccard: for each matched variable whose label has a reader or a writer, the mean of the Jaccard index of the reader sets and that of the writer sets, averaged per contract and then over contracts. Gigahorse, storage-layout-extractor and sevm report no selectors.

| Tool | Precision | Recall | F1 | Selector overlap |
| --- | ---: | ---: | ---: | ---: |
| laymark | 95.7 | 98.1 | 96.0 | 87.2 |
| Gigahorse | 92.6 | 95.6 | 92.5 | n/a |
| heimdall-rs | 89.3 | 85.4 | 85.8 | 69.8 |
| evmole | 84.5 | 95.7 | 87.3 | 86.2 |
| storage-layout-extractor | 83.1 | 81.3 | 80.6 | n/a |
| sevm | 46.9 | 42.0 | 42.5 | n/a |

On the 262 shipped headline contracts the same measure gives laymark 87.2 and evmole 86.1. Pooling each variable's readers and writers into one set without roles reverses the order, with evmole a little ahead. laymark reports no selectors on Vyper, and on packed slots it sometimes credits a write to one field to its neighbour, so selectors are a secondary output, about level with evmole's. The reader and writer lists vary a little run to run (the analysis records they draw from are gathered with an unordered set), within about 0.1 of this figure; the layout is deterministic.

`metrics.py` produces these columns, and the speed columns, for the shipped rows from the outputs of `run.sh`. The full-set, Vyper and near-duplicate figures need the unshipped rows and cannot be rebuilt from this repository.

## Shipped subset

What `run.sh` scores (the README table is the headline row). The rarity weight counts the 371 shipped contracts.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole |
| --- | ---: | ---: | ---: | ---: | ---: |
| headline | 262 | 93.6 (91.1, 95.8) | 80.1 (76.1, 83.8) | 69.9 (65.2, 74.3) | 68.1 (63.5, 72.8) |
| legacy | 131 | 94.0 (90.0, 97.5) | 84.2 (78.7, 89.4) | 81.0 (74.9, 86.6) | 82.0 (76.5, 87.2) |
| via_ir | 118 | 93.4 (90.2, 96.2) | 78.5 (73.0, 83.9) | 59.7 (52.4, 66.5) | 55.1 (47.9, 62.1) |
| namespaced | 35 | 79.9 (69.8, 88.9) | 50.6 (41.5, 60.0) | 47.0 (36.3, 58.0) | 41.9 (33.2, 50.7) |
| compiler_unseen | 136 | 92.5 (88.4, 96.1) | 88.7 (83.9, 93.0) | 80.4 (74.5, 85.8) | 70.2 (63.2, 76.6) |

## Notes

- Gigahorse ran in Docker at its latest commit with a client over its storage modelling library; one contract passed its time limit and scores as empty. Its shipped predictions carry laymark's time on the same machine, so its time ratio holds without Docker. A second, separate run on the 146 newer-compiler contracts gave the same variables for every one of them.
- heimdall-rs ran with its own timeout at 55 s inside the 60 s ceiling.
- 29 headline contracts share at least 80% of their function selectors with a contract in laymark's development data. Without them the lead over Gigahorse is +14.6 (11.0, 18.1).
- laymark's analysis stops at a wall-clock budget (40 ms by default), so a loaded machine can return slightly less. Pairs of runs on one machine differed on 26 and on 44 of the 371 shipped contracts, with the same headline score to 0.1 points, and across budgets of 10 to 200 ms the headline moved by 0.3 points. `tolerance.json` allows 1 point.
- On Vyper laymark scores 58.6 and the rivals close to zero. Its Vyper output carries no selectors.
