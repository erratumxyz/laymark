# Changelog

## 0.1.7

The benchmark leaves five fixed storage slots out of every score, for every tool, from both the answer key and the predictions: the OpenZeppelin `ReentrancyGuard` slot and the four EIP-1967 slots (implementation, admin, beacon, rollback). The list is [`benchmark/excluded_slots.txt`](benchmark/excluded_slots.txt), with the derivation of each slot, and `score.py --exclude-slots` applies it. `run.sh`, `metrics.py` and the rivals' instructions pass the flag. The change was proposed by iliastsa in [nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231).

- laymark's analysis is unchanged: 0.1.7 prints what 0.1.6 prints.
- Gigahorse is rerun at its latest commit, `e5a3a26`, on the 1,509 shipped contracts. The 279 contracts of the full set that are not shipped keep the earlier run's predictions.
- The README and [`benchmark/REPORT.md`](benchmark/REPORT.md) tables are rerun with the exclusion. On the shipped headline laymark scores 93.5 (was 93.3) and Gigahorse 89.5 (was 80.3), so laymark's lead over Gigahorse narrows from 13.0 (95% CI 9.1, 17.5) to 3.9 (2.1, 6.0). By the plain F1 Gigahorse is ahead on the via-IR and newest-compiler slices.
- The README no longer shows the bar chart, and its two SVG files are removed: they showed the earlier scores. The tables carry the numbers.

Earlier changes are in the git history and in the version notes at the top of [`benchmark/REPORT.md`](benchmark/REPORT.md).
