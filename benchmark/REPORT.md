# Benchmark report

The README table scores the 1,490 headline contracts of `data/holdout.jsonl`, which `run.sh` reruns from a fresh clone. This report covers the full benchmark: 1,788 labelled contracts, 1,724 of them in the headline, 41 Vyper and 23 namespaced extras. 1,509 of the 1,788 have every source file under an open-source licence identifier and ship in this repository; the rest are scored here and stay out. The design was fixed before any tool ran on a contract of this set and committed in `6608c4a` as [registration-2k.md](registration-2k.md). It has three dated amendments, two before the scored runs and one after, and none changes a label, a filter, a slice or a scoring rule: see [the file's history](https://github.com/erratumxyz/laymark/commits/main/benchmark/registration-2k.md) or `git diff 6608c4a HEAD -- benchmark/registration-2k.md`.

The laymark figures in the score tables are 0.1.9's (see the update dated 31 December 2026 below); figures that name an earlier version, date or run are as measured then. The first tables were measured on the 0.1.0 build; 0.1.1 and 0.1.2 have the same engine (their source differs from 0.1.0 only in comments), and 0.1.5 changes how the false-positive list is stored but not what laymark prints (see [About the false-positive list](#about-the-false-positive-list)). 0.1.6 changes only Vyper output (see [Vyper](#vyper)); on Solidity it prints the same as 0.1.5 at a fixed step budget. 0.1.7 prints the same as 0.1.6; it adds the slot exclusion to the scoring (see the update dated 17 December 2026 below). 0.1.8 changes the reader and writer lists, reports them on Vyper, and finds some Vyper variables that 0.1.7 missed (see the update dated 30 December 2026 below). The other tools are Gigahorse `e5a3a26`, heimdall-rs 0.9.3 and evmole 0.10.1.

**Correction, 16 December 2026.** Gigahorse's maintainers found that our adapter read each static array in Gigahorse's output as one variable at the array's first slot, where the answer key has one variable per element ([nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231)). That understated Gigahorse's recall. The adapter now gives each element of a static array its own variable, packed the way the key packs them (arrays of structs or of arrays are not expanded; one contract has one), and Gigahorse's predictions were rebuilt from the saved output of the original runs, so Gigahorse itself was not run again. Of the 1,509 shipped contracts, 36 change (40 of the 1,788 in the full set). laymark's predictions are unchanged. On the shipped headline Gigahorse moves from 79.5 to 80.3 and laymark's lead over it from 13.8 (9.7, 18.3) to 13.0 (9.1, 17.5). Every lead that cleared zero before still does, and laymark still scores highest of the tools we ran on every slice. The tables in this report and in the README are the corrected ones.

**Update, 17 December 2026.** Five fixed storage slots are left out of every score, for every tool, from the answer key and from the predictions: the OpenZeppelin `ReentrancyGuard` slot and the four EIP-1967 slots (implementation, admin, beacon, rollback), listed with their derivations in [`excluded_slots.txt`](excluded_slots.txt). Contracts read and write these slots directly. The answer key comes from the compiler's layout, which lists them only when a contract declares them as variables, so a tool that reported one was counted wrong in most contracts. The key lists one of the five in 27 of the 1,509 shipped contracts, in every case the guard slot, while the code of 283 contains one of the five slot constants. Before the change the tools reported them in these numbers of contracts: Gigahorse 241 (27 of 271 variables right), evmole 242 (27 of 273 variables right), heimdall-rs 74 (4 of 79 variables right), laymark 36 (26 of 36 variables right). laymark reports the guard slot and drops the four proxy slots by rule. `score.py --exclude-slots` applies the list, and `run.sh`, `metrics.py` and the rivals' instructions pass it. The change was proposed by iliastsa in [nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231). Gigahorse was run again at commit `e5a3a26`, its latest, which carries its maintainers' fixes for static arrays. On the shipped headline it moves from 80.3 to 89.5, laymark from 93.3 to 93.5, and laymark's lead over Gigahorse from 13.0 (9.1, 17.5) to 3.9 (2.1, 6.0). laymark's analysis is unchanged. Among the tools we ran, laymark is still first on every slice by the score; by the plain F1 Gigahorse is first on the via-IR and newest-compiler slices (see [Plain precision, recall and F1](#plain-precision-recall-and-f1)). laymark's lead over Gigahorse clears zero on every shipped slice and, on the full set, on the headline, legacy, via-IR and newest-compiler slices; on the full set's namespaced slice it is 5.7 (-0.6, 12.0), which does not. The headline lead no longer reaches the 5 points set as the bar: its lower bound is 2.0 on the full set and 2.1 on the shipped set. The tables in this report and in the README are the new ones; the first benchmark's column in [Old and new](#old-and-new) is as published and does not use the exclusion.

**Update, 28 December 2026.** The maintainer of evmole, the library laymark is built on, ran this benchmark on the decompiler at [evmole.com](https://evmole.com/), which they describe as built on top of the evmole library with additional analysis, and [posted the result](https://github.com/cdump/evmole/issues/39#issuecomment-8150052473). It is their run, with our contracts ([the 1,490 shipped headline ones](#shipped-subset), at commit 30d648f) and our scorer, and we have not reproduced it. The version is [`20261227-a7f6ea6`](https://github.com/cdump/evmole/issues/39#issuecomment-8180634419); the decompiler is not open source. It is also not what the evmole rows in this report measure: those are the library, version 0.10.1, which scores 76.1 on the same contracts. Their figures, beside those of laymark 0.1.7 from this report:

| Shipped headline | evmole.com decompiler (their run) | laymark 0.1.7 |
| --- | ---: | ---: |
| Weighted score | 93.0 | 93.5 |
| Legacy pipeline | 94.3 | 95.0 |
| Via-IR pipeline | 90.0 | 90.0 |
| ERC-7201 namespaced | 70.3 | 75.7 |
| Precision | 98.1 | 94.8 |
| Recall | 97.6 | 96.4 |
| F1 | 97.9 | 95.6 |
| Reader and writer overlap | 96.3 | 88.7 |

The decompiler is ahead on precision, recall, F1 and reader and writer overlap, by the widest margin on the last. By the weighted score the two are about level on the headline (0.5 apart) and on legacy (0.7), and equal on via-IR; laymark is higher on ERC-7201 (75.7 against 70.3), a slice of 119 contracts whose figures are rough. The posted result has no timing, and without the decompiler's predictions we cannot put an interval on any of these differences. Where this report says that laymark leads, is first or scores highest, it means among the tools we ran ourselves.

**Update, 30 December 2026.** 0.1.8 corrects the reader and writer lists on Solidity, reports them on Vyper, and finds some Vyper variables that earlier versions missed. On the 1,490 shipped headline contracts its weighted score, precision, recall and F1 are those of 0.1.7 to one decimal, and reader and writer overlap goes from 88.7 to 93.1. The evmole library here is 0.10.2; the older tables in this report use 0.10.1.

| Shipped headline | laymark 0.1.8 | evmole library 0.10.2 | evmole.com decompiler (their run) |
| --- | ---: | ---: | ---: |
| Weighted score | 93.5 (91.9, 94.7) | 76.0 (72.2, 79.5) | 93.0 |
| Precision | 94.8 | 80.1 | 98.1 |
| Recall | 96.4 | 89.0 | 97.6 |
| F1 | 95.6 | 84.3 | 97.9 |
| Reader and writer overlap | 93.1 | 87.7 | 96.3 |
| Median time a contract | 17 ms | 9 ms | not reported |

laymark runs at the 40 ms budget of `--serve`; the evmole library has none. The evmole.com figures are those of 28 December. Its decompiler is ahead on precision, recall, F1 and reader and writer overlap, and its weighted score, 93.0, is inside laymark's interval. Without its predictions we cannot compare the two contract by contract.

**Update, 31 December 2026.** 0.1.9 reads more variables correctly from the same bytecode, and reader and writer overlap on the 1,490 shipped headline contracts stays 93.1.

| Shipped headline | laymark 0.1.9 | evmole library 0.10.2 | evmole.com decompiler (their run) |
| --- | ---: | ---: | ---: |
| Weighted score | 93.8 (92.3, 95.0) | 76.0 (72.2, 79.5) | 93.0 |
| Precision | 95.5 | 80.1 | 98.1 |
| Recall | 96.6 | 89.0 | 97.6 |
| F1 | 96.0 | 84.3 | 97.9 |
| Reader and writer overlap | 93.1 | 87.7 | 96.3 |
| Median time a contract | 16 ms | 8 ms | not reported |

The evmole.com figures are those of 28 December. Its decompiler is ahead on precision, recall, F1 and reader and writer overlap, and its weighted score, 93.0, is inside laymark's interval.

**Contracts outside the benchmark.** A second set has 600 contracts verified on Sourcify, 200 Vyper (39 on 0.3.10, 10 on 0.4.0, 6 on 0.4.1 and 145 on 0.4.3) and 400 Solidity, across 31 chains, testnets included. The set was fixed before either tool ran on it, its labels come from recompiling the verified sources, and it was screened against the benchmark's contracts and earlier development contracts for shared addresses, runtime code, source, selectors and opcode sequences. laymark runs with `--serve --steps 100000000`, which cuts no contract short, and neither tool reports an error.

| laymark 0.1.9 / evmole library 0.10.2 | All 600 | Vyper 200 | Solidity 400 |
| --- | ---: | ---: | ---: |
| Weighted score | 80.53 / 47.97 | 63.76 / 6.86 | 88.91 / 68.53 |
| Precision | 94.38 / 67.97 | 91.55 / 32.19 | 95.79 / 85.85 |
| Recall | 91.78 / 75.27 | 78.43 / 34.73 | 98.45 / 95.53 |
| F1 | 92.01 / 68.91 | 83.01 / 29.50 | 96.51 / 88.62 |
| Reader and writer overlap | 89.24 / 81.84 | 85.71 / 75.54 | 90.95 / 84.30 |
| Median time a contract, ms | 31.53 / 20.37 | 7.98 / 34.56 | 56.37 / 18.52 |

Precision, recall and F1 here are means over contracts, not sums of variable matches as in the table above. Each tool's overlap is over the contracts where a variable it matched has a reader or a writer in the source (590 for laymark and 553 for the evmole library, of 600). On the contracts the two share, laymark's overlap lead is 7.31 points (95% interval 5.95 to 8.60; 551 contracts) on all, 9.03 (4.93 to 13.25; 153) on Vyper and 6.65 (5.93 to 7.34; 398) on Solidity, with near-duplicate contracts resampled together.

The Vyper lists cost time. On 0.1.8, a build without the Vyper changes had a median of 15.56 ms on this set, against 44.44 ms with them, and on the Vyper contracts 0.24 against 9.07 ms. On Solidity the two builds scored the same, and their medians were about 1% apart (91.88 and 92.94 ms). With 0.1.9 the evmole library is faster overall (20.37 ms) and on Solidity (18.52 against 56.37 ms); laymark is faster on Vyper (7.98 against 34.56 ms). These are times with no budget, not the 40 ms ones above.

Known limits of the reader and writer lists:

- On Vyper, a loop over a string or fixed array can also list its function against the variables stored after it.
- On Vyper, a function that sets an element of a dynamic array without changing its length is not listed as a writer.
- On Vyper, each function is followed only up to a fixed bound, so some of its accesses can be missed.
- Setting a `string` or `bytes` reads its old length, so the setter is also listed as a reader.
- A write to part of a variable can be missed when no other function is seen writing the whole of it, as in some unoptimised via-IR builds.
- An unrelated comparison can make neighbouring variables look like one fixed array, and some arrays can keep partial lists when the step budget runs out.

This benchmark replaces the first one (371 shipped contracts (262 in the headline), 318 in the full headline, 471 in all), whose design is still in [PREREGISTRATION.md](PREREGISTRATION.md) and [EXTENSION-PREREGISTRATION.md](EXTENSION-PREREGISTRATION.md) and whose shipped rows are in `data/first/`. The two are compared at the end. That benchmark's extension did not run its planned Gigahorse comparison; this one runs Gigahorse on every contract.

## Sets and denominators

Three counts appear in this repository, and each number says which it uses:

| Count | Contracts | Used for |
| --- | ---: | --- |
| Shipped headline | 1,490 | the README tables, and the "shipped" tables below. The rarity weights count the shipped rows (1,509) |
| Headline | 1,724 | the full-set tables below. The weights count all 1,788 labelled rows |
| All labelled | 1,788 | the Vyper and namespaced slices, which take rows from outside the headline |

The shipped rows are the ones whose sources are open-licensed; they are a subset, not a sample, and the licence is the only filter. This report also scores the full headline set (1,724) and all 1,788 labelled rows; those runs change the rarity weights and the scores, because the open-licence contracts are the easier ones: each tool we ran scores higher on the shipped headline (laymark 93.8 against 91.8 on the full one), while laymark's lead over Gigahorse is about the same (4.3 points against 4.0). On each slice the order of the four tools is the same in the shipped and the full runs.

## Where it leads, and where it does not

These comparisons are with the tools we ran. The evmole.com decompiler, in its maintainer's own run, is ahead of laymark on precision, recall, F1 and reader and writer overlap (see the update of 28 December 2026 above).

- On the headline laymark scores 93.8 and Gigahorse 89.5, a lead of 4.3 points (interval 2.5 to 6.4); heimdall-rs scores 72.3 and evmole 76.1, so the leads over them are 21.5 and 17.8.
- By the plain F1 the two top tools we ran are closer, and Gigahorse is ahead on the via-IR slice (F1 93.4 against laymark's 93.0). Gigahorse has the higher precision on the headline (97.1 against 95.5); laymark has the higher recall (96.6 against 92.0). See [Plain precision, recall and F1](#plain-precision-recall-and-f1).
- Against Gigahorse by slice (points, with whether the interval clears zero): legacy (solc's older pipeline) 2.8 (leads), via-IR (its newer one, through an intermediate representation) 7.6 (leads), ERC-7201 namespaced 11.6 (leads). On the legacy slice evmole scores 86.5, above heimdall-rs (77.1) and below Gigahorse (92.7).
- On the newest solc releases, 335 contracts built with solc 0.8.32 and 0.8.36 to 0.8.39 (releases absent from laymark's original development data), laymark leads Gigahorse: 3.9 points (interval 1.0 to 8.2); against evmole 19.9 points (interval 16.1 to 25.4).
- The selectors it lists are a secondary output. Up to 0.1.7 they are about level with the evmole library 0.10.1's: 88.7 against 87.8 on reader and writer overlap, and 92.9 against 92.6 when each variable's readers and writers are pooled into one set (a variant we added after the design was fixed). On packed slots those versions sometimes credit a write to the neighbouring field. 0.1.8 and 0.1.9 score 93.1 on reader and writer overlap (see the updates of 30 and 31 December 2026 above).
- The evmole library is the one tool we ran that is faster than laymark: 0.61x laymark's median time in the README table, and in an earlier back-to-back pass 9.9 ms in process against 16.4 ms for the 0.1.0 build. laymark is about 13x faster than heimdall-rs. 0.1.4 was about 168x faster than Gigahorse, with Gigahorse timed on its own over a sample of 300 shipped contracts (the first run's 230x was an upper bound from a run beside other work; see [Gigahorse timed again](#gigahorse-timed-again)).
- Vyper scores 73.8 on 41 contracts (the other tools we ran score 2.4 or less) and, measured on 0.1.6, 58.4 on a held-out set of 352 contracts across releases 0.2.16 to 0.4.3 (0.1.5 scored 33.0 there), both below the Solidity numbers; see [Vyper](#vyper). Those contracts' sources are not open-licensed, so none ship here and these figures cannot be reproduced from this repository.
- Not measured: solc below 0.8 (10 of the 1,788 labelled contracts, none older than 0.5.16), Huff and Yul code, EIP-2535 diamonds, obfuscated code, and contracts that were never verified on Sourcify, which the benchmark cannot label.
- Three counts are small: ERC-7201 namespaced has 119 shipped contracts (170 in the full set, against a planned minimum of 200) and laymark scores 75.9 there; Vyper has 41 contracts, none shipped (the design calls under 100 rough); and the shipped headline is 1,490 against a planned minimum of 1,500. Treat those figures as rough.

## Data

Solidity and Vyper contracts verified on Sourcify from 1 November to 10 December 2026 (the Sourcify export of 10 December 2026, newest compilation 2026-12-10T02:08Z), deployed on a mainnet on or after 1 November, one per distinct runtime code, recompiled and labelled with the compiler's storage layout, with struct members, static-array elements and ERC-7201 namespaces expanded. A variable is kept when the source shows an external function reading or writing it. The four parts of the design:

| Part | Walked | Labelled | Development data | No reachable variable | No ERC-7201 in sources | Duplicate code | In the set |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1. After the cutoff (8 to 10 December) | 1,887 | 1,416 | 158 | 313 |  | 109 | 1,307 |
| 2. Newer-compiler extension (3 to 8 December) | 327 | 241 | 19 | 67 |  | 38 | 203 |
| 3. 1 November to 3 December: fillers and ERC-7201 top-up | 480 | 243 | 28 | 47 | 162 | 6 | 237 |
| 4. Vyper census | 53 | 41 | 0 | 12 |  | 0 | 41 |


In the "No reachable variable" column, part 1's 313 is 312 contracts with no variable reachable from an external function and 1 whose label could not be built.

Shipped headline set. Most are from the last days of the window: 1,119 of the 1,490 were verified on 8 to 10 December, 182 come from a pool built with the newest compilers (3 to 8 December), and 189 are fillers from 1 November to 3 December.

**Runtime code and near-duplicates.** No contract shares runtime code (compared with the metadata stripped) or an address with laymark's development data: 205 candidates were dropped for it before scoring. That is not the same as being unrelated. 313 of the 1,788 labelled contracts, 279 of the 1,509 shipped, have at least 80% of their dispatch selectors in common with some contract of the development data (Jaccard index of the PUSH4 selector sets, at least 4 selectors each): forks, clones and redeployments with small changes. They are kept in every table and flagged; "Headline without near-duplicates" drops them.

| Slice | Labelled | Shipped | Near-duplicates (labelled) |
| --- | ---: | ---: | ---: |
| Headline | 1,724 | 1,490 | 312 |
| Legacy pipeline | 1,160 | 1,024 | 262 |
| Via-IR pipeline | 564 | 466 | 50 |
| Newest compilers | 369 | 335 | 95 |
| Namespaced (ERC-7201) | 170 | 119 | 7 |
| Vyper census | 41 | 0 | 0 |
| All rows | 1,788 | 1,509 | 313 |


None of the 1,490 shipped headline contracts shares runtime code with the data laymark was built on. 278 of them do share at least 80% of their function selectors with a contract in that data, and the shipped table without those 278 reads laymark 93.2, Gigahorse 88.2, heimdall-rs 68.9 and evmole 74.5.

**How the build ended.** The walk of part 3 (the pre-3 December fillers and the ERC-7201 top-up) stopped after 180 of its 2,700 further candidates, because Sourcify was serving about two contracts a minute by then. The set therefore holds 1,788 labelled contracts, not 2,000: 214 fillers were available against the 426 a full 2,000 would have needed. Two slices are under their planned minimum and are rough: ERC-7201 namespaced (170 labelled, 119 shipped, against 200) and the shipped headline (1,490 against 1,500). Set before any scored run, in the amendments to registration-2k.md.

**Checks that the score cannot be gamed**, from the design, on the labels alone: an empty answer scores 0.00 points on the full set (0.00 shipped); giving every contract the 3, 8 or 20 most common tuples of the other contracts scores 0.21, 0.09 and 0.07 points (0.25, 0.10 and 0.09 shipped). The design asks for "close to zero"; every figure is below 0.3 points.

Each row of `data/holdout.jsonl` holds the chain, address, compiler, pipeline (`legacy` or `via_ir`), source licences, slice flags (`headline`, `random_sample`, `namespaced_sample`, `compiler_unseen`, `flagged`), the runtime code and the labelled variables.

## Score by slice, full set

Rarity-weighted score (%): each true variable weighs 1/df, df being the number of contracts of the set that hold the same (slot, offset, width, kind), and every wrong extra costs one variable. A contract's score is the weight found exactly, over the weight of all its true variables plus 1 for every wrong extra variable the tool reports; the table is the mean over contracts, so a tool that guesses too much loses points. "Via-IR" is solc's newer compilation pipeline, through an intermediate representation; "Newest compilers" are the headline contracts built with solc 0.8.32 and 0.8.36 to 0.8.39, releases absent from laymark's original development data.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole | storage-layout-extractor | sevm |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Headline | 1,724 | 91.8 | 87.8 | 70.6 | 74.3 | 52.6 | 11.3 |
| Legacy pipeline | 1,160 | 92.6 | 89.9 | 74.7 | 84.0 | 51.0 | 11.0 |
| Via-IR pipeline | 564 | 90.1 | 83.3 | 62.2 | 54.4 | 55.8 | 12.1 |
| Newest compilers | 369 | 90.7 | 86.4 | 72.2 | 71.0 | 63.0 | 9.7 |
| Namespaced (ERC-7201) | 170 | 62.2 | 56.4 | 40.8 | 51.3 | 25.7 | 1.9 |
| Vyper census | 41 | 73.8 | 0.0 | 0.1 | 2.4 | 0.0 | 0.0 |
| Headline without near-duplicates | 1,412 | 90.8 | 86.2 | 67.1 | 72.8 | 48.3 | 11.0 |


The regime-balanced headline of the design is the mean of the legacy and via-IR slice scores, so the larger regime does not decide it. Full set: laymark 91.3, Gigahorse 86.6, evmole 69.2, heimdall-rs 68.4, storage-layout-extractor 53.4, sevm 11.5. Shipped set: laymark 92.8, Gigahorse 87.6, evmole 69.8, heimdall-rs 69.5. Its order matches the headline's.

## laymark minus each rival, full set

Mean paired difference in points, with its 95% cluster-bootstrap interval (2,000 draws, seed 7).

| Slice | minus Gigahorse | minus heimdall-rs | minus evmole | minus storage-layout-extractor | minus sevm |
| --- | ---: | ---: | ---: | ---: | ---: |
| Headline | 4.0 (2.4, 6.0) | 21.2 (16.9, 25.8) | 17.4 (14.9, 20.2) | 39.2 (33.3, 44.9) | 80.4 (78.4, 82.3) |
| Legacy pipeline | 2.6 (1.1, 4.6) | 17.9 (13.6, 23.5) | 8.5 (6.0, 11.5) | 41.6 (33.9, 49.5) | 81.6 (79.4, 83.9) |
| Via-IR pipeline | 6.8 (3.7, 10.1) | 27.9 (23.7, 32.4) | 35.7 (30.1, 41.9) | 34.2 (30.2, 38.3) | 78.0 (73.5, 81.6) |
| Newest compilers | 4.4 (1.1, 8.6) | 18.5 (11.9, 27.1) | 19.8 (16.0, 24.8) | 27.8 (18.1, 39.9) | 81.1 (75.0, 85.1) |
| Namespaced (ERC-7201) | 5.9 (-0.5, 12.1) | 21.5 (14.8, 28.0) | 11.0 (5.6, 16.3) | 36.5 (29.1, 43.6) | 60.3 (53.3, 67.0) |
| Vyper census | 73.8 (62.0, 85.0) | 73.6 (61.7, 84.9) | 71.3 (59.6, 82.4) | 73.8 (62.0, 85.0) | 73.8 (62.0, 85.0) |
| Headline without near-duplicates | 4.6 (2.8, 6.5) | 23.8 (21.0, 27.0) | 18.0 (15.9, 20.2) | 42.5 (39.8, 45.7) | 79.9 (77.8, 82.1) |


## The bar we set

We set this bar in the design, before the scored runs. Against Gigahorse, the best of the other tools we ran, it is a headline lower bound of at least 5 points and a lower bound above zero on the legacy, via-IR and newest-compiler slices. The lower bounds of the cluster interval of the lead are, on the full set, headline 2.4, legacy 1.1, via-IR 3.7, newest compilers 1.1; on the shipped set, headline 2.5, legacy 1.2, via-IR 4.1, newest compilers 1.0. The lower bound above zero on the three slices is met on both sets. The headline lower bound of 5 points is not: with the five fixed slots excluded the lead is smaller, and the bar stays as set. The lead over each rival on each slice is in the tables above.

## Shipped subset

What `run.sh` scores: the 1,490 shipped headline contracts and their slices. The rarity weights count the 1,509 shipped rows.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole |
| --- | ---: | ---: | ---: | ---: | ---: |
| Headline | 1,490 | 93.8 | 89.5 | 72.3 | 76.1 |
| Legacy pipeline | 1,024 | 95.5 | 92.7 | 77.1 | 86.5 |
| Via-IR pipeline | 466 | 90.1 | 82.5 | 61.9 | 53.1 |
| Newest compilers | 335 | 92.7 | 88.7 | 74.7 | 72.8 |
| Namespaced (ERC-7201) | 119 | 75.9 | 64.3 | 46.3 | 58.9 |
| Headline without near-duplicates | 1,212 | 93.2 | 88.2 | 68.9 | 74.5 |


| Slice | minus Gigahorse | minus heimdall-rs | minus evmole |
| --- | ---: | ---: | ---: |
| Headline | 4.3 (2.5, 6.4) | 21.5 (16.5, 26.8) | 17.8 (14.9, 21.0) |
| Legacy pipeline | 2.8 (1.2, 4.8) | 18.4 (13.5, 24.9) | 9.0 (6.3, 12.5) |
| Via-IR pipeline | 7.6 (4.1, 11.5) | 28.3 (23.7, 33.2) | 37.0 (30.9, 43.4) |
| Newest compilers | 3.9 (1.0, 8.2) | 18.0 (10.9, 27.3) | 19.9 (16.1, 25.4) |
| Namespaced (ERC-7201) | 11.6 (3.8, 19.2) | 29.6 (21.5, 37.2) | 17.0 (10.5, 23.2) |
| Headline without near-duplicates | 5.0 (3.2, 6.9) | 24.3 (21.1, 27.9) | 18.7 (16.5, 21.1) |


## Plain precision, recall and F1

The score is not the percent of variables found, so the plain measure is reported beside it. A variable is right when slot, offset, width and kind all match. Precision is right over predicted variables and recall is right over true variables, both summed over the slice's contracts, so a contract with many variables weighs more; F1 is their harmonic mean. Shipped headline:

<!-- plain:start -->
| Tool | Precision | Recall | F1 | Right | Predicted | True |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| laymark | 95.5 | 96.6 | 96.0 | 17,872 | 18,721 | 18,493 |
| Gigahorse | 97.1 | 92.0 | 94.5 | 17,009 | 17,518 | 18,493 |
| evmole | 80.1 | 89.0 | 84.3 | 16,461 | 20,550 | 18,493 |
| heimdall-rs | 94.2 | 80.3 | 86.7 | 14,852 | 15,772 | 18,493 |

<!-- plain:end -->

Among the four tools above, the plain measure keeps laymark first and Gigahorse second on the headline, as the score does, and swaps the two weaker tools (by score: evmole 76.1, heimdall-rs 72.3; by F1: heimdall-rs 86.7, evmole 84.3). Of the four, laymark has the highest recall (96.6) and F1 (96.0), but not the highest precision: Gigahorse has 97.1 against laymark's 95.5. On each of the four slices it keeps the same order of the rivals as the score. It does not keep laymark first everywhere: Gigahorse's F1 is higher than laymark's on the via-IR slice (F1 93.4 against 93.0; by the score laymark leads, 90.1 against 82.5). Gigahorse's higher precision outweighs laymark's higher recall in F1 there.

Full headline. One contract of the full set, `56:0x2121f767056ceb9aeffc6136e6b16b7e4f34d68e`, holds a static array of 10,000 elements that the compiler's layout expands into 10,018 labelled variables, 32% of the 31,274 true variables in the full-headline table below. No tool we ran recovers them: each of the four in the README table finds between 18 and 22 of them (the first few slots) and scores under 0.1% on this contract. It is unlicensed, so it is not in the shipped tables; the sums below include it.

| Tool | Precision | Recall | F1 | Right | Predicted | True |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| laymark | 92.9 | 65.7 | 76.9 | 20,523 | 22,097 | 31,253 |
| Gigahorse | 93.0 | 62.2 | 74.5 | 19,436 | 20,910 | 31,253 |
| heimdall-rs | 92.1 | 54.5 | 68.5 | 17,030 | 18,492 | 31,253 |
| evmole | 78.2 | 60.7 | 68.3 | 18,959 | 24,232 | 31,253 |
| storage-layout-extractor | 91.0 | 51.1 | 65.5 | 15,981 | 17,555 | 31,253 |
| sevm | 46.9 | 28.6 | 35.5 | 8,926 | 19,040 | 31,253 |


The same measure taken per contract and then averaged over contracts, full headline:

| Tool | Precision | Recall | F1 | Selector overlap | Pooled overlap |
| --- | ---: | ---: | ---: | ---: | ---: |
| laymark | 96.8 | 98.2 | 96.9 | 92.5 | 94.1 |
| Gigahorse | 96.2 | 97.2 | 95.7 | n/a | n/a |
| heimdall-rs | 91.7 | 88.1 | 88.8 | 69.8 | 75.7 |
| evmole | 89.2 | 96.2 | 90.5 | 87.4 | 92.4 |
| storage-layout-extractor | 86.1 | 84.2 | 83.9 | n/a | n/a |
| sevm | 51.4 | 46.6 | 47.3 | n/a | n/a |


The plain measure changes the order of the tools on these slices, and on no other:

| Set | Slice | Order by score | Order by F1 |
| --- | --- | --- | --- |
| Full | Via-IR pipeline | laymark 90.1, Gigahorse 83.3, heimdall-rs 62.2, storage-layout-extractor 55.8, evmole 54.4, sevm 12.1 | laymark 93.4, Gigahorse 93.4, storage-layout-extractor 82.3, heimdall-rs 82.3, evmole 73.4, sevm 39.1 |
| Full | Newest compilers | laymark 90.7, Gigahorse 86.4, heimdall-rs 72.2, evmole 71.0, storage-layout-extractor 63.0, sevm 9.7 | laymark 46.5, Gigahorse 44.9, evmole 42.1, heimdall-rs 40.2, storage-layout-extractor 38.0, sevm 21.1 |
| Shipped | Via-IR pipeline | laymark 90.1, Gigahorse 82.5, heimdall-rs 61.9, evmole 53.1 | Gigahorse 93.4, laymark 93.0, heimdall-rs 81.5, evmole 72.2 |
| Shipped | Headline without near-duplicates | laymark 93.2, Gigahorse 88.2, evmole 74.5, heimdall-rs 68.9 | laymark 96.0, Gigahorse 94.0, heimdall-rs 85.7, evmole 85.2 |


On the shipped headline the two orders agree on the first two places and differ on the last two. Among the tools we ran, laymark is first on every slice by the score; by F1 Gigahorse is first on the shipped via-IR slice.

## Selectors

Selector overlap is the reader and writer Jaccard of the design: for each matched variable whose label has a reader or a writer, the mean of the Jaccard index of the reader sets and that of the writer sets (two empty sets count as 1), averaged per contract and then over contracts. Pooled overlap merges a variable's readers and writers into one set first; it is a variant we added, not part of the design. Gigahorse, storage-layout-extractor and sevm report no selectors.

Full headline: laymark 88.2 against evmole 87.4 (92.7 against 92.4 pooled); heimdall-rs 69.8 (75.7 pooled). Shipped headline: laymark 88.7 against evmole 87.8 (92.9 against 92.6 pooled). Pooling roles does not separate laymark from evmole (the pooled variant is an extra we added after the design was fixed, which names only the reader and writer measure). These are figures for 0.1.7 and earlier, which report no selectors on Vyper and on packed slots sometimes credit a write to one field to its neighbour; for 0.1.8 and 0.1.9 see the updates of 30 and 31 December 2026. Selectors are a secondary output. The reader and writer lists move a little between runs, because the wall-clock budget cuts some contracts short at different points: two runs of the same build on a quiet machine differ in the layout of 4 of 1,788 contracts and in the readers or writers of a further 179, and the shipped headline's selector overlap reads 88.7 and 88.7 (92.9 and 93.0 pooled). `--steps` makes a run repeatable.

## Intervals

The interval in the README is a cluster bootstrap. Contracts whose selector sets have a Jaccard index of at least 0.8 (at least 4 selectors each) are joined into clusters, transitively, and each of 2,000 draws samples as many clusters as there are, with replacement; differences between tools use the same draws. The plain bootstrap resamples contracts alone. The design forms clusters over the full labelled set; the shipped table here forms them among the shipped rows, and the full-set tables among all labelled rows. Shipped headline (1,116 clusters among 1,490 contracts):

|  | Score or difference | 95% interval, contracts resampled alone | 95% interval, clusters resampled |
| --- | ---: | ---: | ---: |
| laymark | 93.8 | 92.7, 94.8 | 92.3, 95.0 |
| Gigahorse | 89.5 | 88.2, 90.8 | 87.0, 91.7 |
| heimdall-rs | 72.3 | 70.3, 74.2 | 66.7, 78.0 |
| evmole | 76.1 | 74.0, 77.9 | 72.2, 79.5 |
| laymark minus Gigahorse | 4.3 | 2.8, 5.7 | 2.5, 6.4 |
| laymark minus heimdall-rs | 21.5 | 19.5, 23.5 | 16.5, 26.8 |
| laymark minus evmole | 17.8 | 16.0, 19.6 | 14.9, 21.0 |


Interval widths, clusters against contracts alone: laymark 2.7 against 2.1; Gigahorse 4.7 against 2.6; heimdall-rs 11.3 against 3.8; evmole 7.3 against 3.9. The clustering joins 374 contracts to others, and the resampled intervals are wider, as they should be, with every lead still clear of zero where it was. One cluster holds 208 of the 1,490 contracts (14%) and the next largest holds 18: a single family that large is resampled as one unit, which widens the intervals.

## The 40 ms budget

The README table runs `laymark --serve`, which gives each contract 40 ms (a lookup of one contract gets 2000 ms). On the 1,490 shipped headline contracts, 0.1.9 reported `truncated` on 765 (51%) in one run on the M4. Runs of 0.1.0 cut 763 (51%) and, beside other jobs, 822 (55%), so the share moves with the machine's speed and load. Scored with `--steps 100000000`, which cuts none of them short, laymark reads 93.6 (92.1, 94.9) against 93.8, and leads Gigahorse by 4.1 (2.4, 6.2) against 4.3. The longer analysis finds one fewer right variable (17,871 against 17,872) and reports 168 more wrong ones, so precision is 94.6 against 95.5 and recall 96.6 in both. The 40 ms table stays the headline because it is the measured run, and it is 0.2 points higher than the unbounded one. To reproduce the unbounded score, run `benchmark/run_lineserver.py` as `run.sh` does with `--steps 100000000` after `--serve` and score its output with `benchmark/score.py`; the `truncated` flag of every contract is in the output.

## Mapping evmole's kinds

evmole reports a type string for each storage record, and `rivals/evmole_storage.py` maps it to laymark's four kinds: `mapping(…)` is `map`, a trailing `[]` is `dyn_array`, `bytes` and `string` are `bytes`, `bool`, `address`, `intN`, `uintN` and `bytesN` are `scalar` of the width the name gives, and any other type is a 32-byte `scalar`. To see whether the mapping costs evmole points, the shipped headline was scored again on slot, offset and width only (`score.py --ignore-kind`), so a wrong kind costs nothing (the rarity weights are recomputed without the kind, so the score can still move either way): evmole reads 75.7 (71.7, 79.2) against 76.1 with kinds, and laymark's lead over it is 18.4 (15.4, 21.6) against 17.8. The mapping is not what gives laymark its lead over the library. evmole's predictions are not shipped; these figures use the archived run behind the table, and `run.sh` reproduces its predictions exactly (all 1,509 shipped contracts match).

## Speed

Wall time per contract over the 1,724 headline contracts of the full benchmark (the evmole timeout below is outside them) on one Apple M4, one contract at a time. laymark, evmole, storage-layout-extractor and sevm are timed from request to answer over a pipe after a warm-up call; evmole runs in a Python process. heimdall-rs includes starting its process (it has no server mode) and laymark's times do not. Gigahorse is the sum of its logged stage times, inside Docker on the same machine. laymark and evmole were run by themselves for this report, with only other jobs on the machine (load average 2 to 4), and so was the pass described under the table (load average 2 to 3); heimdall-rs ran by itself the same way (load average 2). storage-layout-extractor and sevm ran earlier alongside other jobs (load average 7 to 25), and Gigahorse ran for several hours with two jobs of its own at a time and other work next to it, so those three times are upper bounds and their ratios to laymark are approximate. p99 is the nearest-rank value. Each rival runs at its latest release (for Gigahorse, which has no release, its latest commit, `e5a3a26`, for the scores; its times are from the earlier run at `96a8bb7`, see [Gigahorse timed again](#gigahorse-timed-again)) through an adapter we wrote; [rivals/README.md](rivals/README.md) lists every option, and evmole has no storage options to set.

Full headline (1,724 contracts), with the 0.1.0 build:

| Tool | Median | p99 | Max | No answer |
| --- | ---: | ---: | ---: | ---: |
| laymark | 19 ms | 44 ms | 46 ms | 0 |
| Gigahorse | 4.0 s | 41.9 s | 132.8 s | 1 |
| heimdall-rs | 221 ms | 764 ms | 14.0 s | 2 |
| evmole | 11 ms | 177 ms | 2.6 s | 0 |
| storage-layout-extractor | 47 ms | 9.3 s | 60.0 s | 6 |
| sevm | 5 ms | 26 ms | 60 ms | 0 |


heimdall-rs's 2 contracts stopped at its memory ceiling are timed to the stop (6.3 s and 14.0 s), so its Max is not a ceiling. In a run of 31 December 2026 over the same contracts, 0.1.9 has a median of 19 ms, a p99 of 44 ms and a maximum of 48 ms and answers every contract; 0.1.8 in the same session has 19, 43 and 45 ms.

Over the 1,509 shipped contracts behind the README table (the 1,490 of its headline give the same figures at this precision), the medians with the 0.1.0 build are laymark 17 ms, Gigahorse 3.9 s, heimdall-rs 220 ms and evmole 10 ms. The README's "median of 16 ms" is 0.1.9 on the 1,490 of its headline, in the run of 31 December 2026. The README's Gigahorse time ratio is not from this run: see [Gigahorse timed again](#gigahorse-timed-again).

Timing evmole's Python adapter against its own Rust crate, built with the release profile evmole ships. A back-to-back pass of the 0.1.0 build over the 1,509 shipped contracts (three rounds, one tool after another): laymark 16.4 ms, evmole through Python 10.1 ms, evmole's storage pass in process through its Rust crate 9.9 ms (per-round medians laymark 16.4, 16.3, 16.4 ms; evmole-py 10.1, 10.2, 10.0 ms; evmole-native 9.9, 9.9, 10.0 ms). In process, evmole takes about as long as through the Python pipe, so the pipe is not what makes it slow or fast; laymark's time is above the in-process figure. The README's time column is the run.sh measure, through Python, as laymark is measured through a pipe; both ratios are in this report.

The time ratios also move with the machine and its load: across our reruns on the M4 heimdall-rs read 11x to 14x and evmole 0.59x to 0.64x; on the CI runner they read 7.7x and 0.67x. CI does not gate the time column.

### Gigahorse timed again

The first run's Gigahorse time (3.9 s over the 1,509 shipped contracts, 230x in earlier versions of the table) was an upper bound: that run was built at `-O1`, ran two jobs at a time and shared the machine with other work. The README table now takes the Gigahorse time from a second run with its best build, one job at a time: the same revision (`96a8bb7`) and storage client built at `-O3` (the five logic files compiled one after another, about 12 minutes and 3.5 GB at the peak, which fits the 6 GB VM), run with `-T 60 -j 1` in the same Docker VM on the same M4. The sample is 300 of the 1,490 shipped headline contracts, drawn with `random.Random(20261213).sample` over the sorted ids. laymark 0.1.4 was timed on the same 300 right after, three runs (18.5, 18.7 and 18.7 ms; 0.1.5 reads 18.5 ms on the same contracts). Gigahorse's time is the sum of its logged stage times, as above. The scores use Gigahorse `e5a3a26`, run on GitHub Actions on 17 December 2026; the times in this section are from `96a8bb7` on the M4 and were not taken again, because a shared runner's times are not comparable with the M4's.

`data/gigahorse-timing.jsonl` holds, for each of the 300, that sum and laymark 0.1.4's time in the first of the three runs. `run.sh` takes the Gigahorse time in the table from it (`score.py --timing`) and the scores from `data/gigahorse.jsonl`. The time is the sum of Gigahorse's logged stage times and does not depend on the adapter, so the adapter correction leaves it unchanged.

| Run | Gigahorse | laymark | Ratio |
| --- | ---: | ---: | ---: |
| First run, the same 300 contracts | 4.0 s | 18.9 ms | 214x |
| Second run, one tool after the other (1-minute load 1.7 to 4.9) | 3.1 s | 18.5 ms (18.5, 18.7, 18.7) | 168x (168, 166, 166) |
| Alternating per contract so both see the same load (1-minute load 3.5 to 9.2) | 3.3 s | 20.5 ms (22.0, 20.5, 19.4) | 161x (150, 161, 170) |

Gigahorse returned the same variables as in the first run on all 300 contracts, when both runs were read with the earlier adapter. The build is not the reason for the gap: the `-O1` and `-O3` builds, run back to back on the same 300 contracts in alternating order, have medians of 3.15 s and 3.12 s, with the same variables. Other work was still running on the machine (the 1-minute load average stayed between 1.7 and 4.9, Gigahorse's own job included), so 168x carries a few percent either way; the alternating run, which gives both tools the same load, reads 161x.

## The evmole timeout

One contract reached evmole's 60 s ceiling: `143:0x9a09ec1205bf6c4b1c853e849cd7ec23dfea842e`, a Vyper 0.3.10 contract of 13,225 bytes with 31 labelled variables. It is outside the shipped data (its sources are not open-licensed) and outside the headline, so no table in the README changes.

It is an evmole hang, not a harness problem. The Python adapter kills the evmole process at the ceiling and starts a new one. Calling evmole's Rust crate directly, in a bare program with no adapter, the same call (`contract_info` with storage on) was still running after 24 minutes 54 seconds at 100% CPU, with resident memory swinging between 0.01 and 4.9 GB, when we killed it. The harness does not cap evmole's work; the ceiling only stops waiting for it.

With that contract left out for every tool, the full-set Vyper slice reads laymark 74.9, evmole 2.5 (with it: 73.8 and 2.4), and the other slices move by at most 0.01 points. Other tools reached their ceiling too: heimdall-rs on 2 contracts (both at its 2 GB memory ceiling rather than the time ceiling), storage-layout-extractor on 6 contracts and Gigahorse on 1 contract. With the contracts that reached any ceiling left out for every tool (10 contracts), the full headline reads laymark 91.8, Gigahorse 87.9, heimdall-rs 70.8, evmole 74.3, storage-layout-extractor 52.8, sevm 11.3.

## Old and new

|  | First benchmark | This benchmark |
| --- | ---: | ---: |
| Shipped headline contracts | 262 | 1,490 |
| laymark score | 93.6 (91.1, 95.8) | 93.8 (92.3, 95.0) |
| Gigahorse score | 81.1 (77.2, 84.8) | 89.5 (87.0, 91.7) |
| heimdall-rs score | 69.9 (65.2, 74.3) | 72.3 (66.7, 78.0) |
| evmole score | 68.1 (63.5, 72.8) | 76.1 (72.2, 79.5) |
| laymark minus Gigahorse | 12.5 (8.9, 16.2) | 4.3 (2.5, 6.4) |
| Legacy: laymark, Gigahorse | 94.0, 86.2 | 95.5, 92.7 |
| Via-IR: laymark, Gigahorse | 93.4, 78.5 | 90.1, 82.5 |
| Namespaced: contracts; laymark, Gigahorse | 35; 79.9, 50.6 | 119; 75.9, 64.3 |
| Newest compilers: contracts; laymark, Gigahorse | 136; 92.5, 89.2 | 335; 92.7, 88.7 |
| Newest compilers: laymark minus Gigahorse | 3.3 (-1.5, 7.9) | 3.9 (1.0, 8.2) |
| Full headline: contracts | 318 | 1,724 |
| Full headline: laymark minus Gigahorse | 13.1 (9.6, 16.6) | 4.0 (2.4, 6.0) |
| Vyper: contracts; laymark | 38; 58.6 | 41; 73.8 |
| Selector overlap: laymark, evmole | 87.2, 86.1 | 93.1, 87.7 |
| Time relative to laymark: Gigahorse, heimdall-rs, evmole | 376.91x, 81.85x, 0.57x | 168x (against 0.1.4), 13x, 0.61x |


The first benchmark's numbers are as published in its report, except those that depend on Gigahorse. Its predictions for laymark, evmole and heimdall-rs were not shipped, only Gigahorse's, which are in `data/first/`, so the other tools' numbers are quoted, not recomputed. Gigahorse's scores are recomputed with the corrected adapter (7 of its 371 shipped rows change), and each lead over it is the published one moved by the change in Gigahorse's score, with its interval moved by the same amount, not resampled. The full-headline lead covers 56 contracts that are not shipped, so it was not recomputed and reads as published. The column does not use the exclusion of 17 December, which would need laymark's first-benchmark predictions; it stays as published on 16 December. The first benchmark's scores are on a different, smaller set, with different rarity weights, and are not comparable to the new ones point for point. The first benchmark also timed heimdall-rs through a sandbox launcher that cut its network and added about 1.3 s to each contract, so its heimdall-rs time ratio is too high; the new one is measured with no launcher.

## About the false-positive list

laymark's analysis sometimes reads a large constant in the bytecode as a hashed storage slot and reports a variable the contract does not declare. `junk_slot` in `src/engine.rs` drops those, mostly by rule: values below 2^64, `2^96 | seed` words from Solady's libraries, negative constants (top four bytes all ones), a `0x20` flag word, the four EIP-1967 slots, the words around array data areas, and constant-key mapping elements (`keccak256(abi.encode(key, slot))` for keys 0 to 3 and slots 0 to 255). The 12 hash-like constants that no rule describes are listed in [`src/false_positive_slots.txt`](../src/false_positive_slots.txt), one per line with a comment giving its preimage: OpenZeppelin 5 AccessControl role slots, an entry of a mapping keyed by a bytes32 name, two Solady seeds a few bits above the small-value rule, a reentrancy lock slot, a packed word, and namespace bases that `src/ns_table.rs` already holds. Releases up to 0.1.4 carried 40 values in a file called `large_blacklist.txt`, with no comments. 27 of them are covered by a rule, and 0.1.5 states the rule instead. Its output is byte-identical to 0.1.4's, in `--steps 100000000` mode, on all 1,788 benchmark contracts, the first benchmark's 371, the 334 pooled and 461 solc 0.9.0 contracts of the extension, and 1,497 contracts from laymark's development data. The array rule has since been widened to both sides of a data area and covers one more of the 40. A test fails if a listed value is also covered by a rule.

When it was fixed: the 40 values were committed on 9 December 2026 at 20:15 UTC and pushed at 20:31 UTC. The first benchmark's design ([PREREGISTRATION.md](PREREGISTRATION.md)) is dated 03:06 UTC on 10 December, more than six and a half hours later, and the first scored run of the 1,788-contract set started at 04:08 UTC on 11 December, about 32 hours later. No value was added after a scored run. 39 of the 40 fire on at least one of the 1,226 contracts laymark was developed on, and the benchmarks exclude every development contract by runtime code and address. Near-duplicates of development contracts are kept and flagged, so a value that recurs in a development family can fire on a relative of it in the benchmark; on the shipped headline without near-duplicates, the list changes the score by 0.1 points or less (92.63 against 92.57 at 40 ms in a re-run, 92.31 against 92.25 unbounded; both re-runs were taken before the exclusion of 17 December). This repository's history begins with 0.1.0 on 10 December, so those dates cannot be checked here: they come from the repository this one was developed in, and they are as self-reported as the timestamps in the design.

What it does to the numbers: removing all 40 values of the 0.1.4 list (the 12 above and the 28 the rules now cover), in a local build that is not shipped, changes the answer for 11 of the 1,788 contracts (7 of the 1,509 shipped) when the analysis runs unbounded. It adds 16 variables, none of them in the labels, and removes none. Scored the way each table was measured (the 40 ms `--serve` setting, same machine, same build):

| Published number | Published | All 40 values removed |
| --- | ---: | ---: |
| README headline, 1,490 contracts: laymark | 93.3 | 93.3 |
| Lead over Gigahorse | 13.0 (9.1, 17.5) | 13.0 (9.1, 17.5) |
| Plain precision, recall, F1 | 94.8, 96.5, 95.6 | 94.8, 96.5, 95.6 |
| Shipped via-IR slice | 90.1 | 90.0 |
| Shipped namespaced slice, 119 contracts | 73.5 | 73.0 |
| Full headline, 1,724 contracts | 91.3 | 91.2 |
| Full set, newest compilers: laymark; lead over Gigahorse | 90.0; 11.4 (6.5, 18.4) | 89.6; 11.0 (6.2, 17.9) |
| Full set, namespaced, 170 contracts | 60.5 | 60.2 |
| First benchmark headline, 262 contracts: laymark; lead | 93.6; 12.5 (8.9, 16.2) | 93.4; 12.3 (8.7, 15.9) |
| First benchmark, namespaced, 35 contracts | 79.9 | 78.2 |
| Extension, pooled 334 newer-compiler contracts; lead over evmole | 92.2; 20.9 (17.1, 24.9) | 92.1; 20.7 (16.9, 24.7) |
| solc 0.9.0, 461 contracts; lead over evmole | 91.4; 28.5 (24.8, 32.3) | 91.4; 28.5 (24.8, 32.2) |

The headlines move by at most 0.2 points; two runs of the same build differ by up to 0.1, and changing the time budget moves the first benchmark's headline by 0.3 (see the notes). Every interval that excluded zero still does. This table was made before the exclusion of 17 December and is not recomputed: its "Published" column holds the numbers published before that date. The leads over Gigahorse in the last column, and the first-benchmark lead in the middle one, are earlier values moved by the change in Gigahorse's score, with their intervals moved by the same amount; they are not fresh resamples. The largest change in any slice is 1.7 points, on the 35-contract namespaced slice of the first benchmark.

## Reproduce the table

```sh
git clone https://github.com/erratumxyz/laymark
cd laymark
bash benchmark/run.sh && python3 benchmark/check.py
```

You need `rustup` (the first build fetches the toolchain pinned in `rust-toolchain.toml`), Python 3.10 or newer with `venv` (`python3-venv` on Debian and Ubuntu), `curl`, `shasum`, and network access to fetch evmole and heimdall-rs once. `run.sh` runs laymark, evmole and heimdall-rs on every shipped contract and scores them with Gigahorse's shipped predictions. A run takes about 8 minutes on an Apple M4, the build and downloads of a first run included, peaks around 2.4 GB of memory (heimdall-rs, which is stopped at 2 GB on the 2 contracts it cannot finish), and leaves about 310 MB of build output. `check.py` passes when every score and interval end is within 1 point of the tables and every time ratio is at most twice the table's and on the same side of 1x; the benchmark runs `--serve`, whose wall-clock budget is 40 ms (a single CLI or MCP lookup defaults to 2000 ms), so a rerun can move the headline a little (two runs of an earlier build on a quiet machine read 93.3 and 93.3 on the headline, and one on a loaded machine 93.4).

The Gigahorse row is scored from predictions shipped in `data/`, made with our adapter (`rivals/gigahorse/`) at `-O1`, which gives each element of a static array its own variable as the answer key does, and its time comes from `data/gigahorse-timing.jsonl`; rerunning them needs Docker and several hours. laymark, evmole and heimdall-rs run live.

## Vyper

Two measurements cover Vyper. The 41 contracts of the full set are scored against a rebuilt answer key, and a held-out set of 352 contracts spans Vyper 0.2.16 to 0.4.3.

On the 41 contracts, every one of the 281 labels now traces to the compiler's own storage layout. The earlier key had two faults: variables of imported modules were missing, and interface-typed addresses were labelled 32 bytes instead of 20. Against the key as first published, 0.1.5 read 60.0 and 0.1.6 reads 60.1. Against the first correction (imported modules added, interface labels only partly fixed) they read 63.8 and 64.0. Against the rebuilt key they read 73.5 and 73.7 (interval 61.9 to 84.9 for 0.1.6; paired difference 0.2, interval 0.0 to 0.5, three contracts better and none worse). 0.1.9 reads 73.8 against it. The move from 63.8 to 73.5 comes from the key alone: four contracts each hold one interface-typed address labelled 32 bytes in the first correction, and each scores under 0.01 against that label and 1.0 against the right one, which is 9.7 points over 41 contracts. The engine moves little on these 41 because 36 of them are Vyper 0.4.3, and on the 0.4 line 0.1.5 and 0.1.6 score alike (78.2 and 79.1 on the held-out set).

The held-out set has 352 contracts in 315 clusters (3,571 variables), Vyper 0.2.16 to 0.4.3, taken from the public Sourcify export. It shares no contract and no template with the 41 or with the Vyper contracts the engine was developed on. Labels come from recompiling the verified sources and reading the compiler's layout. Rarity weights are counted over the set alone.

| | laymark 0.1.5 | laymark 0.1.6 | difference |
| --- | ---: | ---: | ---: |
| Score | 33.0 (28.2, 38.1) | 58.4 (53.0, 63.7) | 25.4 (20.3, 31.0) |
| Recall | 53.4 | 74.0 | |
| Precision | 4.1 | 90.5 | |
| Variables predicted | 46,964 | 2,922 | |

By release line, 0.1.6 against 0.1.5: 0.2.x 34.0 and 11.5 (33 contracts), 0.3.x 54.7 and 20.3 (237), 0.4.x 79.1 and 78.2 (82). The gain is on releases before 0.3.10, which 0.1.5 answers with a flood of invented variables (46,964 predicted across the set for 3,571 true ones); from 0.3.10 on the two builds are within 5 points of each other. The weakest releases with at least three contracts are 0.3.7 (30.4), 0.2.16 (34.0), 0.3.0 (41.7) and 0.3.9 (43.8). Releases before 0.2.16 are not measured, because those compilers cannot print a layout to label against.

On the held-out set 0.1.6 still misses `String` and `Bytes` variables (25 of 132 right, 78 not reported, 29 with the wrong kind), reads `int128` as 32 bytes instead of 16 (none of 11 right), reads 22 `uint256` variables as one byte wide and 10 `address` variables as 32 bytes, and mostly does not report struct-typed variables. The rivals were not run on this set.

## Notes

- Gigahorse ran in Docker at commit `e5a3a26`, its latest on 17 December 2026, with a client over its storage modelling library, compiled at `-O1` to fit a 6 GB VM, `-T 60 -j 2` (the run of 17 December used the same flags, on GitHub Actions, on the 1,509 shipped contracts; the 279 contracts of the full set that are not shipped were not run again, so the full-set tables hold `96a8bb7`'s predictions for them, read with the corrected adapter, and `e5a3a26`'s for the rest). A contract with no output counts as an empty answer; their number is in the speed table's last column. Its time ratio divides its summed stage times by laymark's time on the same contract, from a laymark run on the same machine; the first run's times (taken at `96a8bb7`, beside the predictions of `e5a3a26`) are in `data/gigahorse.jsonl` and the second run's, which the table uses, in `data/gigahorse-timing.jsonl` (see [Gigahorse timed again](#gigahorse-timed-again)).
- Gigahorse was run again at `-O3` with `-T 600` on the 51 shipped headline contracts where it misses the most true variables, which include its one contract with no answer. On the 50 that answer it returned the same variables as at `-T 60` when both were read with the earlier adapter, so no score or interval here moves (that rerun was at `96a8bb7`, the commit the first run used). Those 51 hold 1,111 of the 1,484 true variables it misses on the shipped headline (75%), which is why its pooled recall (92.0) is below its per-contract mean (97.4): without them the pooled recall is 97.5. The contract with no answer (18,533 bytes, via-IR, solc 0.8.30, 28 variables) runs out of memory: with the container capped at 5 GB and at 5.6 GB (of the VM's 6 GB) it stops without output at `-T 600` and at `-T 1800` alike, so time is not its limit.
- heimdall-rs ran with its own timeout at 55 s inside the 60 s ceiling and `--skip-resolving`, so it does not look up signatures online. It ran with no sandbox, like every other tool. It also has a memory ceiling of 2 GB of resident memory, checked every tenth of a second: on the 2 contracts it cannot finish it passes 7 GB when left alone, and the adapter stops it and counts an empty answer, as for a timeout.
- laymark's analysis stops at a wall-clock budget: 40 ms under `--serve`, which is the benchmark setting (a single CLI or MCP lookup defaults to 2000 ms), so a loaded machine can return slightly less. Two runs of the final build (`bb46644` of main) on a quiet machine read 93.3 and 93.3 on the shipped headline, before the exclusion of 17 December (with it that build reads 93.5 at 40 ms). The first run of the set used the build of main at `e28ec2b`, before two later changes to its source (`84a337c`, `bb46644`), on a machine with a load average of 7 to 11; it read 93.4 and differed from the final run in the layout of 15 of 1,788 contracts. The build and the load both differ between those two runs, and we did not separate them. The first benchmark measured pairs of runs on one machine differing on 26 and 44 of 371 contracts, with the same headline score to 0.1 points, and a headline that moved 0.3 points across budgets of 10 to 200 ms. `tolerance.json` allows 1 point.
- The Vyper slice rests on rows whose sources are not open-licensed; it is scored here from the unshipped rows and cannot be rebuilt from this repository.
- The first benchmark's extension ([EXTENSION-PREREGISTRATION.md](EXTENSION-PREREGISTRATION.md), `data/extension`) compared laymark with evmole only, because Gigahorse's benchmark build would not rebuild in time; its planned Gigahorse comparison went unrun. The larger set above runs Gigahorse on every contract. The extension's data stays for reference and is superseded.
- A cluster is a group of contracts whose selector sets overlap by 0.8 or more, so a family of forks is one draw in the bootstrap.
