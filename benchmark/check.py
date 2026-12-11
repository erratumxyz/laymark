#!/usr/bin/env python3
"""Fail unless a fresh run reproduces the published benchmark tables.

Usage: check.py [published.md results.md tolerance.json [block]]

With no arguments it checks the score table in README.md (results.md, tolerance.json) and the
plain precision and recall table in benchmark/REPORT.md (plain.md, tolerance-plain.json). A
published table sits between the <block>:start and <block>:end comments; the block is
"benchmark" unless named. It may carry columns the run does not write (the plain table in
REPORT.md has the counts), but every column of the run's table must be there, in order.
results.md is the same table, written by run.sh. tolerance.json maps a column
name to {"abs": n} or {"rel": n}; every other column must match exactly.
Every number in a toleranced cell is compared on its own, so write numbers
without thousands separators and put a space after each comma.

A number within tolerance still fails if it moves across the column's pivot, or
on or off it. The pivot is 0 unless the entry sets "pivot", so a lead cannot
turn into a tie or a loss unnoticed.
"""
import json
import math
import re
import sys
from pathlib import Path

NUMBER = re.compile(r"[-+]?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?")
PLACEHOLDER = re.compile(r"\bTBD\b|\bTODO\b|\{|\}", re.IGNORECASE)
SEPARATOR = re.compile(r":?-+:?")
NOT_A_NUMBER = re.compile(r"\b(nan|inf|n/a)\b", re.IGNORECASE)


def fail(message):
    sys.exit(f"benchmark check failed: {message}")


def read(path):
    try:
        return path.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"cannot read {path.name}: {error.strerror}")


def parse(text, name):
    """Return (header, rows) for a block that holds one markdown table."""
    lines = [line.strip() for line in text.strip().splitlines()]
    if any(not (line.startswith("|") and line.endswith("|")) for line in lines):
        fail(f"{name} must hold only a table")
    cells = [[c.strip().replace("**", "") for c in line[1:-1].split("|")] for line in lines]
    if len(cells) < 3:
        fail(f"{name} has no rows")
    header, rows = cells[0], cells[2:]
    if len(cells[1]) != len(header) or not all(map(SEPARATOR.fullmatch, cells[1])):
        fail(f"{name}: the second line must be the separator row")
    for row in rows:
        if len(row) != len(header):
            fail(f"{name}: a row has {len(row)} cells, the header has {len(header)}")
        if any(PLACEHOLDER.search(cell) for cell in row):
            fail(f"{name} still has a placeholder: {' | '.join(row)}")
    return header, rows


def published_table(text, name, block="benchmark"):
    start, end = f"<!-- {block}:start -->", f"<!-- {block}:end -->"
    if text.count(start) != 1 or text.count(end) != 1 or text.index(start) > text.index(end):
        fail(f"{name} needs one {block}:start comment followed by one {block}:end comment")
    return parse(text.split(start)[1].split(end)[0], f"the {block} table in {name}")


def is_size(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def load_limits(path, header):
    try:
        limits = json.loads(read(path))
    except ValueError as error:
        fail(f"{path.name} is not valid JSON: {error}")
    if not isinstance(limits, dict):
        fail(f"{path.name} must map column names to limits")
    for column, spec in limits.items():
        if column not in header:
            fail(f"{path.name} names a column the table lacks: {column}")
        if not (isinstance(spec, dict)
                and len(spec.keys() & {"abs", "rel"}) == 1
                and spec.keys() <= {"abs", "rel", "pivot"}
                and all(map(is_size, spec.values()))):
            fail(f'{path.name}: {column} needs {{"abs": n}} or {{"rel": n}}, '
                 'optionally with "pivot", all finite and >= 0')
    return limits


def numbers(cell, column):
    """The numbers in a toleranced cell. Only an empty cell may have none."""
    if re.search(r"\d,\d", cell):
        fail(f"{column}: {cell!r} has a thousands separator or a comma with no space")
    found = [float(n) for n in NUMBER.findall(cell)]
    if cell and (not found or NOT_A_NUMBER.search(cell)):
        fail(f"{column}: {cell!r} needs a number")
    return found


def within(old, new, spec, column):
    old_numbers, new_numbers = numbers(old, column), numbers(new, column)
    if NUMBER.sub("#", old) != NUMBER.sub("#", new):
        return False
    pivot = spec.get("pivot", 0)
    for a, b in zip(old_numbers, new_numbers):
        limit = spec["abs"] if "abs" in spec else spec["rel"] * abs(a)
        if abs(a - b) > limit + 1e-9 or (a > pivot, a < pivot) != (b > pivot, b < pivot):
            return False
    return True


def main(doc, results, tolerance, block="benchmark"):
    header, published = published_table(read(doc), doc.name, block)
    fresh_header, fresh = parse(read(results), results.name)
    keep = [i for i, column in enumerate(header) if column in fresh_header]
    if [header[i] for i in keep] != fresh_header:
        fail(f"columns differ: {doc.name} {header}, run {fresh_header}")
    header, published = fresh_header, [[row[i] for i in keep] for row in published]
    limits = load_limits(tolerance, header)

    if len(published) != len(fresh):
        fail(f"rows differ: {doc.name} has {len(published)}, run has {len(fresh)}")

    wrong = []
    for old_row, new_row in zip(published, fresh):
        if limits and not any(NUMBER.search(old) for column, old in zip(header, old_row) if column in limits):
            fail(f"row {old_row[0]!r} has no number to check")
        for column, old, new in zip(header, old_row, new_row):
            spec = limits.get(column)
            if not (within(old, new, spec, column) if spec else old == new):
                wrong.append(f"  {old_row[0]}, {column}: {doc.name} {old!r}, run {new!r}")
    if wrong:
        fail("the table is not reproduced\n" + "\n".join(wrong))
    print(f"{block} table reproduced: {len(published)} rows")


if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    args = sys.argv[1:]
    if not args:
        main(here.parent / "README.md", here / "results.md", here / "tolerance.json")
        main(here / "REPORT.md", here / "plain.md", here / "tolerance-plain.json", "plain")
    elif len(args) in (3, 4):
        main(*map(Path, args[:3]), *args[3:])
    else:
        fail("expected no arguments, or published.md results.md tolerance.json [block]")
