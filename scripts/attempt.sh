#!/usr/bin/env bash
# Runs the checks for one part and records the result as one attempt.
#
#   scripts/attempt.sh store|group|raft|node|flags|simplify|all
#
# The author agent runs this each time it believes the part is done. Every run is
# added to timeline/attempts/<part>.jsonl, so the number of failed attempts in a pull
# request is a count and not a memory.
set -uo pipefail
cd "$(dirname "$0")/.."
part=${1:?usage: scripts/attempt.sh store|group|raft|node|flags|simplify|all}
t() { cargo test -p minikv --no-fail-fast "$@" 2>&1; }
# 300 seeds let a bug through that 5,717 found (decision 9). The line looks like a test's.
long() {
  cargo build --release -q -p testkit && target/release/dst "$1" 0 20000 \
    && echo "test simulated_$1 ... ok" || echo "test simulated_$1 ... FAILED"
}
run() {
  case $part in
    store) t -p minikv --test examples_codec --test examples_store --test prop_codec --test prop_store --test diff --test e2e_cli --test adversary
           long store ;;
    group) t -p minikv --test examples_group
           RUSTFLAGS="--cfg loom" CARGO_TARGET_DIR=target/loom t -p minikv --release --test loom_group ;;
    raft)  t -p minikv --test examples_raft; long cluster ;;
    node)  t -p minikv --test e2e_nodes --test adversary ;;
    # Change 7: the rules F1 to F8 and R8, version 2 of N5, and the tests of what they touch.
    flags) t -p minikv --test examples_flags --test examples_raft --test prop_raft --test api --test dst --test e2e_nodes --test e2e_wire --test adversary
           long cluster ;;
    # A change that fits none of the parts.
    all)   t --workspace ;;
    # A rewrite that must change nothing: every test, and the previous version next to this one.
    simplify) t --workspace; long store; long cluster
           scripts/prev.sh && cargo build --release -q --manifest-path compare/Cargo.toml && compare/target/release/versions 100000 \
             && echo "test same_as_before ... ok" || echo "test same_as_before ... FAILED" ;;
  esac
}
grep -qE "^    $part\)" "$0" || { echo "unknown part $part. Add it to run() first"; exit 2; }
log=$(mktemp)
start=$(date +%s)
# The first gate. The tests run all the same, so that one attempt shows everything that is wrong.
{ scripts/complexity.py && echo "test complexity ... ok" || echo "test complexity ... FAILED"; } | tee "$log"
run | tee -a "$log"
python3 - "$log" "$part" "$start" <<'PY'
import json, re, sys, time, os
log, part, start = open(sys.argv[1]).read(), sys.argv[2], int(sys.argv[3])
failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", log, re.M)))
passed = len(re.findall(r"^test \S+ .*\.\.\. ok", log, re.M))
built = not re.search(r"^error(\[E\d+\])?: (?!test failed|\d+ target)", log, re.M)
highest = re.search(r"the highest has (\d+)", log)
os.makedirs("timeline/attempts", exist_ok=True)
path = f"timeline/attempts/{part}.jsonl"
n = sum(1 for _ in open(path)) + 1 if os.path.exists(path) else 1
entry = dict(part=part, attempt=n, at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
             seconds=int(time.time()) - start, built=built, passed=passed, failed=failed,
             highest_complexity=int(highest[1]) if highest else None,
             ok=built and not failed and passed > 0)
open(path, "a").write(json.dumps(entry) + "\n")
print(f"\nattempt {n} on {part}: {'ok' if entry['ok'] else 'FAILED'}, {passed} passed, failed: {failed or 'none'}")
sys.exit(0 if entry["ok"] else 1)
PY
