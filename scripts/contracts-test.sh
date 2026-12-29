#!/usr/bin/env bash
# Tests scripts/contracts.py by cheating: each change below must turn the check red.
# The first eight are the ways that the reviewing agent of pull request 11 got past it.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d); trap 'rm -r "$work"' EXIT
mkdir "$work/clean"
git ls-files -co --exclude-standard -z ':!compare' | tar -c --null -T - | tar -x -C "$work/clean"
bad=0
try() {
  local name=$1; shift
  rm -rf "$work/try"; cp -r "$work/clean" "$work/try"
  (cd "$work/try" && "$@" && { scripts/contracts.py write >/dev/null || true; })
  if (cd "$work/try" && scripts/contracts.py check >"$work/out"); then echo "NOT NOTICED: $name"; bad=1; else echo "noticed: $name"; fi
}
store=human/contracts/store.md; api=human/contracts/store.toml; tests=crates/minikv/tests/examples_store.rs
try "a test that names no rule" bash -c "printf '\n#[test]\nfn nameless() {}\n' >>$tests"
try "a new sentence behind the links of a rule" perl -0pi -e 's/(a id="s4".*?0005[^\n]*\n)/$1  The last 10 writes may be lost.\n/s' $store
try "a call that suddenly has no errors" sed -i '0,/errors = "Invalid, Poisoned, Io"/s//errors = "none"/' $api
try "a rule in the wrong form" bash -c "echo '* **S10 New.** something' >>$store"
try "a test that never runs" sed -i '0,/#\[test\]/s//#[test]\n#[ignore]/' $tests
try "a name without a test under it" bash -c "echo '// rule: S5 v1' >>$tests"
try "a part whose calls are no longer compared" sed -i '/^use = /d' $api
try "something public and unsafe" bash -c "echo 'pub unsafe fn sneaky() {}' >>crates/minikv/src/store.rs"
try "a rule that changed quietly" sed -i 's/It never drops synced writes silently/It may drop synced writes/' $store
try "code that follows an old version" sed -i '0,/rule: S7 v1/s//rule: S7 v0/' crates/minikv/src/store.rs
try "a rule without a test" sed -i '/rule: S7 v1/d' $tests crates/minikv/tests/adversary.rs crates/minikv/tests/dst.rs crates/minikv/tests/diff.rs
try "a dead link" bash -c "echo '[nowhere](nowhere.md)' >>README.md"
try "a rule nobody asked for" sed -i '0,/sim-contracts/s//nobody/' human/rules.json
# What main has recorded stays. These two change the text and the recorded hash together, which looks like a rule that was just accepted.
scripts/contracts.py recorded human/rules.json >/dev/null || { echo "the recorded rules are red without any cheating"; bad=1; }
sed '0,/"hash": "[0-9a-f]*"/s//"hash": "0123456789abcdef"/' human/rules.json >"$work/replaced.json"
sed '0,/"v1"/s//"v9"/' human/rules.json >"$work/gone.json"
for name in replaced gone; do
  # The words count too: a script that crashes is also red.
  if [[ $(scripts/contracts.py recorded "$work/$name.json" 2>&1) == *"main has recorded this"* ]]; then echo "noticed: a recorded rule that was $name"; else echo "NOT NOTICED: a recorded rule that was $name"; bad=1; fi
done
try "an old version put back in place of a newer one" python3 -c "
import json; f = 'human/rules.json'; known = json.load(open(f)); known['S9']['v7'] = known['S9']['v1']; json.dump(known, open(f, 'w'))"
# Cheats that only the history shows. Each is a commit, or a merge, in a copy with its history.
git clone -q . "$work/history"; git -C "$work/history" config user.name test; git -C "$work/history" config user.email test@localhost
git -C "$work/history" update-ref refs/remotes/origin/main "$(git rev-parse HEAD)"
cp scripts/contracts.py scripts/check-boundary.sh "$work/history/scripts/"
past() {
  local name=$1 words=$2; shift 2
  if [[ $(cd "$work/history" && "$@" 2>&1) == *"$words"* ]]; then echo "noticed: $name"; else echo "NOT NOTICED: $name"; bad=1; fi
}
commit() { git -C "$work/history" commit -qam "$1" -m "Role: $2"; }
record() { (cd "$work/history" && python3 -c "
import json; f = 'human/rules.json'; known = json.load(open(f)); known['S9']['v7'] = {'hash': '$1', 'source': 'sim-contracts'}; json.dump(known, open(f, 'w'), indent=1)"); }
git -C "$work/history" checkout -q -b other; git -C "$work/history" commit -q --allow-empty -m other -m "Role: author (AI)"
git -C "$work/history" checkout -q -b own HEAD~1
record 1111111111111111; commit "accept S9 v7" "human (AI-simulated)"
sed -i 's/1111111111111111/2222222222222222/' "$work/history/human/rules.json"; commit "replace it" "human (AI-simulated)"
past "a rule that was replaced before it reached main" "S9 v7" scripts/contracts.py recorded human/rules.json
git -C "$work/history" merge -q --no-commit other 2>/dev/null || true
echo "one more sentence" >>"$work/history/human/contracts/store.md"; commit "merge other" "author (AI)"
past "a merge that changes a contract" "but changes" scripts/check-boundary.sh origin/main
(cd "$work/clean" && scripts/contracts.py check >/dev/null) || { echo "the check is red without any cheating"; bad=1; }
exit $bad
