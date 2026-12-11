#!/usr/bin/env python3
"""Drive a line-server tool over a dataset and record one prediction row per contract.

usage: run_lineserver.py data.jsonl out.jsonl [--timeout S] [--json-string] -- cmd [args...]

One hex code per line in (or a JSON string with --json-string), one JSON line out: an array of
variables, or the object `laymark --serve` writes ({"variables": [...]}, or {"error": "..."}).
Timing covers the request and the response, after one warm-up request, one contract at a time.
A contract that passes the ceiling gets an empty answer and the process is restarted. Each row also
carries laymark's `truncated` flag (null for tools that do not report one).
"""
import argparse, json, os, selectors, subprocess, sys, time

def start(cmd):
    return subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                            text=True, bufsize=1)

def ask(p, payload, timeout):
    p.stdin.write(payload + "\n"); p.stdin.flush()
    sel = selectors.DefaultSelector(); sel.register(p.stdout, selectors.EVENT_READ)
    if not sel.select(timeout):
        return None
    return p.stdout.readline()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("data"); ap.add_argument("out")
    ap.add_argument("--timeout", type=float, default=60.0)
    ap.add_argument("--json-string", action="store_true")
    argv = sys.argv[1:]
    if "--" not in argv:
        sys.exit("usage: run_lineserver.py data.jsonl out.jsonl [--timeout S] [--json-string] -- cmd [args...]")
    k = argv.index("--")
    a = ap.parse_args(argv[:k])
    cmd = argv[k + 1:]
    rows = [json.loads(l) for l in open(a.data)]
    enc = (lambda c: json.dumps(c)) if a.json_string else (lambda c: c)
    p = start(cmd)
    ask(p, enc(rows[0]["code"]), a.timeout)  # warm-up
    with open(a.out, "w") as fh:
        for i, r in enumerate(rows):
            t0 = time.perf_counter()
            try:
                line = ask(p, enc(r["code"]), a.timeout)
            except (BrokenPipeError, OSError):
                line = None
            dt = (time.perf_counter() - t0) * 1000
            err = None
            truncated = None
            if line is None or line == "":
                err = "timeout" if line is None else "crash"
                p.kill(); p.wait(); p = start(cmd); pred = []
            else:
                try:
                    pred = json.loads(line)
                    if isinstance(pred, dict):  # laymark --serve: {"variables": [...]} or {"error": "..."}
                        truncated = pred.get("truncated")
                        pred = pred.get("variables") if "error" not in pred else None
                    if not isinstance(pred, list): pred, err = [], "not a list"
                except Exception:
                    pred, err = [], "bad json"
            fh.write(json.dumps({"i": i, "id": r.get("id", i), "vars": pred, "wall_ms": dt, "error": err, "truncated": truncated}) + "\n")
            fh.flush()
    p.stdin.close(); p.wait()

if __name__ == "__main__":
    main()
