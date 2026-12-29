#!/usr/bin/env bash
# Puts the previous version of the code next to this one, under the name minikv-prev, so
# that one program can use both.
#
#   scripts/prev.sh [base]     base: a branch or commit (default: origin/main)
set -euo pipefail
cd "$(dirname "$0")/.."
base=$(git merge-base "${1:-origin/main}" HEAD)
rm -rf .prev && mkdir -p .prev
git archive "$base" crates/minikv/src human | tar -x -C .prev
# The archive carries the commit's time, and cargo would take an older time for "nothing new".
find .prev -type f -exec touch {} +
mv .prev/crates/minikv/src .prev/src
cat > .prev/Cargo.toml <<'T'
[package]
name = "minikv-prev"
version = "0.0.0"
edition = "2021"
publish = false
autobins = false
[lints.rust]
unexpected_cfgs = "allow"
T
echo "$base" > .prev/BASE
echo "previous version: $(git log -1 --format='%h %s' "$base")"
