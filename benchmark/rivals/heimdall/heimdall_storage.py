#!/usr/bin/env python3
"""Storage-layout recovery adapter for heimdall-rs 0.9.3 (offline, raw runtime bytecode).

heimdall's Solidity output hides slot numbers (variables are renamed store_a, store_b ...
per function, so names collide across functions). Its Yul output keeps the raw
`sload(0x..)` / `sstore(0x..)` expressions inside `case 0x<selector> { ... }` blocks, so
this adapter runs `heimdall decompile --include-yul --skip-resolving` and parses that.

predict(code_hex) -> {"vars": [...], "wall_ms": float, "error": str|None}
CLI: python3 heimdall_storage.py in.jsonl out.jsonl [--jobs N] [--timeout S] [--max-rss-mb MB]
(the memory ceiling reads `ps`; --max-rss-mb 0 turns it off)

A contract gets a time ceiling (60 s) and a memory ceiling (2 GB of resident memory, checked every
tenth of a second after the first half second). heimdall-rs can grow past 7 GB on a contract it does not
finish, so a run that reaches either ceiling is stopped and reported as an error ("timeout" or
"memory"), which the scorer counts as an empty answer.
"""
import argparse
import json
import os
import re
import shutil
import sys
import threading
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
HEIMDALL = os.environ.get("HEIMDALL_BIN", os.path.join(HERE, "bin", "heimdall"))

# ---------------------------------------------------------------- Yul expression parser

TOK = re.compile(r"0x[0-9a-fA-F]+|\d+|[A-Za-z_]\w*|[(),]")
KEYWORDS = {"if", "switch", "case", "for", "function", "let", "leave", "default"}


class Node:
    __slots__ = ("fn", "args", "val")

    def __init__(self, fn=None, args=None, val=None):
        self.fn, self.args, self.val = fn, args or [], val


def parse_line(line):
    """Return every top-level call expression found on one Yul line, in order."""
    toks = TOK.findall(line)
    out, i = [], 0

    def expr(i):
        t = toks[i]
        if t[0].isdigit():
            return Node(val=int(t, 0)), i + 1
        if i + 1 < len(toks) and toks[i + 1] == "(" and t not in KEYWORDS:
            i += 2
            args = []
            while i < len(toks) and toks[i] != ")":
                if toks[i] == ",":
                    i += 1
                    continue
                a, i = expr(i)
                args.append(a)
            return Node(fn=t, args=args), i + 1
        return Node(fn="$" + t), i + 1  # variable / identifier

    while i < len(toks):
        if i + 1 < len(toks) and toks[i + 1] == "(" and toks[i] not in KEYWORDS:
            n, i = expr(i)
            out.append(n)
        else:
            i += 1
    return out


# ---------------------------------------------------------------- mask helpers

def low_mask_width(m):
    """2^(8w)-1 -> w, else None."""
    if m > 0 and (m + 1) & m == 0 and m.bit_length() % 8 == 0:
        return m.bit_length() // 8
    return None


def pow256_exp(d):
    """2^(8k) -> k (k>=1), else None."""
    if d > 0 and d & (d - 1) == 0 and d.bit_length() % 8 == 1 and d > 1:
        return (d.bit_length() - 1) // 8
    return None


def zero_runs(keep):
    """Byte-aligned runs of 0x00 bytes in a 32-byte keep mask -> [(offset_from_lsb, width)]."""
    b = keep.to_bytes(32, "big")[::-1]  # b[0] = least significant byte
    runs, i = [], 0
    while i < 32:
        if b[i] == 0:
            j = i
            while j < 32 and b[j] == 0:
                j += 1
            runs.append((i, j - i))
            i = j
        else:
            i += 1
    return runs


# ---------------------------------------------------------------- analysis

