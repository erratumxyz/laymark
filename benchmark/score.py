#!/usr/bin/env python3
"""Score storage-layout predictions against compiler-output labels.

usage: score.py data.jsonl name=preds.jsonl ... [--ref laymark] [--json out.json] [--table out.md]
       [--versions name=version ...]

Per contract, every true variable (slot, offset, width, kind) weighs 1/df, df being the number of
benchmark contracts whose layout holds that same tuple, and every predicted tuple that is not
true costs 1. The contract's score is matched weight / (true weight + extra predictions); the
tool's score is the mean over contracts. Intervals are 95% percentile bootstrap intervals over
contracts (2,000 draws, seed 7), paired for differences.

Slices: headline (the random sample plus the namespaced sample), legacy and via_ir (the random
sample split by pipeline), namespaced, and compiler_unseen (solc releases absent from laymark's
development data).

Time is the median wall time per contract relative to the reference tool. A prediction file run
elsewhere (Gigahorse needs Docker) carries ref_wall_ms, the reference tool's time on the same
machine, and its ratio is taken against that.
"""
import json
import random
import statistics
import sys
from collections import defaultdict

KINDS = {"scalar", "map", "dyn_array", "bytes"}


def norm(v):
    try:
        slot = "0x" + v["slot"].lower().removeprefix("0x").rjust(64, "0")
        kind, off, w = v["kind"], int(v["offset"]), int(v["width"])
    except (KeyError, TypeError, ValueError, AttributeError):
        return None
    if kind not in KINDS:
        return None
    if kind != "scalar":
        off, w = 0, 32
    if not (0 <= off <= 31 and 1 <= w <= 32 and off + w <= 32):
        return None
    return (slot, off, w, kind)


def score(truth, pred, df):
    t = {k for k in map(norm, truth) if k}
    p = {k for k in map(norm, pred or []) if k}
    if not t:
        return 1.0 if not p else 0.0
    hit = sum(1.0 / df[k] for k in t & p)
    return hit / (sum(1.0 / df[k] for k in t) + len(p - t))


def boot(xs, n=2000, seed=7):
    rng = random.Random(seed)
    m = len(xs)
    means = sorted(sum(xs[rng.randrange(m)] for _ in range(m)) / m for _ in range(n))
    return means[int(0.025 * n)], means[int(0.975 * n) - 1]


SLICES = {
    "headline": lambda r: r["headline"],
    "legacy": lambda r: r["random_sample"] and r["pipeline"] == "legacy",
    "via_ir": lambda r: r["random_sample"] and r["pipeline"] == "via_ir",
    "namespaced": lambda r: r["namespaced_sample"],
    "compiler_unseen": lambda r: r["compiler_unseen"],
}


def median(xs):
    return statistics.median(xs) if xs else None


def main():
    args = sys.argv[1:]
    opts = {"--ref": None, "--json": None, "--table": None}
    versions, tools, rest = {}, {}, []
    i = 0
    while i < len(args):
        a = args[i]
        if a in opts:
            opts[a] = args[i + 1]
            i += 2
        elif a == "--versions":
            i += 1
            while i < len(args) and not args[i].startswith("--"):
                k, v = args[i].split("=", 1)
                versions[k] = v
                i += 1
        else:
            rest.append(a)
            i += 1
    data = rest[0]
    for a in rest[1:]:
        k, v = a.split("=", 1)
        tools[k] = v
    rows = [json.loads(line) for line in open(data)]
    df = defaultdict(int)
    for r in rows:
        for k in {norm(v) for v in r["vars"]} - {None}:
            df[k] += 1
    per, times, ref_times = {}, {}, {}
    for name, path in tools.items():
        by = {p["id"]: p for p in map(json.loads, open(path))}
        preds = [by.get(r["id"]) for r in rows]
        if any(p is None for p in preds):
            sys.exit(f"score.py: {name} has no prediction for {sum(p is None for p in preds)} contracts")
        per[name] = [score(r["vars"], p.get("vars"), df) for r, p in zip(rows, preds)]
        times[name] = median([p["wall_ms"] for p in preds if p.get("wall_ms") is not None])
        refs = [p["ref_wall_ms"] for p in preds if p.get("ref_wall_ms") is not None]
        if refs:
            ref_times[name] = median(refs)
    ref = opts["--ref"] or next(iter(tools))
    ratio = {n: (t / ref_times.get(n, times[ref]) if t is not None else None) for n, t in times.items()}
    report = {"n": len(rows), "slices": {}, "median_ms": times, "time_relative": ratio}
    for s, f in SLICES.items():
        idx = [j for j, r in enumerate(rows) if f(r)]
        if not idx:
            continue
        out = {"n": len(idx), "tools": {}, "minus": {}}
        for name in tools:
            xs = [per[name][j] for j in idx]
            out["tools"][name] = {"score": statistics.mean(xs), "ci95": boot(xs)}
            if name != ref:
                d = [per[ref][j] - per[name][j] for j in idx]
                out["minus"][name] = {"diff": statistics.mean(d), "ci95": boot(d),
                                      "better": sum(x > 1e-12 for x in d), "worse": sum(x < -1e-12 for x in d)}
        report["slices"][s] = out
    if opts["--json"]:
        json.dump(report, open(opts["--json"], "w"), indent=1)
    h = report["slices"]["headline"]
    rivals = [n for n in tools if n != ref]
    best = max(rivals, key=lambda n: h["tools"][n]["score"])
    pct = lambda x: f"{100 * x:.1f}"  # noqa: E731

    def rel(name):
        return "n/a" if ratio[name] is None else f"{ratio[name]:.2f}x"

    lines = ["| Tool | Version | Score (%) | 95% CI | Time (relative) |", "| --- | --- | ---: | ---: | ---: |"]
    for name in [ref] + sorted(rivals, key=lambda n: -h["tools"][n]["score"]):
        sc = h["tools"][name]
        lines.append(f"| {name} | {versions.get(name, '')} | {pct(sc['score'])} | "
                     f"{pct(sc['ci95'][0])}, {pct(sc['ci95'][1])} | {rel(name)} |")
    m = h["minus"][best]
    lines.append(f"| {ref} minus {best} | | {pct(m['diff'])} | {pct(m['ci95'][0])}, {pct(m['ci95'][1])} | |")
    table = "\n".join(lines) + "\n"
    if opts["--table"]:
        open(opts["--table"], "w").write(table)
    print(table)
    for s, out in report["slices"].items():
        cells = "  ".join(f"{n} {out['tools'][n]['score']:.3f}" for n in tools)
        print(f"{s:16} n={out['n']:3}  {cells}")


if __name__ == "__main__":
    main()
