#!/usr/bin/env python3
"""Score storage-layout predictions against compiler-output labels.

usage: score.py data.jsonl name=preds.jsonl ... [--ref laymark] [--json out.json] [--table out.md]
       [--versions name=version ...] [--timing name=timing.jsonl ...] [--plain-table out.md]
       [--drop id,id,...] [--ignore-kind] [--exclude-slots slots.txt]

Per contract, every true variable (slot, offset, width, kind) weighs 1/df, df being the number of
benchmark contracts whose layout holds that same tuple, and every predicted tuple that is not
true costs 1. The contract's score is matched weight / (true weight + extra predictions); the
tool's score is the mean over contracts. Intervals are 95% percentile bootstrap intervals over
contracts (2,000 draws, seed 7), paired for differences. The interval in the table is a cluster
bootstrap: contracts whose dispatch selectors have a Jaccard index of at least 0.8 (at least 4
selectors each) form one cluster and are resampled together; the plain contract-level interval is
kept in the JSON as ci95. Beside the score, plain unweighted precision, recall and F1 over variables
(exact slot, offset, width and kind) are summed over a slice's contracts.

Slices: headline, legacy and via_ir (the headline split by pipeline), namespaced (every contract
whose layout holds an ERC-7201 namespace), compiler_unseen (headline contracts built with the newest
solc releases), vyper and headline_unflagged (the headline without contracts whose selectors are close to a
development contract's). --drop removes contracts from the set before scoring, for every tool.
--ignore-kind matches on slot, offset and width only, so a wrong kind no longer costs a variable.
--exclude-slots slots.txt leaves the listed slots out of the labels and of every tool's predictions
(one slot per line, hex, "#" starts a comment), so a variable there neither counts nor costs.

Time is the median wall time per contract relative to the reference tool. A prediction file run
elsewhere (Gigahorse needs Docker) carries ref_wall_ms, the reference tool's time on the same
machine, and its ratio is taken against that and printed as an upper bound (with a leading "≤"),
because that run shared the machine with other work.
--timing name=timing.jsonl replaces a tool's time with the wall_ms and ref_wall_ms of the contracts in
that file (a sample of the set, timed on its own with the reference tool run right after on the same
machine), and its ratio is printed without the "≤".
"""
import json
import math
import random
import statistics
import sys
from collections import Counter, defaultdict
from operator import itemgetter

KINDS = {"scalar", "map", "dyn_array", "bytes"}
IGNORE_KIND = False
EXCLUDED_SLOTS = set()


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
    if slot in EXCLUDED_SLOTS:
        return None
    return (slot, off, w, "" if IGNORE_KIND else kind)


def score(truth, pred, df):
    t = {k for k in map(norm, truth) if k}
    p = {k for k in map(norm, pred or []) if k}
    if not t:
        return 1.0 if not p else 0.0
    hit = sum(1.0 / df[k] for k in t & p)
    return hit / (sum(1.0 / df[k] for k in t) + len(p - t))


def counts(truth, pred):
    """(right, predicted, true) variable counts of one contract, exact tuple matches."""
    t = {k for k in map(norm, truth) if k}
    p = {k for k in map(norm, pred or []) if k}
    return len(t & p), len(p), len(t)


def boot(xs, n=2000, seed=7):
    rng = random.Random(seed)
    m = len(xs)
    means = sorted(sum(xs[rng.randrange(m)] for _ in range(m)) / m for _ in range(n))
    return means[int(0.025 * n)], means[int(0.975 * n) - 1]


def selectors(code_hex):
    """Dispatch selectors: PUSH4 values compared by EQ, directly or after one DUP or SWAP."""
    b = bytes.fromhex(code_hex.removeprefix("0x"))
    out, i, n = set(), 0, len(b)
    while i < n:
        op = b[i]
        if op == 0x63 and i + 5 < n:
            nxt = b[i + 5 : i + 7]
            if nxt[:1] == b"\x14" or (len(nxt) > 1 and 0x80 <= nxt[0] <= 0x9F and nxt[1] == 0x14):
                out.add(b[i + 1 : i + 5].hex())
            i += 5
        elif 0x60 <= op <= 0x7F:
            i += op - 0x5E
        else:
            i += 1
    return out