class Collector:
    def __init__(self):
        self.slots = {}  # slot -> {"acc": {(off,w): [readers,writers]}, "kind": None|"map"|"arr", "bytes": bool}

    def slot(self, s):
        return self.slots.setdefault(s, {"acc": {}, "kind": None, "bytes": False,
                                         "r": set(), "w": set()})

    def read(self, s, sel, off=0, w=32):
        e = self.slot(s)
        e["acc"].setdefault((off, w), [set(), set()])[0].add(sel)
        e["r"].add(sel)

    def write(self, s, sel, off=0, w=32):
        e = self.slot(s)
        e["acc"].setdefault((off, w), [set(), set()])[1].add(sel)
        e["w"].add(sel)

    def hashed(self, root, kind, sel, is_write):
        e = self.slot(root)
        if e["kind"] != "map":  # map dominates
            e["kind"] = kind
        (e["w"] if is_write else e["r"]).add(sel)


class Walker:
    def __init__(self, col):
        self.col = col
        self.sel = None
        self.mem = {}

    def reset(self, sel):
        self.sel = sel
        self.mem = {}

    # value classes: ("lit", n) | ("hash", root, kind) | None
    def visit(self, node, anc, ctx):
        if node.fn is None:
            return ("lit", node.val)
        fn = node.fn
        if fn == "sstore":
            return self.visit_sstore(node, anc)
        # evaluate children first (left to right)
        vals = [self.visit(a, anc + [node], ctx) for a in node.args]
        if fn == "sha3" and len(node.args) == 2:
            return self.eval_sha3(vals)
        if fn == "mstore" and len(node.args) == 2:
            a = vals[0]
            if a and a[0] == "lit" and a[1] in (0, 0x20):
                self.mem[a[1]] = vals[1]
            return None
        if fn == "add" and len(vals) == 2:
            a, b = vals
            if a and b and a[0] == "lit" and b[0] == "lit":
                return ("lit", (a[1] + b[1]) % (1 << 256))
            for x, y in ((a, b), (b, a)):
                if x and x[0] == "hash":
                    return x
            # add(LIT, dynamic) -> fixed-size array element rooted at LIT
            for x, y in ((a, b), (b, a)):
                if x and x[0] == "lit" and y is None:
                    return ("arrelem", x[1])
            return None
        if fn == "sload" and len(vals) == 1:
            self.visit_sload(node, anc, vals[0], ctx)
            return None
        if fn == "and" and len(vals) == 2:
            # bytes/string marker: and(0x01, sload(S)) / and(sload(S), 0x01)
            for x, y in ((node.args[0], node.args[1]), (node.args[1], node.args[0])):
                if x.fn is None and x.val == 1 and y.fn == "sload" and y.args and y.args[0].fn is None:
                    self.col.slot(y.args[0].val)["bytes"] = True
        return None

    def eval_sha3(self, vals):
        off, ln = vals
        if not (off and off[0] == "lit" and off[1] == 0 and ln and ln[0] == "lit"):
            return None
        if ln[1] == 0x40:
            c, kind = self.mem.get(0x20), "map"
        elif ln[1] == 0x20:
            c, kind = self.mem.get(0), "arr"
        else:
            return None
        if c and c[0] == "lit":
            return ("hash", c[1], kind)
        if c and c[0] == "hash":
            return ("hash", c[1], "map" if "map" in (c[2], kind) else kind)
        return None

    def slot_target(self, cls):
        """Classify a slot-argument value: returns ("lit", s) | ("hash", root, kind) | ("elem", s) | None"""
        if cls is None:
            return None
        if cls[0] == "lit":
            return ("lit", cls[1])
        if cls[0] == "hash":
            return cls
        if cls[0] == "arrelem":
            return ("elem", cls[1])
        return None

    def visit_sload(self, node, anc, cls, ctx):
        t = self.slot_target(cls)
        if t is None:
            return
        if t[0] == "hash":
            self.col.hashed(t[1], t[2], self.sel, False)
            return
        if t[0] == "elem":
            self.col.read(t[1], self.sel)
            return
        s = t[1]
        shape = self.shape(node, anc)
        if shape[0] == "marker":
            return
        if shape[0] == "keep":
            if ctx and ctx.get("slot") == s:
                ctx["keeps"].extend(shape[1])
            else:
                # outside an sstore to the same slot a non-low mask is just a masked read
                self.col.read(s, self.sel, *shape[2])
            return
        self.col.read(s, self.sel, shape[1], shape[2])

    def shape(self, node, anc):
        """Look at ancestors of an sload(LIT) to find the packed (offset,width)."""
        cur, off, i = node, 0, len(anc) - 1
        par = anc[i] if i >= 0 else None
        if par is not None and par.fn == "div" and par.args[0] is cur and par.args[1].fn is None:
            k = pow256_exp(par.args[1].val)
            if k is not None:
                off, cur, i = k, par, i - 1
                par = anc[i] if i >= 0 else None
        if par is not None and par.fn == "and" and len(par.args) == 2:
            other = par.args[1] if par.args[0] is cur else par.args[0]
            if other.fn is None:
                m = other.val
                if m == 1:
                    return ("marker",)
                w = low_mask_width(m)
                if w is not None:
                    return ("read", off, w)
                if off == 0:
                    runs = zero_runs(m)
                    # fallback "read" shape if this turns out not to be an sstore keep mask
                    return ("keep", runs, (0, 32))
        if off:
            return ("read", off, 32 - off)  # shifted down, unmasked: variable reaches the top
        return ("read", 0, 32)

    def visit_sstore(self, node, anc):
        if len(node.args) != 2:
            return None
        sv = self.visit(node.args[0], anc + [node], None)
        t = self.slot_target(sv)
        ctx = {"slot": t[1] if t and t[0] == "lit" else None, "keeps": []}
        self.visit(node.args[1], anc + [node], ctx)
        if t is None:
            return None
        if t[0] == "hash":
            self.col.hashed(t[1], t[2], self.sel, True)
        elif t[0] == "elem":
            self.col.write(t[1], self.sel)
        else:
            if ctx["keeps"]:
                for off, w in ctx["keeps"]:
                    if w < 32:
                        self.col.write(t[1], self.sel, off, w)
            else:
                self.col.write(t[1], self.sel)
        return None


