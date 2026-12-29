#!/usr/bin/env python3
"""Compares what an operation costs in this version and in the previous one.

    scripts/prev.sh [base] && scripts/cost.py

Counted, so the same on every machine, and with a hard limit: CPU instructions (by valgrind),
disk syncs, bytes written, messages and log entries sent. The clock is only reported, because
on a shared machine it says more about the neighbours.

A slowdown that a person accepted is in human/accepted-slowdowns.json. An entry counts only until
it is merged: once the previous version has it too, that version is already the slower one.
"""
import json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COST = ROOT / "compare/target/release/cost"
# How much more is still fine. Instructions move a little when the compiler arranges the same
# code differently. The others only move when the code does something else.
LIMITS = {"instructions": 1.05, "syncs": 1.0, "written": 1.0, "messages": 1.0, "entries": 1.0}
UNITS = {"instructions": "instructions", "syncs": "syncs", "written": "bytes written", "messages": "messages", "entries": "entries sent"}


def measure(version, case):
    with tempfile.NamedTemporaryFile() as f:
        p = subprocess.run(["valgrind", "--tool=callgrind", "--toggle-collect=measured", f"--callgrind-out-file={f.name}", COST, version, case],
                           capture_output=True, text=True, check=True)
    counted = json.loads(p.stdout)
    counted["instructions"] = int(re.search(r"Collected : (\d+)", p.stderr).group(1))
    if not counted["instructions"]:
        sys.exit(f"{case}: valgrind counted nothing, so this check is blind. Is `measured` still in cost.rs?")
    return counted


def clock(version, case):
    out = json.loads(subprocess.run([COST, version, case, "time"], capture_output=True, text=True, check=True).stdout)
    return out["nanos"] / out["ops"]


def accepted():
    def read(path):
        return json.loads(path.read_text()) if path.exists() else []
    before = read(ROOT / ".prev/human/accepted-slowdowns.json")
    return [a for a in read(ROOT / "human/accepted-slowdowns.json") if a not in before]


def short(n):
    return f"{n:,.0f}" if n >= 100 else f"{n:.2f}".rstrip("0").rstrip(".")


def main():
    cases = subprocess.run([COST, "list"], capture_output=True, text=True, check=True).stdout.splitlines()
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        counts = dict(zip([(c, v) for c in cases for v in ("old", "new")], pool.map(lambda a: measure(a[1], a[0]), [(c, v) for c in cases for v in ("old", "new")])))
    lines = ["| Operation | What it uses, each time | Before | After | Change |", "|---|---|---:|---:|---:|"]
    failed, waived, rows = [], accepted(), []
    for case in cases:
        old, new = counts[case, "old"], counts[case, "new"]
        for what, limit in LIMITS.items():
            a, b = old[what] / old["ops"], new[what] / new["ops"]
            if a == b == 0:
                continue
            ratio = b / a if a else float("inf")
            mark = ""
            if ratio > limit:
                pardon = next((w for w in waived if w["case"] == case and w["what"] == what and ratio <= w["up_to"]), None)
                mark = f" accepted in {pardon['decision']}" if pardon else " **too much**"
                if not pardon:
                    failed.append(f"{case}: {short(a)} to {short(b)} {UNITS[what]}, {ratio:.2f} times as much, and the limit is {limit}")
            rows.append(dict(case=case, what=what, before=a, after=b))
            if what in ("instructions", "syncs") or a != b:
                lines.append(f"| {case} | {UNITS[what]} | {short(a)} | {short(b)} | {(ratio - 1) * 100:+.1f}%{mark} |")
    print("\n".join(lines))
    print("\nOn this machine's clock, not a limit: " + ", ".join(
        f"{c} {clock('old', c) / 1000:.1f} to {clock('new', c) / 1000:.1f} µs" for c in cases) + ".")
    (ROOT / ".prev/cost.json").write_text(json.dumps(rows, indent=1))
    for f in failed:
        print(f"\nToo slow: {f}")
    if failed:
        print("\nMake it faster. If the slowdown is worth it, a person decides that and writes it into human/accepted-slowdowns.json.")
    sys.exit(bool(failed))


main()
