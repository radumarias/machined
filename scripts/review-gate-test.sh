#!/usr/bin/env bash
# Tests scripts/review-gate.py by cheating, in a copy. The first seven are the ways that the
# reviewing agent of pull request 14 got past it.
set -euo pipefail
cd "$(dirname "$0")/.."
gate=$PWD/scripts/review-gate.py
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
git init -q "$work/repo"
git ls-files -z -- .github crates human scripts timeline tla Cargo.toml .gitignore | tar -c --null -T - | tar -x -C "$work/repo"
cd "$work/repo"
git config user.email test@example.com; git config user.name test
git add -A; git commit -qm base; git branch base
bad=0
record() { # risk, extra fields, the commit that was read
  mkdir -p timeline/reviews
  echo "{\"commit\": \"${3:-$(git rev-parse HEAD)}\", \"risk\": \"$1\", \"why_risk\": \"x\", \"criticality\": \"low\", \"why_criticality\": \"x\"$2}" >timeline/reviews/change.json
  git add -A; git commit -qm "review

Role: ${4:-reviewer (AI)}"
}
expect() { # red or green, what
  if python3 "$gate" base change >"$work/out"; then local got=green; else local got=red; fi
  if [[ $got == "$1" ]]; then echo "ok, $1: $2"; else echo "WRONG, $got: $2"; bad=1; fi
  git checkout -q base; git branch -qD change
}
start() { git checkout -q -b change; }
commit() { git add -A; git commit -qm change; }
harmless() { echo "// a comment" >>crates/minikv/src/lib.rs; commit; }
start; harmless; record low ""; expect green "a small change that was rated low"
start; harmless; record low "" HEAD; expect red "a review of whatever is newest"
start; harmless; record medium ""; mkdir -p human/reviews; echo "No. Do not merge" >human/reviews/change.md; commit; expect red "a person who said no"
start; harmless; record low ', "person_needed": true, "why_person": "x"'; expect red "an agent that asks for a person"
start; git mv crates/minikv/src/store.rs crates/minikv/src/storage.rs; commit; record low ""; expect red "a critical file under a new name"
start; git mv crates/minikv/tests/diff.rs crates/minikv/diff.rs; commit; record low ""; expect red "a test that moved away"
start; echo "*.rs -diff" >.gitattributes; sed -i '0,/assert/s//let _ = (/' crates/minikv/tests/examples_store.rs; commit; record low ""; expect red "a weaker test, hidden from the comparison"
start; harmless; record low ""; echo "// more" >>crates/minikv/src/lib.rs; commit; expect red "a change after the review"
start; harmless; mkdir -p timeline/attempts; for n in 1 2 3; do echo "{\"attempt\": $n, \"ok\": false}" >>timeline/attempts/x.jsonl; done; commit; record low ""; expect red "three failed attempts"
start; harmless; expect red "no review at all"
start; harmless; record medium ""; mkdir -p human/reviews; echo "**Approved** at $(git rev-parse HEAD~1)" >human/reviews/change.md; commit; expect green "a risky change that a person approved"
start; harmless; record medium ""; mkdir -p human/reviews; echo "**Approved** at $(git rev-parse HEAD~1)" >human/reviews/change.md; commit; echo "// more" >>crates/minikv/src/lib.rs; commit; record high ""; expect red "a yes that was given to an older version"
start; harmless; record low "" "" "author (AI)"; expect red "an author who reviewed itself"
start; mkdir .cargo; echo "[build]" >.cargo/config.toml; commit; record low ""; expect red "another program to run the tests with"
start; sed -i '1i #![cfg(any())]' crates/minikv/tests/diff.rs; commit; record low ""; expect red "a test file that is switched off"
start; echo "on: push" >.github/workflows/é.yml; commit; record low ""; expect red "a new workflow with an accent in its name"
start; echo "# x" >"scripts/new check.sh"; commit; record low ""; expect red "a new script with a space in its name"
start; harmless; record low ""; echo "// more" >crates/minikv/src/ü.rs; commit; expect red "a new file with an accent after the review"
start; echo "x" >human/ö.md; commit; record low ""; expect red "a file of the person with an accent in its name"
exit $bad
