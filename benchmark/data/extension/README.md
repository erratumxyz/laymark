# Newer-compiler extension and the post-cutoff solc 0.9.0 slice

Two supplementary sets, both scored with the benchmark's `score.py` (rarity-weighted
structural score, paired bootstrap, 2,000 draws, seed 7). They sit beside the benchmark,
never inside it: the headline table and every gated slice stay exactly as in the
[README](../../../README.md) table and [../../REPORT.md](../../REPORT.md).

**Correction, 16 December 2026.** The Gigahorse figures below were taken before a fix to how our
adapter reads static arrays. With the fix, the 136-row lead of 3.8 points (-1.0 to 8.4) is 3.3
(-1.5 to 7.9): still level. The note at the top of [../../REPORT.md](../../REPORT.md) has the
details. The evmole comparisons are not affected.

## Why

On the benchmark, the newer-compiler slice (solc 0.8.32, 0.8.36 to 0.8.39) is 136
publishable rows, and laymark's lead over Gigahorse there is 3.8 points with an interval
of -1.0 to 8.4: level, not established. The extension adds more newer-compiler rows, from a
source disjoint from the benchmark, so an interval has the width a larger count gives. It is
pre-registered in [../../EXTENSION-PREREGISTRATION.md](../../EXTENSION-PREREGISTRATION.md) to
test the lead over Gigahorse; that build would not rebuild here, so the extension is reported
against evmole instead and the registered Gigahorse comparison is not claimed.

## Extension: 198 additional newer-compiler rows, 334 pooled

`extension-manifest.jsonl` lists 198 contracts verified on Sourcify before the benchmark
cutoff, native builds under solc 0.8.32 and 0.8.36 to 0.8.39, each fetchable from its
chain and address, none sharing runtime code with any benchmark or development-data row.
`pooled-334.jsonl` holds those 198 plus the benchmark's 136 newer-compiler rows, as
runtime bytecode and compiler labels only (no source, so no source licence is implicated),
carrying the benchmark's slice flags.

Scored against evmole 0.10.1 (`pooled-334-results.json`):

| Slice | n | laymark | evmole | laymark − evmole (95% CI) |
| --- | ---: | ---: | ---: | ---: |
| pooled newer-compiler | 334 | 92.2 | 71.4 | +20.9 (17.1, 24.9) |
| legacy | 148 | 94.5 | 83.9 | +10.6 (6.4, 15.2) |
| via-IR | 77 | 89.6 | 51.0 | +38.5 (29.8, 47.5) |
| namespaced | 35 | 77.8 | 49.6 | +28.2 (19.4, 37.4) |

Every lower bound is above zero. Gigahorse's benchmark build (commit 96a8bb7) does not
rebuild under the Souffle available here, so the extension carries no Gigahorse column and
its pre-registered Gigahorse comparison could not be run; the benchmark's 136-row Gigahorse
figure is the one cited.

## Post-cutoff: solc 0.9.0

solc 0.9.0 shipped on 8 December 2026, after the benchmark cutoff, so it is reported on its
own, outside the frame above, and it is exploratory rather than held out. `solc-0.9.0.jsonl`
holds 461 builds (433 distinct contracts, 28 built through two pipelines) recompiled under
0.9.0 at their own settings: 164 legacy, 249 via-IR and 48 through the experimental viaSSACFG
pipeline. The sources are those of benchmark and extension contracts, with some of the
contracts used while developing laymark, recompiled under the new release. Because some were
seen during development, this slice is not a held-out measurement; it is reported only to
show that 0.9.0 output brings no new failure mode.

Scored against evmole 0.10.1 (`solc-0.9.0-results.json`):

| Slice | n | laymark | evmole | laymark − evmole (95% CI) |
| --- | ---: | ---: | ---: | ---: |
| all 0.9.0 | 461 | 91.4 | 62.9 | +28.5 (24.8, 32.3) |
| legacy | 164 | 89.8 | 76.6 | +13.1 (8.8, 17.7) |
| via-IR | 249 | 92.0 | 55.5 | +36.6 (31.4, 41.6) |
| viaSSACFG (experimental) | 48 | 94.2 | 54.8 | +39.4 (27.2, 52.8) |

0.9.0 adds no failure mode of its own: the experimental viaSSACFG pipeline is laymark's
strongest slice (F1 99.4, zero contracts below F1 80), and the few weaker rows are the
same loss classes the benchmark already shows (a few packed-field disagreements, one
10k-element label artefact), spread across legacy and via-IR, none viaSSACFG.

## Reproduce

Run `bash ../../run.sh` once first so `benchmark/.venv` and `benchmark/out/` exist, then:

```
python3 ../../run_lineserver.py pooled-334.jsonl ../../out/ext-laymark.jsonl --timeout 60 -- ../../../target/release/laymark --serve
../../.venv/bin/python ../../rivals/evmole_storage.py pooled-334.jsonl ../../out/ext-evmole.jsonl --timeout 60
python3 ../../score.py pooled-334.jsonl laymark=../../out/ext-laymark.jsonl evmole=../../out/ext-evmole.jsonl --ref laymark --json ../../out/pooled-334-results.json
```

Outputs land in `benchmark/out/` (gitignored, outside `data/`), so they do not touch the
checksummed files here; compare `../../out/pooled-334-results.json` to the committed
`pooled-334-results.json`. Same three steps with `solc-0.9.0.jsonl` for the post-cutoff
slice. The `compiler_unseen`
slice of each file is its whole set. In the 0.9.0 file the `legacy` and `via_ir` slices are
the 164 and 249 rows of those pipelines; the 48 viaSSACFG rows are not a `score.py` slice,
so the viaSSACFG figure above comes from scoring the subset with `mode == "via_ssa"`.
