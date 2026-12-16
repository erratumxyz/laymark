#!/usr/bin/env python3
"""Turn Gigahorse LayoutOut.csv files into benchmark prediction rows.
usage: collect.py all.jsonl work_dir log out.jsonl [laymark_preds.jsonl]
With a laymark prediction file from the same machine, each row also carries ref_wall_ms, laymark's time on that contract.
A variable's width comes from its packed byte range, else from its inferred type (address 20,
bool 1, uintN/intN N/8, bytesN N), else a full word. A static array whose element type is a value type,
a mapping, a dynamic array, string or bytes becomes one variable per element. Time per contract is the sum of the stage
times Gigahorse logs; a contract with no output (timeout or error) gets an empty answer."""
import json, re, sys
from pathlib import Path
data, work, log, out = sys.argv[1:5]
ref = {}
if len(sys.argv) > 5:
    ref = {p["id"]: p["wall_ms"] for p in map(json.loads, open(sys.argv[5])) if p.get("wall_ms") is not None}
times = {}
for l in open(log):
    m = re.search(r"\d+: (\S+?)\.?h?e?x?\s+completed in ([\d. +]+) secs", l)
    if m:
        # The log cuts long names short, so keep the visible prefix and match on it below.
        times[m.group(1).split('.')[0]] = sum(float(x) for x in m.group(2).split('+')) * 1000
def timed(name):
    if name in times: return times[name]
    hits = [k for k in times if len(k) >= 40 and name.startswith(k)]
    return times[max(hits, key=len)] if hits else None
def width(t):
    t = t.strip()
    if t == "address": return 20
    if t == "bool": return 1
    m = re.fullmatch(r"u?int(\d+)", t)
    if m: return int(m.group(1)) // 8
    m = re.fullmatch(r"bytes(\d+)", t)
    if m: return int(m.group(1))
    return 32
n_out = 0
with open(out, "w") as fh:
    for l in open(data):
        r = json.loads(l); name = r["id"].replace(":", "_")
        f = Path(work) / name / "out" / "LayoutOut.csv"
        vars_, err = [], None
        if f.exists():
            n_out += 1
            seen = set()
            for row in f.read_text().splitlines():
                p = row.split("\t")
                if len(p) < 4: continue
                kind, slot, low, high = p[0], int(p[1], 16), int(p[2]), int(p[3])
                t = p[4] if len(p) > 4 else ""
                s = "0x%064x" % slot
                if kind == "mapping": v = (s, 0, 32, "map")
                elif kind == "array": v = (s, 0, 32, "bytes" if t in ("string", "bytes") else "dyn_array")
                elif kind == "packed": v = (s, low, high - low + 1, "scalar")
                elif kind == "var": v = (s, 0, width(t) if t else 32, "scalar")
                elif kind == "static_array" and re.fullmatch(r"(.+)\[(\d+)\]", t):
                    # A fixed-size array is one variable per element, packed as solc packs them: 32 // width
                    # elements to a word for widths up to 16 bytes, one to a word above that.
                    et, count = re.fullmatch(r"(.+)\[(\d+)\]", t).groups()
                    ek = ("bytes" if et in ("string", "bytes") else "dyn_array" if et.endswith("[]")
                          else "map" if et.startswith("mapping") else "scalar")
                    if ek == "scalar" and not re.fullmatch(r"address|bool|u?int\d+|bytes\d+", et):
                        continue  # struct and nested-array elements: Gigahorse names the type but not its size or members
                    w = width(et) if ek == "scalar" else 32
                    if not 1 <= w <= 32: continue  # not a solc type
                    per = 32 // w if w <= 16 else 1
                    for e in range(int(count)):
                        v = ("0x%064x" % (slot + e // per), (e % per) * w, w, ek)
                        if v in seen: continue
                        seen.add(v)
                        vars_.append({"slot": v[0], "offset": v[1], "width": v[2], "kind": v[3]})
                    continue
                else: v = (s, 0, 32, "scalar")
                if v in seen: continue
                seen.add(v)
                vars_.append({"slot": v[0], "offset": v[1], "width": v[2], "kind": v[3]})
        else:
            err = "no output"
        row = {"id": r["id"], "vars": vars_, "wall_ms": timed(name), "error": err}
        if r["id"] in ref:
            row["ref_wall_ms"] = ref[r["id"]]
        fh.write(json.dumps(row) + "\n")
print("contracts with output:", n_out, "timed:", len(times), file=sys.stderr)
