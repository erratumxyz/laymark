# Benchmark report

The README table scores the 1,490 headline contracts of `data/holdout.jsonl`, which `run.sh` reruns from a fresh clone. This report covers the full benchmark: 1,788 labelled contracts, 1,724 of them in the headline, 41 Vyper and 23 namespaced extras. 1,509 of the 1,788 have every source file under an open-source licence identifier and ship in this repository; the rest are scored here and stay out. The design was fixed before any tool ran on a contract of this set and committed in `6608c4a` as [registration-2k.md](registration-2k.md). It has three dated amendments, two before the scored runs and one after, and none changes a label, a filter, a slice or a scoring rule: see [the file's history](https://github.com/erratumxyz/laymark/commits/main/benchmark/registration-2k.md) or `git diff 6608c4a HEAD -- benchmark/registration-2k.md`.

The tables were measured on the 0.1.0 build; 0.1.1 and 0.1.2 have the same engine (their source differs from 0.1.0 only in comments), and 0.1.5 changes how the false-positive list is stored but not what laymark prints (see [About the false-positive list](#about-the-false-positive-list)). 0.1.6 changes only Vyper output (see [Vyper](#vyper)); on Solidity it prints the same as 0.1.5 at a fixed step budget. The other tools are Gigahorse `96a8bb7`, heimdall-rs 0.9.3 and evmole 0.10.1.

**Correction, 16 December 2026.** Gigahorse's maintainers found that our adapter read each static array in Gigahorse's output as one variable at the array's first slot, where the answer key has one variable per element ([nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231)). That understated Gigahorse's recall. The adapter now gives each element of a static array its own variable, packed the way the key packs them (arrays of structs or of arrays are not expanded; one contract has one), and Gigahorse's predictions were rebuilt from the saved output of the original runs, so Gigahorse itself was not run again. Of the 1,509 shipped contracts, 36 change (40 of the 1,788 in the full set). laymark's predictions are unchanged. On the shipped headline Gigahorse moves from 79.5 to 80.3 and laymark's lead over it from 13.8 (9.7, 18.3) to 13.0 (9.1, 17.5). Every lead that cleared zero before still does, and laymark still scores highest on every slice. The tables in this report and in the README are the corrected ones.

This benchmark replaces the first one (371 shipped contracts (262 in the headline), 318 in the full headline, 471 in all), whose design is still in [PREREGISTRATION.md](PREREGISTRATION.md) and [EXTENSION-PREREGISTRATION.md](EXTENSION-PREREGISTRATION.md) and whose shipped rows are in `data/first/`. The two are compared at the end. That benchmark's extension did not run its planned Gigahorse comparison; this one runs Gigahorse on every contract.

## Sets and denominators

Three counts appear in this repository, and each number says which it uses:

| Count | Contracts | Used for |
| --- | ---: | --- |
| Shipped headline | 1,490 | the README tables, and the "shipped" tables below. The rarity weights count the shipped rows (1,509) |
| Headline | 1,724 | the full-set tables below. The weights count all 1,788 labelled rows |
| All labelled | 1,788 | the Vyper and namespaced slices, which take rows from outside the headline |

The shipped rows are the ones whose sources are open-licensed; they are a subset, not a sample, and the licence is the only filter. This report also scores the full headline set (1,724) and all 1,788 labelled rows; those runs change the rarity weights and the scores, because the open-licence contracts are the easier ones: every tool scores higher on the shipped headline (laymark 93.3 against 91.3 on the full one), while laymark's lead over Gigahorse is about the same (13.0 points against 12.7). On each slice the order of the four tools is the same in the shipped and the full runs.

## Where it leads, and where it does not

- On the headline it leads every rival: 13.0 points over Gigahorse (interval 9.1 to 17.5), 23.4 over heimdall-rs and 24.8 over evmole.
- Against Gigahorse by slice (points, with whether the interval clears zero): legacy (solc's older pipeline) 11.5 (leads), via-IR (its newer one, through an intermediate representation) 16.1 (leads), ERC-7201 namespaced 30.7 (leads). On the legacy slice evmole scores 78.1, above heimdall-rs (74.3) and below Gigahorse (83.2).
- On the newest solc releases, 335 contracts built with solc 0.8.32 and 0.8.36 to 0.8.39 (releases absent from laymark's original development data), laymark leads Gigahorse: 10.9 points (interval 6.0 to 18.2); against evmole 25.0 points (interval 20.2 to 32.4).
- The selectors it lists are a secondary output, about level with evmole: 88.7 against 87.8 on reader and writer overlap, and 92.9 against 92.6 when each variable's readers and writers are pooled into one set (a variant we added after the design was fixed). On packed slots a write is sometimes credited to the neighbouring field.
- evmole is the one rival faster than laymark: 0.64x laymark's median time in the table, and 9.9 ms in process against laymark's 16.4 ms. laymark is about 12x faster than heimdall-rs and about 168x faster than Gigahorse, timed on its own over a sample of 300 shipped contracts (the first run's 230x was an upper bound from a run beside other work; see [Gigahorse timed again](#gigahorse-timed-again)).
- Vyper scores 73.7 on 41 contracts (the rivals score 2.4 or less) and 58.4 on a held-out set of 352 contracts across releases 0.2.16 to 0.4.3 (0.1.5 scored 33.0 there), both below the Solidity numbers; see [Vyper](#vyper). Those contracts' sources are not open-licensed, so none ship here and these figures cannot be reproduced from this repository.
- Not measured: solc below 0.8 (10 of the 1,788 labelled contracts, none older than 0.5.16), Huff and Yul code, EIP-2535 diamonds, obfuscated code, and contracts that were never verified on Sourcify, which the benchmark cannot label.
- Three counts are small: ERC-7201 namespaced has 119 shipped contracts (170 in the full set, against a planned minimum of 200) and laymark scores 73.5 there; Vyper has 41 contracts, none shipped (the design calls under 100 rough); and the shipped headline is 1,490 against a planned minimum of 1,500. Treat those figures as rough.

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


None of the 1,490 shipped headline contracts shares runtime code with the data laymark was built on. 278 of them do share at least 80% of their function selectors with a contract in that data, and the shipped table without those 278 reads laymark 92.5, Gigahorse 77.0, heimdall-rs 65.9 and evmole 65.5.

**How the build ended.** The walk of part 3 (the pre-3 December fillers and the ERC-7201 top-up) stopped after 180 of its 2,700 further candidates, because Sourcify was serving about two contracts a minute by then. The set therefore holds 1,788 labelled contracts, not 2,000: 214 fillers were available against the 426 a full 2,000 would have needed. Two slices are under their planned minimum and are rough: ERC-7201 namespaced (170 labelled, 119 shipped, against 200) and the shipped headline (1,490 against 1,500). Set before any scored run, in the amendments to registration-2k.md.

**Checks that the score cannot be gamed**, from the design, on the labels alone: an empty answer scores 0.00 points on the full set (0.00 shipped); giving every contract the 3, 8 or 20 most common tuples of the other contracts scores 0.21, 0.09 and 0.07 points (0.25, 0.10 and 0.09 shipped). The design asks for "close to zero"; every figure is below 0.3 points.

Each row of `data/holdout.jsonl` holds the chain, address, compiler, pipeline (`legacy` or `via_ir`), source licences, slice flags (`headline`, `random_sample`, `namespaced_sample`, `compiler_unseen`, `flagged`), the runtime code and the labelled variables.

## Score by slice, full set

Rarity-weighted score (%): each true variable weighs 1/df, df being the number of contracts of the set that hold the same (slot, offset, width, kind), and every wrong extra costs one variable. A contract's score is the weight found exactly, over the weight of all its true variables plus 1 for every wrong extra variable the tool reports; the table is the mean over contracts, so a tool that guesses too much loses points. "Via-IR" is solc's newer compilation pipeline, through an intermediate representation; "Newest compilers" are the headline contracts built with solc 0.8.32 and 0.8.36 to 0.8.39, releases absent from laymark's original development data.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole | storage-layout-extractor | sevm |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Headline | 1,724 | 91.3 | 78.6 | 68.1 | 66.7 | 51.6 | 11.1 |
| Legacy pipeline | 1,160 | 91.9 | 80.8 | 71.7 | 75.8 | 50.1 | 10.8 |
| Via-IR pipeline | 564 | 90.0 | 74.2 | 60.7 | 48.0 | 54.8 | 11.8 |
| Newest compilers | 369 | 90.0 | 78.6 | 70.5 | 64.6 | 62.3 | 9.7 |
| Namespaced (ERC-7201) | 170 | 60.5 | 37.1 | 35.5 | 34.4 | 24.2 | 1.9 |
| Vyper census | 41 | 73.7 | 0.0 | 0.1 | 2.4 | 0.0 | 0.0 |
| Headline without near-duplicates | 1,412 | 90.3 | 75.2 | 64.0 | 63.6 | 47.2 | 10.6 |


The regime-balanced headline of the design is the mean of the legacy and via-IR slice scores, so the larger regime does not decide it. Full set: laymark 91.0, Gigahorse 77.5, heimdall-rs 66.2, evmole 61.9, storage-layout-extractor 52.5, sevm 11.3. Shipped set: laymark 92.4, Gigahorse 78.6, heimdall-rs 67.2, evmole 62.8. Its order matches the headline's.

## laymark minus each rival, full set

Mean paired difference in points, with its 95% cluster-bootstrap interval (2,000 draws, seed 7).

| Slice | minus Gigahorse | minus heimdall-rs | minus evmole | minus storage-layout-extractor | minus sevm |
| --- | ---: | ---: | ---: | ---: | ---: |
| Headline | 12.7 (9.0, 16.9) | 23.2 (18.5, 28.3) | 24.6 (20.5, 29.1) | 39.6 (33.7, 45.5) | 80.2 (78.2, 82.2) |
| Legacy pipeline | 11.1 (7.1, 16.6) | 20.2 (15.3, 26.3) | 16.1 (11.1, 22.2) | 41.8 (34.1, 49.7) | 81.1 (79.0, 83.3) |
| Via-IR pipeline | 15.9 (11.9, 20.0) | 29.4 (25.1, 33.9) | 42.1 (36.8, 47.8) | 35.2 (31.0, 39.4) | 78.3 (73.8, 81.9) |
| Newest compilers | 11.4 (6.5, 18.4) | 19.5 (12.5, 28.5) | 25.4 (20.4, 32.3) | 27.7 (18.1, 39.6) | 80.3 (74.0, 84.4) |
| Namespaced (ERC-7201) | 23.4 (16.8, 29.8) | 25.0 (18.4, 31.2) | 26.1 (20.5, 31.7) | 36.3 (29.0, 43.1) | 58.7 (51.6, 65.2) |
| Vyper census | 73.7 (61.9, 84.9) | 73.5 (61.6, 84.8) | 71.2 (59.4, 82.4) | 73.7 (61.9, 84.9) | 73.7 (61.9, 84.9) |
| Headline without near-duplicates | 15.1 (12.2, 18.4) | 26.3 (23.5, 29.5) | 26.7 (24.0, 29.8) | 43.1 (40.3, 46.2) | 79.6 (77.6, 81.9) |


## The bar we set

We set this bar in the design, before the scored runs. Against the best rival, Gigahorse, it is a headline lower bound of at least 5 points and a lower bound above zero on the legacy, via-IR and newest-compiler slices. The lower bounds of the cluster interval of the lead are, on the full set, headline 9.0, legacy 7.1, via-IR 11.9, newest compilers 6.5; on the shipped set, headline 9.1, legacy 7.1, via-IR 12.3, newest compilers 6.0. The bar is met on both sets. The lead over each rival on each slice is in the tables above.

## Shipped subset

What `run.sh` scores: the 1,490 shipped headline contracts and their slices. The rarity weights count the 1,509 shipped rows.

| Slice | n | laymark | Gigahorse | heimdall-rs | evmole |
| --- | ---: | ---: | ---: | ---: | ---: |
| Headline | 1,490 | 93.3 | 80.3 | 69.9 | 68.5 |
| Legacy pipeline | 1,024 | 94.8 | 83.2 | 74.3 | 78.1 |
| Via-IR pipeline | 466 | 90.1 | 73.9 | 60.1 | 47.5 |
| Newest compilers | 335 | 91.8 | 81.0 | 73.3 | 66.8 |
| Namespaced (ERC-7201) | 119 | 73.5 | 42.8 | 40.5 | 40.3 |
| Headline without near-duplicates | 1,212 | 92.5 | 77.0 | 65.9 | 65.5 |


| Slice | minus Gigahorse | minus heimdall-rs | minus evmole |
| --- | ---: | ---: | ---: |
| Headline | 13.0 (9.1, 17.5) | 23.4 (18.0, 29.0) | 24.8 (20.1, 29.7) |
| Legacy pipeline | 11.5 (7.1, 17.4) | 20.5 (15.0, 27.4) | 16.7 (11.0, 23.3) |
| Via-IR pipeline | 16.1 (12.3, 20.2) | 29.9 (25.4, 34.9) | 42.5 (37.0, 48.6) |
| Newest compilers | 10.9 (6.0, 18.2) | 18.5 (11.2, 27.9) | 25.0 (20.2, 32.4) |
| Namespaced (ERC-7201) | 30.7 (23.5, 38.1) | 33.0 (25.3, 40.5) | 33.3 (26.8, 39.6) |
| Headline without near-duplicates | 15.5 (12.6, 18.9) | 26.6 (23.5, 30.1) | 27.1 (24.1, 30.4) |


## Plain precision, recall and F1

The score is not the percent of variables found, so the plain measure is reported beside it. A variable is right when slot, offset, width and kind all match. Precision is right over predicted variables and recall is right over true variables, both summed over the slice's contracts, so a contract with many variables weighs more; F1 is their harmonic mean. Shipped headline:

<!-- plain:start -->
| Tool | Precision | Recall | F1 | Right | Predicted | True |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| laymark | 94.8 | 96.5 | 95.6 | 17,857 | 18,839 | 18,514 |
| Gigahorse | 95.7 | 87.6 | 91.5 | 16,221 | 16,957 | 18,514 |
| heimdall-rs | 93.8 | 80.2 | 86.5 | 14,855 | 15,844 | 18,514 |
| evmole | 79.2 | 89.0 | 83.8 | 16,482 | 20,806 | 18,514 |

<!-- plain:end -->

On the headline the plain measure orders the tools the same way as the score (by F1: laymark 95.6, Gigahorse 91.5, heimdall-rs 86.5, evmole 83.8). laymark has the highest recall (96.5) and F1, but not the highest precision: Gigahorse has 95.7 against laymark's 94.8. Within one slice it does reorder the rivals: ERC-7201 namespaced (rivals by score: Gigahorse 42.8, heimdall-rs 40.5, evmole 40.3; by F1: Gigahorse 89.7, evmole 84.6, heimdall-rs 78.2). laymark is first by both measures there.

Full headline. One contract of the full set, `56:0x2121f767056ceb9aeffc6136e6b16b7e4f34d68e`, holds a static array of 10,000 elements that the compiler's layout expands into 10,018 labelled variables, 32% of the 31,274 true variables in the full-headline table below. No tool recovers them: each of the four in the README table finds between 18 and 22 of them (the first few slots) and scores under 0.1% on this contract. It is unlicensed, so it is not in the shipped tables; the sums below include it.

| Tool | Precision | Recall | F1 | Right | Predicted | True |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| laymark | 92.3 | 65.6 | 76.7 | 20,514 | 22,221 | 31,274 |
| Gigahorse | 91.5 | 59.9 | 72.4 | 18,724 | 20,466 | 31,274 |
| heimdall-rs | 91.7 | 54.5 | 68.3 | 17,033 | 18,575 | 31,274 |
| evmole | 77.3 | 60.7 | 68.0 | 18,980 | 24,538 | 31,274 |
| storage-layout-extractor | 90.7 | 51.1 | 65.4 | 15,984 | 17,615 | 31,274 |
| sevm | 46.7 | 28.6 | 35.4 | 8,929 | 19,107 | 31,274 |


The same measure taken per contract and then averaged over contracts, full headline:

| Tool | Precision | Recall | F1 | Selector overlap | Pooled overlap |
| --- | ---: | ---: | ---: | ---: | ---: |
| laymark | 96.7 | 98.2 | 96.8 | 88.2 | 92.7 |
| Gigahorse | 94.6 | 96.7 | 94.4 | n/a | n/a |
| heimdall-rs | 91.3 | 88.0 | 88.5 | 69.8 | 75.7 |
| evmole | 87.7 | 96.2 | 89.6 | 87.4 | 92.4 |
| storage-layout-extractor | 85.7 | 84.2 | 83.6 | n/a | n/a |
| sevm | 51.2 | 46.6 | 47.2 | n/a | n/a |


The plain measure changes the order of the tools on these slices, and on no other:

| Set | Slice | Order by score | Order by F1 |
| --- | --- | --- | --- |
| Full | Via-IR pipeline | laymark 90.0, Gigahorse 74.2, heimdall-rs 60.7, storage-layout-extractor 54.8, evmole 48.0, sevm 11.8 | laymark 93.0, Gigahorse 87.5, storage-layout-extractor 82.2, heimdall-rs 82.2, evmole 73.0, sevm 39.1 |
| Full | Newest compilers | laymark 90.0, Gigahorse 78.6, heimdall-rs 70.5, evmole 64.6, storage-layout-extractor 62.3, sevm 9.7 | laymark 46.3, Gigahorse 43.1, evmole 42.0, heimdall-rs 40.1, storage-layout-extractor 38.0, sevm 21.1 |
| Full | Namespaced (ERC-7201) | laymark 60.5, Gigahorse 37.1, heimdall-rs 35.5, evmole 34.4, storage-layout-extractor 24.2, sevm 1.9 | laymark 83.6, Gigahorse 77.7, evmole 76.2, heimdall-rs 71.2, storage-layout-extractor 66.7, sevm 32.2 |
| Full | Headline without near-duplicates | laymark 90.3, Gigahorse 75.2, heimdall-rs 64.0, evmole 63.6, storage-layout-extractor 47.2, sevm 10.6 | laymark 74.9, Gigahorse 70.0, evmole 66.9, heimdall-rs 65.9, storage-layout-extractor 62.9, sevm 34.4 |
| Shipped | Namespaced (ERC-7201) | laymark 73.5, Gigahorse 42.8, heimdall-rs 40.5, evmole 40.3 | laymark 94.8, Gigahorse 89.7, evmole 84.6, heimdall-rs 78.2 |


On the shipped headline the two orders agree. laymark is first on every slice by both measures.

## Selectors

Selector overlap is the reader and writer Jaccard of the design: for each matched variable whose label has a reader or a writer, the mean of the Jaccard index of the reader sets and that of the writer sets (two empty sets count as 1), averaged per contract and then over contracts. Pooled overlap merges a variable's readers and writers into one set first; it is a variant we added, not part of the design. Gigahorse, storage-layout-extractor and sevm report no selectors.

Full headline: laymark 88.2 against evmole 87.4 (92.7 against 92.4 pooled); heimdall-rs 69.8 (75.7 pooled). Shipped headline: laymark 88.7 against evmole 87.8 (92.9 against 92.6 pooled). Pooling roles does not separate laymark from evmole (the pooled variant is an extra we added after the design was fixed, which names only the reader and writer measure). laymark reports no selectors on Vyper, and on packed slots it sometimes credits a write to one field to its neighbour, so selectors are a secondary output. The reader and writer lists move a little between runs, because the wall-clock budget cuts some contracts short at different points: two runs of the same build on a quiet machine differ in the layout of 4 of 1,788 contracts and in the readers or writers of a further 179, and the shipped headline's selector overlap reads 88.7 and 88.7 (92.9 and 93.0 pooled). `--steps` makes a run repeatable.

## Intervals

The interval in the README is a cluster bootstrap. Contracts whose selector sets have a Jaccard index of at least 0.8 (at least 4 selectors each) are joined into clusters, transitively, and each of 2,000 draws samples as many clusters as there are, with replacement; differences between tools use the same draws. The plain bootstrap resamples contracts alone. The design forms clusters over the full labelled set; the shipped table here forms them among the shipped rows, and the full-set tables among all labelled rows. Shipped headline (1,116 clusters among 1,490 contracts):

|  | Score or difference | 95% interval, contracts resampled alone | 95% interval, clusters resampled |
| --- | ---: | ---: | ---: |
| laymark | 93.3 | 92.2, 94.3 | 91.7, 94.6 |
| Gigahorse | 80.3 | 78.5, 82.0 | 75.4, 85.0 |
| heimdall-rs | 69.9 | 67.8, 71.8 | 63.9, 76.1 |
| evmole | 68.5 | 66.6, 70.5 | 63.3, 73.9 |
| laymark minus Gigahorse | 13.0 | 11.1, 14.8 | 9.1, 17.5 |
| laymark minus heimdall-rs | 23.4 | 21.3, 25.5 | 18.0, 29.0 |
| laymark minus evmole | 24.8 | 22.8, 26.7 | 20.1, 29.7 |


Interval widths, clusters against contracts alone: laymark 2.9 against 2.2; Gigahorse 9.6 against 3.5; heimdall-rs 12.2 against 4.0; evmole 10.6 against 3.9. The clustering joins 374 contracts to others, and the resampled intervals are wider, as they should be, with every lead still clear of zero where it was. One cluster holds 208 of the 1,490 contracts (14%) and the next largest holds 18: a single family that large is resampled as one unit, which widens the intervals.

## The 40 ms budget

The README table runs `laymark --serve`, which gives each contract 40 ms (a lookup of one contract gets 2000 ms). On the 1,490 shipped headline contracts, 763 (51%) reported `truncated` in one run on the M4, and 822 (55%) in a second run beside other jobs, so the share moves with the machine's speed and load. Scored with `--steps 100000000`, which cuts none of them short, laymark reads 93.1 (91.5, 94.4) against 93.3, and leads Gigahorse by 12.8 (8.7, 17.3) against 13.0 (the unbounded figure is the earlier 13.6 (9.5, 18.1) moved by the change in Gigahorse's score, interval included, not resampled). The longer analysis finds two fewer right variables (17,855 against 17,857) and reports 181 more wrong ones, so precision is 93.9 against 94.8 and recall 96.4 against 96.5. The 40 ms table stays the headline because it is the measured run, and it is 0.2 points higher than the unbounded one. To reproduce the unbounded score, run `benchmark/run_lineserver.py` as `run.sh` does with `--steps 100000000` after `--serve` and score its output with `benchmark/score.py`; the `truncated` flag of every contract is in the output.

## Mapping evmole's kinds

evmole reports a type string for each storage record, and `rivals/evmole_storage.py` maps it to laymark's four kinds: `mapping(…)` is `map`, a trailing `[]` is `dyn_array`, `bytes` and `string` are `bytes`, `bool`, `address`, `intN`, `uintN` and `bytesN` are `scalar` of the width the name gives, and any other type is a 32-byte `scalar`. To see whether the mapping costs evmole points, the shipped headline was scored again on slot, offset and width only (`score.py --ignore-kind`), so a wrong kind costs nothing (the rarity weights are recomputed without the kind, so the score can still move either way): evmole reads 68.0 (62.6, 73.5) against 68.5 with kinds, and laymark's lead over it is 25.8 (20.9, 30.8) against 24.8. The mapping is not what gives laymark the lead. evmole's predictions are not shipped; these figures use the archived run behind the table, and `run.sh` reproduces its predictions exactly (all 1,509 shipped contracts match).

## Speed

Wall time per contract over the 1,724 headline contracts of the full benchmark (the evmole timeout below is outside them) on one Apple M4, one contract at a time. laymark, evmole, storage-layout-extractor and sevm are timed from request to answer over a pipe after a warm-up call; evmole runs in a Python process. heimdall-rs includes starting its process (it has no server mode) and laymark's times do not. Gigahorse is the sum of its logged stage times, inside Docker on the same machine. laymark and evmole were run by themselves for this report, with only other jobs on the machine (load average 2 to 4), and so was the pass described under the table (load average 2 to 3); heimdall-rs ran by itself the same way (load average 2). storage-layout-extractor and sevm ran earlier alongside other jobs (load average 7 to 25), and Gigahorse ran for several hours with two jobs of its own at a time and other work next to it, so those three times are upper bounds and their ratios to laymark are approximate. p99 is the nearest-rank value. Each rival runs at its latest release (for Gigahorse, which has no release, the latest commit when the benchmark ran, `96a8bb7`) through an adapter we wrote; [rivals/README.md](rivals/README.md) lists every option, and evmole has no storage options to set.

Full headline (1,724 contracts):

| Tool | Median | p99 | Max | No answer |
| --- | ---: | ---: | ---: | ---: |
| laymark | 19 ms | 44 ms | 46 ms | 0 |
| Gigahorse | 4.0 s | 41.9 s | 132.8 s | 1 |
| heimdall-rs | 221 ms | 764 ms | 14.0 s | 2 |
| evmole | 11 ms | 177 ms | 2.6 s | 0 |
| storage-layout-extractor | 47 ms | 9.3 s | 60.0 s | 6 |
| sevm | 5 ms | 26 ms | 60 ms | 0 |


heimdall-rs's 2 contracts stopped at its memory ceiling are timed to the stop (6.3 s and 14.0 s), so its Max is not a ceiling.

Over the 1,509 shipped contracts behind the README table (the 1,490 of its headline give the same figures at this precision), the medians are laymark 17 ms, Gigahorse 3.9 s, heimdall-rs 220 ms and evmole 10 ms. The README's "median of 17 ms" is that figure. The README's Gigahorse time ratio is not from this run: see [Gigahorse timed again](#gigahorse-timed-again).

Timing evmole's Python adapter against its own Rust crate, built with the release profile evmole ships. A back-to-back pass over the 1,509 shipped contracts (three rounds, one tool after another): laymark 16.4 ms, evmole through Python 10.1 ms, evmole's storage pass in process through its Rust crate 9.9 ms (per-round medians laymark 16.4, 16.3, 16.4 ms; evmole-py 10.1, 10.2, 10.0 ms; evmole-native 9.9, 9.9, 10.0 ms). In process, evmole takes about as long as through the Python pipe, so the pipe is not what makes it slow or fast; laymark's time is above the in-process figure. The README's time column is the run.sh measure, through Python, as laymark is measured through a pipe; both ratios are in this report.

The time ratios also move with the machine and its load: across our reruns on the M4 heimdall-rs read 11x to 14x and evmole 0.59x to 0.64x; on the CI runner they read 7.7x and 0.67x. CI does not gate the time column.

### Gigahorse timed again

The first run's Gigahorse time (3.9 s over the 1,509 shipped contracts, 230x in earlier versions of the table) was an upper bound: that run was built at `-O1`, ran two jobs at a time and shared the machine with other work. The README table now takes the Gigahorse time from a second run with its best build, one job at a time: the same revision (`96a8bb7`) and storage client built at `-O3` (the five logic files compiled one after another, about 12 minutes and 3.5 GB at the peak, which fits the 6 GB VM), run with `-T 60 -j 1` in the same Docker VM on the same M4. The sample is 300 of the 1,490 shipped headline contracts, drawn with `random.Random(20261213).sample` over the sorted ids. laymark 0.1.4 was timed on the same 300 right after, three runs (18.5, 18.7 and 18.7 ms; 0.1.5 reads 18.5 ms on the same contracts). Gigahorse's time is the sum of its logged stage times, as above.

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

With that contract left out for every tool, the full-set Vyper slice reads laymark 74.9, evmole 2.5 (with it: 73.7 and 2.4), and the other slices move by at most 0.01 points. Other tools reached their ceiling too: heimdall-rs on 2 contracts (both at its 2 GB memory ceiling rather than the time ceiling), storage-layout-extractor on 6 contracts and Gigahorse on 1 contract. With the contracts that reached any ceiling left out for every tool (10 contracts), the full headline reads laymark 91.3, Gigahorse 78.7, heimdall-rs 68.2, evmole 66.7, storage-layout-extractor 51.9, sevm 11.1.

## Old and new

|  | First benchmark | This benchmark |
| --- | ---: | ---: |
| Shipped headline contracts | 262 | 1,490 |
| laymark score | 93.6 (91.1, 95.8) | 93.3 (91.7, 94.6) |
| Gigahorse score | 81.1 (77.2, 84.8) | 80.3 (75.4, 85.0) |
| heimdall-rs score | 69.9 (65.2, 74.3) | 69.9 (63.9, 76.1) |
| evmole score | 68.1 (63.5, 72.8) | 68.5 (63.3, 73.9) |
| laymark minus Gigahorse | 12.5 (8.9, 16.2) | 13.0 (9.1, 17.5) |
| Legacy: laymark, Gigahorse | 94.0, 86.2 | 94.8, 83.2 |
| Via-IR: laymark, Gigahorse | 93.4, 78.5 | 90.1, 73.9 |
| Namespaced: contracts; laymark, Gigahorse | 35; 79.9, 50.6 | 119; 73.5, 42.8 |
| Newest compilers: contracts; laymark, Gigahorse | 136; 92.5, 89.2 | 335; 91.8, 81.0 |
| Newest compilers: laymark minus Gigahorse | 3.3 (-1.5, 7.9) | 10.9 (6.0, 18.2) |
| Full headline: contracts | 318 | 1,724 |
| Full headline: laymark minus Gigahorse | 13.1 (9.6, 16.6) | 12.7 (9.0, 16.9) |
| Vyper: contracts; laymark | 38; 58.6 | 41; 73.7 |
| Selector overlap: laymark, evmole | 87.2, 86.1 | 88.7, 87.8 |
| Time relative to laymark: Gigahorse, heimdall-rs, evmole | 376.91x, 81.85x, 0.57x | 168x, 13x, 0.59x |


The first benchmark's numbers are as published in its report, except those that depend on Gigahorse. Its predictions for laymark, evmole and heimdall-rs were not shipped, only Gigahorse's, which are in `data/first/`, so the other tools' numbers are quoted, not recomputed. Gigahorse's scores are recomputed with the corrected adapter (7 of its 371 shipped rows change), and each lead over it is the published one moved by the change in Gigahorse's score, with its interval moved by the same amount, not resampled. The full-headline lead covers 56 contracts that are not shipped, so it was not recomputed and reads as published. The first benchmark's scores are on a different, smaller set, with different rarity weights, and are not comparable to the new ones point for point. The first benchmark also timed heimdall-rs through a sandbox launcher that cut its network and added about 1.3 s to each contract, so its heimdall-rs time ratio is too high; the new one is measured with no launcher.

## About the false-positive list

laymark's analysis sometimes reads a large constant in the bytecode as a hashed storage slot and reports a variable the contract does not declare. `junk_slot` in `src/engine.rs` drops those, mostly by rule: values below 2^64, `2^96 | seed` words from Solady's libraries, negative constants (top four bytes all ones), a `0x20` flag word, the four EIP-1967 slots, array data areas, and constant-key mapping elements (`keccak256(abi.encode(key, slot))` for keys 0 to 3 and slots 0 to 255). The 13 hash-like constants that no rule describes are listed in [`src/false_positive_slots.txt`](../src/false_positive_slots.txt), one per line with a comment giving its preimage: OpenZeppelin 5 AccessControl role slots, an entry of a mapping keyed by a bytes32 name, two Solady seeds a few bits above the small-value rule, a reentrancy lock slot, a packed word, and namespace bases that `src/ns_table.rs` already holds. Releases up to 0.1.4 carried 40 values in a file called `large_blacklist.txt`, with no comments. 27 of them are covered by a rule, and 0.1.5 states the rule instead. Its output is byte-identical to 0.1.4's, in `--steps 100000000` mode, on all 1,788 benchmark contracts, the first benchmark's 371, the 334 pooled and 461 solc 0.9.0 contracts of the extension, and 1,497 contracts from laymark's development data. A test fails if a listed value is also covered by a rule.

When it was fixed: the 40 values were committed on 9 December 2026 at 20:15 UTC and pushed at 20:31 UTC. The first benchmark's design ([PREREGISTRATION.md](PREREGISTRATION.md)) is dated 03:06 UTC on 10 December, more than six and a half hours later, and the first scored run of the 1,788-contract set started at 04:08 UTC on 11 December, about 32 hours later. No value was added after a scored run. 39 of the 40 fire on at least one of the 1,226 contracts laymark was developed on, and the benchmarks exclude every development contract by runtime code and address. Near-duplicates of development contracts are kept and flagged, so a value that recurs in a development family can fire on a relative of it in the benchmark; on the shipped headline without near-duplicates (92.5 in the table above), the list changes the score by 0.1 points or less (92.63 against 92.57 at 40 ms in a re-run, 92.31 against 92.25 unbounded). This repository's history begins with 0.1.0 on 10 December, so those dates cannot be checked here: they come from the repository this one was developed in, and they are as self-reported as the timestamps in the design.

What it does to the numbers: removing all 40 values of the 0.1.4 list (the 13 above and the 27 the rules now cover), in a local build that is not shipped, changes the answer for 11 of the 1,788 contracts (7 of the 1,509 shipped) when the analysis runs unbounded. It adds 16 variables, none of them in the labels, and removes none. Scored the way each table was measured (the 40 ms `--serve` setting, same machine, same build):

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

The headlines move by at most 0.2 points; two runs of the same build differ by up to 0.1, and changing the time budget moves the first benchmark's headline by 0.3 (see the notes). Every interval that excluded zero still does. The leads over Gigahorse in the last column, and the first-benchmark lead in the middle one, are earlier values moved by the change in Gigahorse's score, with their intervals moved by the same amount; they are not fresh resamples. The largest change in any slice is 1.7 points, on the 35-contract namespaced slice of the first benchmark.

## Reproduce the table

```sh
git clone https://github.com/erratumxyz/laymark
cd laymark
bash benchmark/run.sh && python3 benchmark/check.py
```

You need `rustup` (the first build fetches the toolchain pinned in `rust-toolchain.toml`), Python 3.10 or newer with `venv` (`python3-venv` on Debian and Ubuntu), `curl`, `shasum`, and network access to fetch evmole and heimdall-rs once. `run.sh` runs laymark, evmole and heimdall-rs on every shipped contract and scores them with Gigahorse's shipped predictions. A run takes about 8 minutes on an Apple M4, the build and downloads of a first run included, peaks around 2.4 GB of memory (heimdall-rs, which is stopped at 2 GB on the 2 contracts it cannot finish), and leaves about 310 MB of build output. `check.py` passes when every score and interval end is within 1 point of the tables and every time ratio is at most twice the table's and on the same side of 1x; the benchmark runs `--serve`, whose wall-clock budget is 40 ms (a single CLI or MCP lookup defaults to 2000 ms), so a rerun can move the headline a little (two runs on a quiet machine read 93.3 and 93.3 on the headline here, and one on a loaded machine 93.4).

The Gigahorse row is scored from predictions shipped in `data/`, made with our adapter (`rivals/gigahorse/`) at `-O1`, which gives each element of a static array its own variable as the answer key does, and its time comes from `data/gigahorse-timing.jsonl`; rerunning them needs Docker and several hours. laymark, evmole and heimdall-rs run live.

## Vyper

Two measurements cover Vyper. The 41 contracts of the full set are scored against a rebuilt answer key, and a held-out set of 352 contracts spans Vyper 0.2.16 to 0.4.3.

On the 41 contracts, every one of the 281 labels now traces to the compiler's own storage layout. The earlier key had two faults: variables of imported modules were missing, and interface-typed addresses were labelled 32 bytes instead of 20. Against the key as first published, 0.1.5 read 60.0 and 0.1.6 reads 60.1. Against the first correction (imported modules added, interface labels only partly fixed) they read 63.8 and 64.0. Against the rebuilt key they read 73.5 and 73.7 (interval 61.9 to 84.9 for 0.1.6; paired difference 0.2, interval 0.0 to 0.5, three contracts better and none worse). The move from 63.8 to 73.5 comes from the key alone: four contracts each hold one interface-typed address labelled 32 bytes in the first correction, and each scores under 0.01 against that label and 1.0 against the right one, which is 9.7 points over 41 contracts. The engine moves little on these 41 because 36 of them are Vyper 0.4.3, and on the 0.4 line 0.1.5 and 0.1.6 score alike (78.2 and 79.1 on the held-out set).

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

- Gigahorse ran in Docker at commit `96a8bb7`, its latest when the benchmark ran, with a client over its storage modelling library, compiled at `-O1` to fit a 6 GB VM, `-T 60 -j 2`. A contract with no output counts as an empty answer; their number is in the speed table's last column. Its time ratio divides its summed stage times by laymark's time on the same contract, from a laymark run on the same machine; the first run's times are in `data/gigahorse.jsonl` and the second run's, which the table uses, in `data/gigahorse-timing.jsonl` (see [Gigahorse timed again](#gigahorse-timed-again)).
- Gigahorse was run again at `-O3` with `-T 600` on the 51 shipped headline contracts where it misses the most true variables, which include its one contract with no answer. On the 50 that answer it returned the same variables as at `-T 60` when both were read with the earlier adapter, so no score or interval here moves. Those 51 hold 1,915 of the 2,293 true variables it misses on the shipped headline (84%), which is why its pooled recall (87.6) is below its per-contract mean (96.7): without them the pooled recall is 97.5. The contract with no answer (18,533 bytes, via-IR, solc 0.8.30, 28 variables) runs out of memory: with the container capped at 5 GB and at 5.6 GB (of the VM's 6 GB) it stops without output at `-T 600` and at `-T 1800` alike, so time is not its limit.
- heimdall-rs ran with its own timeout at 55 s inside the 60 s ceiling and `--skip-resolving`, so it does not look up signatures online. It ran with no sandbox, like every other tool. It also has a memory ceiling of 2 GB of resident memory, checked every tenth of a second: on the 2 contracts it cannot finish it passes 7 GB when left alone, and the adapter stops it and counts an empty answer, as for a timeout.
- laymark's analysis stops at a wall-clock budget: 40 ms under `--serve`, which is the benchmark setting (a single CLI or MCP lookup defaults to 2000 ms), so a loaded machine can return slightly less. Two runs of the final build (`bb46644` of main) on a quiet machine read 93.3 and 93.3 on the shipped headline. The first run of the set used the build of main at `e28ec2b`, before two later changes to its source (`84a337c`, `bb46644`), on a machine with a load average of 7 to 11; it read 93.4 and differed from the final run in the layout of 15 of 1,788 contracts. The build and the load both differ between those two runs, and we did not separate them. The first benchmark measured pairs of runs on one machine differing on 26 and 44 of 371 contracts, with the same headline score to 0.1 points, and a headline that moved 0.3 points across budgets of 10 to 200 ms. `tolerance.json` allows 1 point.
- The Vyper slice rests on rows whose sources are not open-licensed; it is scored here from the unshipped rows and cannot be rebuilt from this repository.
- The first benchmark's extension ([EXTENSION-PREREGISTRATION.md](EXTENSION-PREREGISTRATION.md), `data/extension`) compared laymark with evmole only, because Gigahorse's benchmark build would not rebuild in time; its planned Gigahorse comparison went unrun. The larger set above runs Gigahorse on every contract. The extension's data stays for reference and is superseded.
- A cluster is a group of contracts whose selector sets overlap by 0.8 or more, so a family of forks is one draw in the bootstrap.
