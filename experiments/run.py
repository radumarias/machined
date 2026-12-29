#!/usr/bin/env python3
"""Plants each bug alone and runs every technique on it.

    python3 experiments/run.py [--only b01,b02] [--techniques examples,property] [--fuzz-seconds 30] [--workers 2]

The bugs are planted in the version that they were written for and measured on, commit 8954b17, and not in
the newest one: some of them don't fit it any more. That commit has to be here, so a shallow clone isn't enough.

Results go to experiments/results.json: for each bug and technique, whether it was caught and
how long that took. `clean` is the code without a planted bug. Every technique has to pass there,
or its alarms mean nothing. A technique that runs real processes has to fail twice to count.
"""
import argparse, json, os, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Queue
from threading import Lock

ROOT = Path(__file__).resolve().parent.parent
BUGS = ROOT / "experiments" / "bugs"
OUT = ROOT / "experiments" / "results.json"
MEASURED_ON = "8954b17"
LOCK = Lock()

T = "cargo test -q -p minikv"
FUZZ = " && ".join(f"cargo +nightly fuzz run {t} -- -max_total_time=FUZZ -verbosity=0" for t in ("decode", "open", "ops"))
TECHNIQUES = {
    # name: (command, seconds allowed, how often it must fail)
    "examples": (f"{T} --test examples_codec --test examples_store --test examples_group --test examples_raft", 60, 1),
    "end to end": (f"{T} --test e2e_cli --test e2e_nodes", 90, 2),
    "property": (f"{T} --test prop_codec --test prop_store", 90, 1),
    "differential": (f"{T} --test diff", 60, 1),
    "simulation": ("target/release/dst store 0 20000 && target/release/dst cluster 0 20000", 120, 1),
    "fuzzing": (FUZZ, 0, 1),
    "interleavings": (f"RUSTFLAGS='--cfg loom' CARGO_TARGET_DIR=target/loom {T} --release --test loom_group", 90, 1),
    "Miri": ("MIRIFLAGS=-Zmiri-disable-isolation cargo +nightly miri test -q -p minikv --test examples_codec --test examples_store", 180, 1),
    "Kani": ("cargo kani -p minikv --harness c2_decode_frame_is_total --output-format terse", 180, 1),
    "TLA+ trace": ("scripts/tla.sh trace", 120, 1),
    "attack tests": (f"{T} --test adversary", 150, 2),
    "hidden tests": (f"{T} --test acceptance", 60, 1),
}
BUILDS = [
    "cargo test -q --workspace --no-run",
    "cargo build -q --release -p testkit",
    "RUSTFLAGS='--cfg loom' CARGO_TARGET_DIR=target/loom cargo test -q -p minikv --release --test loom_group --no-run",
    "cargo +nightly fuzz build",
]


def sh(work, command, seconds=900):
    start = time.time()
    env = dict(os.environ, PROPTEST_FAILURE_PERSISTENCE="off")
    p = subprocess.Popen(command, shell=True, cwd=work, env=env, text=True, errors="replace", start_new_session=True,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, executable="/bin/bash")
    try:
        out, _ = p.communicate(timeout=seconds)
        code = p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, 9)
        out, _ = p.communicate()
        code = "timeout"
    return code, out, round(time.time() - start, 1)


def first_sign(out):
    """The line that says what went wrong."""
    for pattern in (r"^FAILED after.*", r"^error: Undefined Behavior.*", r"^the simulation itself failed.*", r"^.*does not allow this step.*",
                    r"^(\S+) --- FAILED", r"^test (\S+) \.\.\. FAILED", r"^VERIFICATION:- FAILED", r"^.*panicked at.*\n.*", r"^Error: .*"):
        if m := re.search(pattern, out, re.M):
            return " ".join(m.group(m.lastindex or 0).split())[:240]
    return out.strip().splitlines()[-1][:240] if out.strip() else ""


def fresh(work, patch):
    """The project as it was at MEASURED_ON in `work`, with the patch. Build output from before stays, to save time."""
    work.mkdir(parents=True, exist_ok=True)
    for name in ("crates", "tla", "human", "scripts"):
        shutil.rmtree(work / name, ignore_errors=True)
    files = subprocess.run(["git", "archive", MEASURED_ON], cwd=ROOT, capture_output=True, check=True).stdout
    # -m: every file counts as new, or cargo could keep what it built with the bug before.
    subprocess.run(["tar", "-xm", "--exclude=experiments"], cwd=work, input=files, check=True)
    if patch:
        subprocess.run(["patch", "-p1", "-s", "-i", str(patch)], cwd=work, check=True)


def study(work, bug, names, fuzz_seconds, results):
    fresh(work, None if bug == "clean" else BUGS / f"{bug}.patch")
    for build in BUILDS:
        code, out, _ = sh(work, build)
        if code != 0:
            print(f"{bug} does not build ({build}):\n{out[-3000:]}", flush=True)
            return
    for name in names:
        command, seconds, needed = TECHNIQUES[name]
        command = command.replace("FUZZ", str(fuzz_seconds))
        seconds = seconds or 3 * fuzz_seconds + 60
        fails, sign = 0, ""
        for _ in range(needed):
            code, out, took = sh(work, command, seconds)
            if code == 0:
                break
            fails, sign = fails + 1, "no end within the time allowed" if code == "timeout" else first_sign(out)
        caught = fails == needed
        with LOCK:
            results.setdefault(bug, {})[name] = dict(caught=caught, seconds=took, sign=sign if caught else "", failed_once=0 < fails < needed)
            OUT.write_text(json.dumps(dict(sorted(results.items())), indent=1, ensure_ascii=False) + "\n")
        print(f"{bug:6} {name:14} {'CAUGHT' if caught else 'missed'} {took:6.1f}s  {sign[:120]}", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only")
    ap.add_argument("--techniques")
    ap.add_argument("--fuzz-seconds", type=int, default=30)
    ap.add_argument("--workers", type=int, default=2)
    args = ap.parse_args()
    bugs = args.only.split(",") if args.only else ["clean"] + sorted(p.stem for p in BUGS.glob("b*.patch"))
    names = args.techniques.split(",") if args.techniques else list(TECHNIQUES)
    results = json.loads(OUT.read_text()) if OUT.exists() else {}
    free = Queue()
    for i in range(args.workers):
        free.put(ROOT / ".work" / f"experiment{i}")

    def one(bug):
        work = free.get()
        try:
            study(work, bug, names, args.fuzz_seconds, results)
        finally:
            free.put(work)

    with ThreadPoolExecutor(args.workers) as pool:
        list(pool.map(one, bugs))


main()