def analyze_yul(text):
    col = Collector()
    wk = Walker(col)
    depth_stack = []  # brace depth at which a case block ends
    depth = 0
    in_comment = False
    wk.reset(None)
    for raw in text.split("\n"):
        line = raw.strip()
        if in_comment:
            if "*/" in line:
                in_comment = False
            continue
        if line.startswith("/*"):
            if "*/" not in line:
                in_comment = True
            continue
        if line.startswith("//") or not line:
            continue
        m = re.match(r"case (0x[0-9a-fA-F]{1,8}) \{", line)
        if m:
            wk.reset("0x%08x" % int(m.group(1), 16))
            depth_stack.append(depth)
        elif line.startswith("default {"):
            wk.reset(None)
            depth_stack.append(depth)
        for n in parse_line(line):
            wk.visit(n, [], None)
        depth += line.count("{") - line.count("}")
        if depth_stack and depth <= depth_stack[-1]:
            depth_stack.pop()
            wk.reset(None)
    return col


def collect_to_vars(col):
    out = []
    for s in sorted(col.slots):
        e = col.slots[s]
        slot_hex = "0x%064x" % s
        r, w = sorted(x for x in e["r"] if x), sorted(x for x in e["w"] if x)
        if e["kind"] == "map":
            out.append({"slot": slot_hex, "offset": 0, "width": 32, "kind": "map", "readers": r, "writers": w})
        elif e["kind"] == "arr":
            kind = "bytes" if e["bytes"] else "dyn_array"
            out.append({"slot": slot_hex, "offset": 0, "width": 32, "kind": kind, "readers": r, "writers": w})
        elif e["bytes"]:
            out.append({"slot": slot_hex, "offset": 0, "width": 32, "kind": "bytes", "readers": r, "writers": w})
        else:
            acc = e["acc"]
            if not acc:
                continue
            partial = [k for k in acc if k[1] < 32]
            for (off, wd), (rd, wr) in sorted(acc.items()):
                if partial and wd == 32:
                    continue
                # drop whole-struct / multi-field copies that span a narrower access
                if any(k != (off, wd) and off <= k[0] and k[0] + k[1] <= off + wd for k in acc):
                    continue
                out.append({"slot": slot_hex, "offset": off, "width": wd, "kind": "scalar",
                            "readers": sorted(x for x in rd if x), "writers": sorted(x for x in wr if x)})
    return out


