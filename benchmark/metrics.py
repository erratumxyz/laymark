#!/usr/bin/env python3
"""Secondary metrics on the shipped rows: precision, recall, F1, selector overlap and speed.

usage: metrics.py data.jsonl name=preds.jsonl ... [--slice headline] [--exclude-slots slots.txt]

Run after run.sh, for example:

    python3 benchmark/metrics.py benchmark/data/holdout.jsonl laymark=benchmark/out/laymark.jsonl \
        Gigahorse=benchmark/data/gigahorse.jsonl heimdall-rs=benchmark/out/heimdall.jsonl \
        evmole=benchmark/out/evmole.jsonl

Precision, recall and F1 here are per contract over exact (slot, offset, width, kind) tuples, then
averaged over contracts (score.py reports the same measure summed over a slice's variables).
Selector overlap is the registered reader and writer Jaccard: for each matched variable whose label
has a reader or a writer, the mean of the Jaccard index of the reader sets and that of the writer
sets (two empty sets count as 1), averaged per contract, then over contracts. The pooled overlap
merges a variable's readers and writers into one set before the Jaccard index; it is an extra, not
part of the registration. A tool that reports no selectors shows n/a. Speed is the median, p99
(nearest rank) and max of wall_ms over the rows of the chosen slice, and "no answer" counts the rows
of that slice with an error.

--exclude-slots slots.txt reads the same list as score.py: the listed slots are left out of the labels
and of every tool's predictions.
"""

import math
import json
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import score  # noqa: E402
from score import SLICES, norm  # noqa: E402


def sels(v, key):
    return frozenset(s.lower() for s in (v.get(key) or []))


def jaccard(a, b):
    return 1.0 if not a and not b else len(a & b) / len(a | b)


def contract(truth, pred):
    t, p = {}, {}
    for v in truth:
        k = norm(v)
        if k:
            t[k] = (sels(v, "readers"), sels(v, "writers"))
    for v in pred or []:
        k = norm(v)
        if k:
            r, w = p.get(k, (frozenset(), frozenset()))
            p[k] = (r | sels(v, "readers"), w | sels(v, "writers"))
    hit = set(t) & set(p)
    prec = len(hit) / len(p) if p else (1.0 if not t else 0.0)
    rec = len(hit) / len(t) if t else 1.0
    f1 = 2 * prec * rec / (prec + rec) if prec + rec else 0.0
    rw = [
        0.5 * (jaccard(t[k][0], p[k][0]) + jaccard(t[k][1], p[k][1]))
        for k in hit
        if t[k][0] or t[k][1]
    ]
    pooled = [
        jaccard(t[k][0] | t[k][1], p[k][0] | p[k][1])
        for k in hit
        if t[k][0] or t[k][1]
    ]
    return prec, rec, f1, (statistics.mean(rw) if rw else None), (statistics.mean(pooled) if pooled else None)


def nearest_rank(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, math.ceil(q * len(xs)) - 1)] if xs else None


def ms(x):
    return "n/a" if x is None else (f"{x:.0f} ms" if x < 1000 else f"{x / 1000:.1f} s")


def main():
    args = sys.argv[1:]
    name = "headline"
    if "--slice" in args:
        k = args.index("--slice")
        name = args[k + 1]
        args = args[:k] + args[k + 2 :]
    if "--exclude-slots" in args:
        k = args.index("--exclude-slots")
        for line in open(args[k + 1]):
            h = line.split("#", 1)[0].strip().lower().removeprefix("0x")
            if h:
                score.EXCLUDED_SLOTS.add("0x" + h.rjust(64, "0"))
        args = args[:k] + args[k + 2 :]
    rows = [json.loads(line) for line in open(args[0])]
    keep = SLICES[name]
    print(
        "| Tool | Precision | Recall | F1 | Selector overlap | Pooled overlap | Median | p99 | Max | No answer |"
    )
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for spec in args[1:]:
        tool, path = spec.split("=", 1)
        by = {p["id"]: p for p in map(json.loads, open(path))}
        reports_selectors = any(
            v.get("readers") or v.get("writers")
            for p in by.values()
            for v in p.get("vars") or []
        )
        per = [
            contract(r["vars"], (by.get(r["id"]) or {}).get("vars"))
            for r in rows
            if keep(r)
        ]
        rw = [x[3] for x in per if x[3] is not None]
        chosen = [by[r["id"]] for r in rows if keep(r) and r["id"] in by]
        walls = [p["wall_ms"] for p in chosen if p.get("wall_ms") is not None]
        cells = [f"{100 * statistics.mean(x[i] for x in per):.1f}" for i in range(3)]
        cells.append(
            f"{100 * statistics.mean(rw):.1f}" if reports_selectors and rw else "n/a"
        )
        pooled = [x[4] for x in per if x[4] is not None]
        cells.append(
            f"{100 * statistics.mean(pooled):.1f}" if reports_selectors and pooled else "n/a"
        )
        cells += [
            ms(statistics.median(walls) if walls else None),
            ms(nearest_rank(walls, 0.99)),
            ms(max(walls) if walls else None),
            str(sum(1 for p in chosen if p.get("error"))),
        ]
        print(f"| {tool} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