def clusters(rows, threshold=0.8, min_selectors=4):
    """Cluster id per row: rows whose selector sets have a Jaccard index of at least `threshold`
    (both sets holding at least `min_selectors`) are joined, transitively."""
    sets = [frozenset(selectors(r["code"])) for r in rows]
    parent = list(range(len(rows)))

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    freq = Counter(x for s in sets if len(s) >= min_selectors for x in s)
    index = defaultdict(list)
    order = {}
    for i, s in enumerate(sets):
        if len(s) < min_selectors:
            continue
        ordered = sorted(s, key=lambda x: (freq[x], x))
        order[i] = ordered
        prefix = len(s) - math.ceil(threshold * len(s)) + 1  # prefix filter: a similar pair shares one
        for x in ordered[:prefix]:
            index[x].append(i)
    for i, ordered in order.items():
        prefix = len(ordered) - math.ceil(threshold * len(ordered)) + 1
        seen = set()
        for x in ordered[:prefix]:
            for j in index[x]:
                if j > i and j not in seen:
                    seen.add(j)
                    inter = len(sets[i] & sets[j])
                    if inter / (len(sets[i]) + len(sets[j]) - inter) >= threshold:
                        parent[find(i)] = find(j)
    return [find(i) for i in range(len(rows))]


def cluster_boot(idx, cid, series, n=2000, seed=7):
    """Cluster bootstrap over the contracts `idx`. `series` maps a name to per-contract values;
    returns {name: (low, high)} for the mean of each series over the drawn contracts. Draws are
    shared by every series, so differences between series are paired."""
    groups = defaultdict(list)
    for j in idx:
        groups[cid[j]].append(j)
    members = list(groups.values())
    size = [len(m) for m in members]
    sums = {k: [sum(v[j] for j in m) for m in members] for k, v in series.items()}
    rng = random.Random(seed)
    g = len(members)
    draws = {k: [] for k in series}
    for _ in range(n):
        pick = [rng.randrange(g) for _ in range(g)]
        total = sum(itemgetter(*pick)(size)) if g > 1 else size[pick[0]]
        for k, arr in sums.items():
            tot = sum(itemgetter(*pick)(arr)) if g > 1 else arr[pick[0]]
            draws[k].append(tot / total)
    out = {}
    for k, xs in draws.items():
        xs.sort()
        out[k] = (xs[int(0.025 * n)], xs[int(0.975 * n) - 1])
    return out, len(members)


SLICES = {
    "headline": lambda r: r["headline"],
    "legacy": lambda r: r["random_sample"] and r["pipeline"] == "legacy",
    "via_ir": lambda r: r["random_sample"] and r["pipeline"] == "via_ir",
    "namespaced": lambda r: r["namespaced_sample"],
    "compiler_unseen": lambda r: r["compiler_unseen"],
    "vyper": lambda r: r["pipeline"] == "vyper",
    "headline_unflagged": lambda r: r["headline"] and not r.get("flagged"),
}


def median(xs):
    return statistics.median(xs) if xs else None


