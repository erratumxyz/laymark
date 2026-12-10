#!/usr/bin/env python3
"""evmole 0.10.1 storage extraction, uncapped, mapped to canonical tuples.
usage: evmole_storage.py data.jsonl out.jsonl   (data rows carry "code"; one warm-up call first)"""
import json, re, sys, time
import evmole

def canon(t: str):
    t = t.strip()
    if t.startswith("mapping("): return "map", 32
    if t.endswith("[]"): return "dyn_array", 32
    if t in ("bytes", "string"): return "bytes", 32
    if t == "bool": return "scalar", 1
    if t == "address": return "scalar", 20
    m = re.fullmatch(r"bytes(\d+)", t)
    if m and 1 <= int(m.group(1)) <= 32: return "scalar", int(m.group(1))
    m = re.fullmatch(r"u?int(\d+)", t)
    if m and int(m.group(1)) % 8 == 0 and 8 <= int(m.group(1)) <= 256: return "scalar", int(m.group(1)) // 8
    return "scalar", 32

def predict(code: str):
    info = evmole.contract_info(code, storage=True)
    out = []
    for r in info.storage or []:
        kind, width = canon(r.type)
        off = r.offset if kind == "scalar" else 0
        if kind != "scalar": width = 32
        width = max(1, min(width, 32 - off))
        out.append({"slot": "0x" + r.slot.lower().rjust(64, "0"), "offset": off, "width": width, "kind": kind,
                    "readers": ["0x" + s for s in r.reads], "writers": ["0x" + s for s in r.writes]})
    return out

def _child(conn):
    import time as _t
    while True:
        code = conn.recv()
        if code is None:
            return
        t0 = _t.perf_counter()
        try:
            v, err = predict(code), None
        except Exception as e:  # noqa: BLE001
            v, err = [], str(e)[:200]
        conn.send((v, err, (_t.perf_counter() - t0) * 1000))


class Worker:
    """evmole in a child process, so one contract that never finishes can be cut off."""

    def __init__(self):
        import multiprocessing as mp
        self.mp = mp.get_context("fork")
        self.start()

    def start(self):
        self.parent, child = self.mp.Pipe()
        self.proc = self.mp.Process(target=_child, args=(child,), daemon=True)
        self.proc.start()

    def run(self, code, timeout):
        # Timed from request to answer over the pipe, as laymark is timed.
        t0 = time.perf_counter()
        self.parent.send(code)
        if self.parent.poll(timeout):
            v, err, _ = self.parent.recv()
            return v, err, (time.perf_counter() - t0) * 1000
        self.proc.kill(); self.proc.join()
        self.start()
        return [], f"timeout after {timeout:.0f} s", timeout * 1000


if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("inp"); ap.add_argument("out")
    ap.add_argument("--timeout", type=float, default=60.0, help="per-contract ceiling in seconds")
    a = ap.parse_args()
    rows = [json.loads(l) for l in open(a.inp)]
    w = Worker()
    w.run(rows[0]["code"], a.timeout)  # warm-up
    with open(a.out, "w") as fh:
        for i, r in enumerate(rows):
            vars_, err, dt = w.run(r["code"], a.timeout)
            fh.write(json.dumps({"i": i, "id": r.get("id", i), "vars": vars_, "wall_ms": dt, "error": err}) + "\n")
            fh.flush()
