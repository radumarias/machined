#!/usr/bin/env bash
# Builds `minikv` as it was before a change, and prints where it is.
#
#   scripts/older.sh [commit]     default: the older program of change 18, as its page names it
#
# Only for that one replacement (N7) and for repeating the simulated release, which needs the flag `new-send`.
set -euo pipefail
cd "$(dirname "$0")/.."
commit=${1:-$(grep -oP '^"The older program" is .*`\K[0-9a-f]{40}(?=`)' human/changes/0018-settle-new-send.md)}
work=$PWD/.work/older/$commit
if [[ ! -x $work/minikv ]]; then
  rm -rf "$work/src" && mkdir -p "$work/src"
  git archive "$commit" crates Cargo.toml Cargo.lock human/acceptance | tar -x -C "$work/src"
  (cd "$work/src" && CARGO_TARGET_DIR="$work/target" cargo build -q --release -p minikv) >&2
  cp "$work/target/release/minikv" "$work/minikv"
fi
echo "$work/minikv"
