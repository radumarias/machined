#!/usr/bin/env bash
# This version against the previous one: the same answers, each other's files, and the cost.
# Needs valgrind for the cost. CI runs this as a check of its own, beside scripts/check.sh.
#
#   scripts/compare.sh [base]     base: a branch or commit (default: origin/main)
#
# Some changes are meant to differ. Then human/intended-differences.json names the check, the
# call, the rule and the contract change that wanted it. Like an accepted slowdown, an entry counts only until
# it is merged: the next change is compared with a version that has the difference already.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/prev.sh "${1:-origin/main}"
cargo build --release -q --manifest-path compare/Cargo.toml
intended=$(python3 - <<'P'
import json, pathlib
read = lambda p: json.loads(pathlib.Path(p).read_text()) if pathlib.Path(p).exists() else []
before = read(".prev/human/intended-differences.json")
print(*{d["check"] + "=" + d["call"] for d in read("human/intended-differences.json") if d not in before})
P
)
status=0
echo; echo "== same answers and readable files"
compare/target/release/versions "${LIVES:-100000}" $intended || status=1
echo; echo "== cost"
scripts/cost.py | tee .prev/cost.md || status=1
if [[ -n ${GITHUB_STEP_SUMMARY:-} ]]; then cat .prev/cost.md >>"$GITHUB_STEP_SUMMARY"; fi
exit $status