def main():
    args = sys.argv[1:]
    global IGNORE_KIND, EXCLUDED_SLOTS
    opts = {"--ref": None, "--json": None, "--table": None, "--plain-table": None, "--drop": ""}
    versions, timing, tools, rest = {}, {}, {}, []
    i = 0
    while i < len(args):
        a = args[i]
        if a in opts:
            opts[a] = args[i + 1]
            i += 2
        elif a == "--ignore-kind":
            IGNORE_KIND = True
            i += 1
        elif a == "--exclude-slots":
            for line in open(args[i + 1]):
                h = line.split("#", 1)[0].strip().lower().removeprefix("0x")
                if h:
                    EXCLUDED_SLOTS.add("0x" + h.rjust(64, "0"))
            i += 2
        elif a == "--versions":
            i += 1
            while i < len(args) and not args[i].startswith("--"):
                k, v = args[i].split("=", 1)
                versions[k] = v
                i += 1
        elif a == "--timing":
            i += 1
            while i < len(args) and not args[i].startswith("--"):
                k, v = args[i].split("=", 1)
                timing[k] = v
                i += 1
        else:
            rest.append(a)
            i += 1
    data = rest[0]
    for a in rest[1:]:
        k, v = a.split("=", 1)
        tools[k] = v
    dropped = set(filter(None, opts["--drop"].split(",")))
    rows = [r for r in map(json.loads, open(data)) if r["id"] not in dropped]
    df = defaultdict(int)
    for r in rows:
        for k in {norm(v) for v in r["vars"]} - {None}:
            df[k] += 1
    cid = clusters(rows)
    per, plain, times, ref_times = {}, {}, {}, {}
    for name, path in tools.items():
        by = {p["id"]: p for p in map(json.loads, open(path))}
        preds = [by.get(r["id"]) for r in rows]
        if any(p is None for p in preds):
            sys.exit(f"score.py: {name} has no prediction for {sum(p is None for p in preds)} contracts")
        per[name] = [score(r["vars"], p.get("vars"), df) for r, p in zip(rows, preds)]
        plain[name] = [counts(r["vars"], p.get("vars")) for r, p in zip(rows, preds)]
        times[name] = median([p["wall_ms"] for p in preds if p.get("wall_ms") is not None])
        refs = [p["ref_wall_ms"] for p in preds if p.get("ref_wall_ms") is not None]
        if refs:
            ref_times[name] = median(refs)
        if name in timing:
            ids = {r["id"] for r in rows}
            sample = [p for p in map(json.loads, open(timing[name])) if p["id"] in ids]
            times[name] = median([p["wall_ms"] for p in sample if p.get("wall_ms") is not None])
            ref_times[name] = median([p["ref_wall_ms"] for p in sample if p.get("ref_wall_ms") is not None])
            if times[name] is None or ref_times[name] is None:
                sys.exit(f"score.py: the --timing file for {name} has no contract of this set with both wall_ms and ref_wall_ms")
    unknown = [n for n in timing if n not in tools]
    if unknown:
        sys.exit(f"score.py: --timing names {', '.join(unknown)}, which is not a scored tool")
    ref = opts["--ref"] or next(iter(tools))
    ratio = {n: (t / ref_times.get(n, times[ref]) if t is not None else None) for n, t in times.items()}
    report = {"n": len(rows), "versions": versions, "slices": {}, "median_ms": times, "time_relative": ratio}
    for s, f in SLICES.items():
        idx = [j for j, r in enumerate(rows) if f(r)]
        if not idx:
            continue
        series = {n: per[n] for n in tools}
        series.update({f"{ref}-{n}": [per[ref][j] - per[n][j] for j in range(len(rows))] for n in tools if n != ref})
        cl, k = cluster_boot(idx, cid, series)
        out = {"n": len(idx), "clusters": k, "tools": {}, "minus": {}}
        for name in tools:
            xs = [per[name][j] for j in idx]
            tp = sum(plain[name][j][0] for j in idx)
            pr = sum(plain[name][j][1] for j in idx)
            tr = sum(plain[name][j][2] for j in idx)
            prec, rec = (tp / pr if pr else 0.0), (tp / tr if tr else 0.0)
            out["tools"][name] = {"score": statistics.mean(xs), "ci95": boot(xs), "ci95_cluster": cl[name],
                                  "precision": prec, "recall": rec,
                                  "f1": 2 * prec * rec / (prec + rec) if prec + rec else 0.0,
                                  "right": tp, "predicted": pr, "true": tr}
            if name != ref:
                d = [per[ref][j] - per[name][j] for j in idx]
                out["minus"][name] = {"diff": statistics.mean(d), "ci95": boot(d), "ci95_cluster": cl[f"{ref}-{name}"],
                                      "better": sum(x > 1e-12 for x in d), "worse": sum(x < -1e-12 for x in d)}
        report["slices"][s] = out
    if opts["--json"]:
        json.dump(report, open(opts["--json"], "w"), indent=1)
    h = report["slices"]["headline"]
    rivals = [n for n in tools if n != ref]
    best = max(rivals, key=lambda n: h["tools"][n]["score"])
    pct = lambda x: f"{100 * x:.1f}"  # noqa: E731

    def rel(name):
        if ratio[name] is None:
            return "n/a"
        text = f"{ratio[name]:.0f}x" if ratio[name] >= 10 else f"{ratio[name]:.2f}x"
        return "≤" + text if name in ref_times and name not in timing else text

    order = [ref] + sorted(rivals, key=lambda n: -h["tools"][n]["score"])
    lines = ["| Tool | Score | 95% CI | Time |", "| --- | ---: | ---: | ---: |"]
    for name in order:
        sc = h["tools"][name]
        lo, hi = sc["ci95_cluster"]
        lines.append(f"| {name} | {pct(sc['score'])} | {pct(lo)}, {pct(hi)} | {rel(name)} |")
    m = h["minus"][best]
    lines.append(f"| {ref} minus {best} | {pct(m['diff'])} | {pct(m['ci95_cluster'][0])}, {pct(m['ci95_cluster'][1])} | |")
    table = "\n".join(lines) + "\n"
    if opts["--table"]:
        open(opts["--table"], "w").write(table)
    print(table)
    plain_lines = ["| Tool | Precision | Recall | F1 |", "| --- | ---: | ---: | ---: |"]
    for name in order:
        sc = h["tools"][name]
        plain_lines.append(f"| {name} | {pct(sc['precision'])} | {pct(sc['recall'])} | {pct(sc['f1'])} |")
    plain_table = "\n".join(plain_lines) + "\n"
    if opts["--plain-table"]:
        open(opts["--plain-table"], "w").write(plain_table)
    print(plain_table)
    for s, out in report["slices"].items():
        cells = "  ".join(f"{n} {out['tools'][n]['score']:.3f}" for n in tools)
        print(f"{s:16} n={out['n']:4} clusters={out['clusters']:4}  {cells}")


if __name__ == "__main__":
    main()