# ---------------------------------------------------------------- heimdall runner

def _rss_mb(pid):
    """Resident memory of a process in MB, 0 when it cannot be read (it has just exited)."""
    try:
        out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True, timeout=5).stdout.split()
        return int(out[0]) / 1024.0 if out else 0.0
    except Exception:  # noqa: BLE001
        return 0.0


def _watch(proc, limit_mb, stop, hit):
    """Kill proc once its resident memory passes limit_mb."""
    if stop.wait(0.5):
        return
    while not stop.wait(0.1):
        if proc.poll() is None and _rss_mb(proc.pid) > limit_mb:
            hit.set()
            proc.kill()
            return


def predict(code_hex, timeout_s=60.0, heimdall_timeout_ms=55000, max_rss_mb=2048):
    t0 = time.perf_counter()
    err, vars_ = None, []
    tmp = tempfile.mkdtemp(prefix="heimdall_")
    try:
        code = code_hex.strip()
        if code.startswith("0x"):
            code = code[2:]
        if not code:
            raise ValueError("empty bytecode")
        env = dict(os.environ, HOME=tmp)
        cmd = [
            HEIMDALL, "decompile", "0x" + code, "--include-yul", "--skip-resolving", "-d",
            "--color", "never", "-q", "-t", str(heimdall_timeout_ms), "-o", os.path.join(tmp, "out"),
        ]
        p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env, cwd=tmp)
        stop, hit = threading.Event(), threading.Event()
        watcher = threading.Thread(target=_watch, args=(p, max_rss_mb, stop, hit), daemon=True)
        if max_rss_mb > 0:
            watcher.start()
        try:
            stdout, stderr = p.communicate(timeout=timeout_s)
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            raise
        finally:
            stop.set()
            if watcher.is_alive():
                watcher.join()
        if hit.is_set():
            raise MemoryError("memory")
        yul = os.path.join(tmp, "out", "decompiled.yul")
        if not os.path.exists(yul):
            raise RuntimeError("heimdall produced no output (rc=%s): %s" % (p.returncode, (stderr or stdout)[-300:]))
        with open(yul) as f:
            vars_ = collect_to_vars(analyze_yul(f.read()))
    except subprocess.TimeoutExpired:
        err = "timeout"
    except MemoryError:
        err = "memory"
    except Exception as ex:  # noqa: BLE001
        err = "%s: %s" % (type(ex).__name__, ex)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return {"vars": vars_, "wall_ms": (time.perf_counter() - t0) * 1000.0, "error": err}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("inp")
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--timeout", type=float, default=60.0)
    ap.add_argument("--max-rss-mb", type=int, default=2048)
    a = ap.parse_args()
    if a.max_rss_mb > 0 and not shutil.which("ps"):
        sys.exit("heimdall_storage: `ps` is needed to enforce the memory ceiling; install it or pass --max-rss-mb 0")
    rows = [json.loads(line) for line in open(a.inp) if line.strip()]

    def work(r):
        res = predict(r["code"], a.timeout, max_rss_mb=a.max_rss_mb)
        return {"id": r.get("id"), **res}

    with ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex, open(a.out, "w") as fo:
        for res in ex.map(work, rows):
            fo.write(json.dumps(res) + "\n")


if __name__ == "__main__":
    main()
