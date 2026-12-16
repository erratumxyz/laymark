# laymark benchmark: newer-compiler extension, pre-registration

Written 2026-12-10, before laymark, Gigahorse or evmole was run on a single row of this extension. The engine's layout is frozen at the laymark 0.1.0 binary in this repository; the one change made after registration is selector-only and leaves every layout tuple unchanged (see the execution note). Nothing below changes after the first scored run; anything decided later is reported as such.

## Why

On the pre-registered benchmark the newer-compiler slice (solc 0.8.32, 0.8.36 to 0.8.39, releases absent from laymark's development data) is a 146-row census, +5.4 (+0.3, +10.4) over Gigahorse on the full 471-row set, which is not rerunnable from this repository. On the 371 publishable rows, the slice that external users can rerun, it is 136 rows at +3.8 with a 95% interval of (-1.0, 8.4): the lower bound is below zero, so the two are level there. The difference between the two is the ten rows excluded from the publishable set for lacking an open-source licence identifier (the same filter that defines the 371 publishable rows), which happen to carry high margins, plus the width that 136 rows give. This extension adds publishable newer-compiler rows from a source disjoint from the benchmark frame, to measure laymark's lead on the newest solc releases on rows anyone can reproduce, with a lower bound that the row count can support. The original 136-row and 146-row slices are reported unchanged beside it, always.

## Source

Contracts verified on Sourcify in the same export laymark's development data was drawn from (compilation `created_at` on or before 2026-12-08T02:10:33Z, the benchmark cutoff), deployed on a mainnet, Solidity, one per distinct runtime code, that were built with a solc release in {0.8.32, 0.8.36, 0.8.37, 0.8.38, 0.8.39}. These are genuine deployments carrying those compilers; their runtime bytecode is the onchain code and their labels come from recompiling the verified sources with the deployed compiler, exactly the benchmark's native oracle. This window is disjoint from the benchmark frame, which is contracts verified strictly after the cutoff.

## Filter

A candidate is excluded when, with the CBOR metadata stripped, its runtime code equals that of:

- any of the 471 laymark benchmark rows,
- any storage-layout dataset row used while developing laymark, or
- any of the 404 builds used while developing laymark before release.

It is also excluded when its address appears in that 404-build development set, when recompilation fails, or when the source AST shows no externally reachable storage variable (the benchmark's own labelling drop).

## Count

A census: every candidate that passes the filter and labels is scored. No sampling, no cap, no ordering choice. The candidate set is the 327 native newer-compiler rows of that export that are disjoint from the 404 development addresses; the scored count is however many of them label, reported as the extension's n.

## Scoring

Per contract, the rarity-weighted structural score (true variables weighted 1/df, an extra prediction costs 1), identical to the benchmark's `score.py`. Rarity df is counted three ways, each stated where used: over the extension rows alone (extension standalone), and over the pooled publishable newer-compiler set (the 136 shipped benchmark rows plus the extension) for the combined number. Paired bootstrap over contracts, 2,000 draws, seed 7, 95% percentile intervals of the mean difference. Rivals: Gigahorse (`nevillegrech/gigahorse-toolchain` at commit 96a8bb7, the benchmark's build, storage client from `storage_layout.dl`, 60 s ceiling, `-j 2`) and evmole 0.10.1. The lead is reported against Gigahorse, the benchmark's best rival on this slice; evmole is reported beside it. The pass condition this extension is written to answer: the lower bound of laymark minus Gigahorse on the pooled publishable newer-compiler set is above zero.

## Reported alongside, never replaced

The original newer-compiler slice: the 146-row full-benchmark census (+5.4 (+0.3, +10.4)) and the 136-row publishable subset (+3.8 (-1.0, 8.4)). The extension never redefines or drops them.

## Execution note (2026-12-10, after registration)

The Gigahorse pass condition above could not be executed as written. Gigahorse's benchmark
build (commit 96a8bb7) does not rebuild under the Souffle available here, so no Gigahorse
column exists for the 198 extension rows; the 136-row benchmark figure (+3.8, -1.0 to 8.4)
is the Gigahorse comparison and is unchanged. No other Gigahorse build available here is a
sound stand-in for it. The extension is therefore reported against evmole: +20.9 (17.1,
24.9) on the pooled 334 rows, lower bound above zero, ahead on every slice. The
pre-registered Gigahorse pass condition remains unanswered on the extension rows, and is
not claimed as met.

The engine scored here carries one change after registration: a selector-only fix in
`fill_selectors` that gives packed fields the readers and writers of their slot's word
read. It leaves every layout tuple (slot, offset, width, kind) unchanged, so the layout
scores above are those of the registered binary.

## Correction note (2026-12-16)

The text above is kept as written. A fix to how our adapter reads Gigahorse's static arrays moves
the 136-row lead from +3.8 (-1.0, 8.4) to +3.3 (-1.5, 7.9). The 146-row figure, +5.4 (+0.3, +10.4),
was not recomputed. See the top of [REPORT.md](REPORT.md).
