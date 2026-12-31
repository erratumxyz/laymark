# Changelog

## 0.1.9

laymark reads more variables correctly from the same bytecode.

- A packed field read through a narrowing cast keeps its own width, and a struct field ends where the next one starts.
- A slot word loaded only to rewrite one field no longer adds a second variable.
- The word before an array's data area is no longer reported as a variable.
- Code built before Solidity 0.8: a number whose low bit is tested is no longer reported as a `string`.
- Diamonds: the two EIP-2535 reference layouts, which share one storage namespace, are told apart.

On the 1,490 published contracts the score goes from 93.5 to 93.8, precision from 94.8 to 95.5, recall from 96.4 to 96.6 and F1 from 95.6 to 96.0. Reader and writer overlap stays 93.1, and the median time at the 40 ms budget of `--serve` is 16 ms for both versions, run back to back. On 600 contracts outside the benchmark the score goes from 79.85 to 80.53, and reader and writer overlap slips from 89.25 to 89.24. The full figures are in [the report](benchmark/REPORT.md).

## 0.1.8

laymark lists the functions that read and write each variable. 0.1.8 corrects those lists on Solidity and reports them on Vyper.

- Solidity: a `string` or `bytes` variable keeps the functions that write its length.
- Solidity: members of a fixed array share their readers and writers, and a struct field written through a mapping or a dynamic array counts for the variable that holds it.
- Solidity: a packed write is listed for the fields it replaces.
- Solidity: a function that loads a value in order to store it elsewhere is listed as a reader.
- Vyper: readers and writers are reported, mappings included.
- Vyper: some 32-byte variables that 0.1.7 missed are found, those with a getter that are written straight from calldata.

On the 1,490 published contracts reader and writer overlap goes from 88.7 to 93.1. The score (93.5), precision (94.8), recall (96.4) and F1 (95.6) are those of 0.1.7 to one decimal.

The Vyper lists cost time. At the 40 ms budget of `--serve` the median on the published contracts, none of them Vyper, is 17 ms (evmole library 0.10.2: 9 ms). With no budget, on 600 contracts outside the benchmark (200 Vyper, 400 Solidity), the Vyper changes raise the median from 15.56 to 44.44 ms, and on the Vyper ones from 0.24 to 9.07 ms. The evmole library 0.10.2 takes 21.11 ms there: it is faster overall and on Solidity (19.17 against 92.94 ms), and laymark is faster on Vyper (9.07 against 39.64 ms).

Two limits on Vyper: a loop over a string or fixed array can also list its function against the variables stored after it, and a function that sets an element of a dynamic array without changing its length is not listed as a writer. The other limits and the full figures are in [the report](benchmark/REPORT.md).

## 0.1.7

The benchmark leaves five fixed storage slots out of every score, for every tool, from both the answer key and the predictions: the OpenZeppelin `ReentrancyGuard` slot and the four EIP-1967 slots (implementation, admin, beacon, rollback). The list is [`benchmark/excluded_slots.txt`](benchmark/excluded_slots.txt), with the derivation of each slot, and `score.py --exclude-slots` applies it. `run.sh`, `metrics.py` and the rivals' instructions pass the flag. The change was proposed by iliastsa in [nevillegrech/gigahorse-toolchain#231](https://github.com/nevillegrech/gigahorse-toolchain/issues/231).

- laymark's analysis is unchanged: 0.1.7 prints what 0.1.6 prints.
- Gigahorse is rerun at its latest commit, `e5a3a26`, on the 1,509 shipped contracts. The 279 contracts of the full set that are not shipped keep the earlier run's predictions.
- The README and [`benchmark/REPORT.md`](benchmark/REPORT.md) tables are rerun with the exclusion. On the shipped headline laymark scores 93.5 (was 93.3) and Gigahorse 89.5 (was 80.3), so laymark's lead over Gigahorse narrows from 13.0 (95% CI 9.1, 17.5) to 3.9 (2.1, 6.0). By the plain F1 Gigahorse is ahead on the via-IR and newest-compiler slices.
- The README no longer shows the bar chart, and its two SVG files are removed: they showed the earlier scores. The tables carry the numbers.

Earlier changes are in the git history and in the version notes at the top of [`benchmark/REPORT.md`](benchmark/REPORT.md).
