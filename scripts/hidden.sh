#!/usr/bin/env bash
# Runs the hidden tests of a change, if a branch hidden/<change> has some.
#
#   scripts/hidden.sh <branch of the change>
#
# It prints the IDs of the rules that failed and nothing else, because the agent that writes the
# code may read this output. The names, the cases and the code of the tests stay hidden.
set -euo pipefail
cd "$(dirname "$0")/.."
branch=$1
file=human/acceptance/${branch//\//-}.rs
if ! git ls-remote --exit-code -q origin "refs/heads/hidden/$branch" >/dev/null; then
  echo "no hidden tests for $branch"; exit 0
fi
git fetch -q origin "hidden/$branch"
work=$(mktemp -d)
trap 'rm -f crates/minikv/tests/hidden.rs; rm -r "$work"' EXIT
git show "FETCH_HEAD:$file" >"$work/hidden.rs"
sum=$(sha256sum "$work/hidden.rs" | cut -d' ' -f1)
if ! grep -q "$sum" human/acceptance/COMMITMENT.md; then
  echo "the hidden tests are not the ones that were promised in human/acceptance/COMMITMENT.md"; exit 1
fi
cp "$work/hidden.rs" crates/minikv/tests/hidden.rs
if cargo test -q -p minikv --test hidden >"$work/log" 2>&1; then
  echo "all $(grep -c '#\[test\]' "$work/hidden.rs") hidden tests passed"; exit 0
fi
if grep -q '^error' "$work/log" && ! grep -q '^test result' "$work/log"; then
  echo "the hidden tests don't build against this change. Its calls are not the ones in the contract"; exit 1
fi
echo "hidden tests failed for these rules:"
# A test's name starts with its rule, like f3_off_means_off.
grep -oE '^    [a-z]+[0-9]+_|^test [a-z]+[0-9]+_.* FAILED' "$work/log" | grep -oE '[a-z]+[0-9]+' | tr a-z A-Z | sort -u | sed 's/^/  /'
exit 1
