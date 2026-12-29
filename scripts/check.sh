#!/usr/bin/env bash
# The checks of one version, in two steps. scripts/compare.sh checks it against the previous one. CI runs exactly this script, so a red run can be repeated here.
#
#   scripts/check.sh quick    complexity, rules and links, what we ship, build, lint, every ordinary test, the role boundary
#   scripts/check.sh deep     long simulations, thread interleavings, Miri, a short fuzz run, TLA+
#
# Slow ones stay commands to run by hand: mutation testing, the planted bugs (experiments/run.py, which plants them in commit 8954b17), Kani, the whole TLA+ model.
set -euo pipefail
cd "$(dirname "$0")/.."
say() { printf '\n== %s\n' "$*"; }
quick() {
  say "role boundary"; scripts/check-boundary.sh
  say "complexity"; scripts/complexity.py
  say "rules, links and sources"; scripts/contracts.py check; scripts/contracts.py recorded human/rules.json; scripts/contracts-test.sh; scripts/review-gate-test.sh; scripts/timeline.py check
  say "what we ship"; scripts/shipped.py
  say "lint"; cargo clippy --workspace --all-targets -q -- -D warnings
  say "unit, integration, property, differential and end-to-end tests"; cargo test --workspace -q
}
deep() {
  say "simulated stores and clusters"
  cargo build --release -q -p testkit
  target/release/dst store 0 20000
  target/release/dst cluster 0 20000
  say "thread interleavings (loom)"
  RUSTFLAGS="--cfg loom" CARGO_TARGET_DIR=target/loom cargo test -q -p minikv --release --test loom_group
  say "undefined behavior (Miri)"
  MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -q -p minikv --test examples_codec --test examples_store
  say "fuzzing, ${FUZZ_SECONDS:-20} seconds for each target"
  for target in decode open ops; do
    cargo +nightly fuzz run "$target" -- -max_total_time="${FUZZ_SECONDS:-20}" -verbosity=0
  done
  say "the real code against the TLA+ model"
  scripts/tla.sh trace
}
case ${1:-} in quick) quick ;; deep) deep ;; *) echo "usage: scripts/check.sh quick|deep"; exit 2 ;; esac
