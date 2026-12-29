#!/usr/bin/env bash
# Runs the hidden tests of a change. They wait on a branch hidden/<branch of the change>.
#
#   scripts/hidden.sh <branch of the change> [base]
#
# It prints the IDs of the rules that failed and nothing else, because the agent that writes the
# code may read this output. The names, the cases and the code of the tests stay hidden.
# A change that brings a new page in human/changes/ must have hidden tests. A bug fix may have none.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
branch=$1 base=${2:-origin/main}
file=human/acceptance/${branch//\//-}.rs
found=0; git ls-remote --exit-code -q origin "refs/heads/hidden/$branch" >/dev/null || found=$?
if [[ $found == 2 ]]; then
  if git diff --name-only --diff-filter=A "$base...HEAD" -- 'human/changes/*' | grep -v README.md | grep -q .; then
    echo "this change has a contract of its own, but no branch hidden/$branch with tests for it"; exit 1
  fi
  echo "no hidden tests, and no new contract that would need them"; exit 0
elif [[ $found != 0 ]]; then
  echo "can't reach the hidden tests"; exit 1
fi
git fetch -q origin "hidden/$branch"
work=$(mktemp -d)
# A name of its own each time, so that no test target can stand in for it.
name=hidden_$RANDOM$RANDOM
trap 'rm -rf crates/minikv/tests/$name.* target/debug/deps/$name-* target/debug/incremental/$name-*; rm -r "$work"' EXIT
git show "FETCH_HEAD:$file" >"crates/minikv/tests/$name.rs" 2>/dev/null || { echo "the branch has no $file"; exit 1; }
if ! grep -q "$(sha256sum "crates/minikv/tests/$name.rs" | cut -d' ' -f1)" human/acceptance/COMMITMENT.md; then
  echo "the hidden tests are not the ones that were promised in human/acceptance/COMMITMENT.md"; exit 1
fi
count=$(grep -c '#\[test\]' "crates/minikv/tests/$name.rs")
# The programs beside `minikv` that some hidden tests need. They find them by these names.
if grep -q MINIKV_TEST_NODE "crates/minikv/tests/$name.rs"; then
  cargo build -q --profile test -p testkit --bin minikv-test-node || { echo "minikv-test-node doesn't build"; exit 1; }
  export MINIKV_TEST_NODE=$PWD/target/debug/minikv-test-node
fi
if grep -q MINIKV_OLDER "crates/minikv/tests/$name.rs"; then
  MINIKV_OLDER=$(scripts/older.sh) || { echo "the older program doesn't build"; exit 1; }
  export MINIKV_OLDER
fi
# Without the file that proptest would leave behind with the failing case in it.
if PROPTEST_FAILURE_PERSISTENCE=off cargo test -p minikv --test "$name" >"$work/log" 2>&1 && grep -q "^test result: ok. $count passed" "$work/log"; then
  echo "all $count hidden tests passed"; exit 0
fi
if ! grep -q '^test result' "$work/log"; then
  echo "the hidden tests don't build against this change. Its calls are not the ones in the contract"; exit 1
fi
echo "hidden tests failed for these rules:"
# A test's name starts with its rule, like f3_off_means_off.
grep -oE '^    [a-z]+[0-9]+_' "$work/log" | tr -d ' _' | tr a-z A-Z | sort -u | sed 's/^/  /'
exit 1
