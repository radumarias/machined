#!/usr/bin/env bash
# What a flag can't undo: bytes that are on the disk already.
#
#   experiments/release/format.sh
#
# **Staged.** A new, shorter way to write small values, in two orders.
#   1. One release that reads and writes it. After a problem the old program comes back and
#      can't open its own files any more.
#   2. First a release that only reads it, then one that writes it. Going back one step works.
# The comparison with the previous version (scripts/compare.sh) sees it before anything is released.
set -euo pipefail
cd "$(dirname "$0")/../.."
here=$PWD/experiments/release work=$PWD/.work/format
rm -rf "$work"; mkdir -p "$work"
git ls-files -z -- crates compare human/acceptance Cargo.toml Cargo.lock | tar -c --null -T - | tar -x -C "$work"
version() { # where, which patch
  rm -rf "$work/one"; mkdir -p "$work/one"; cp -r crates "$work/one/"
  if [[ $2 != none ]]; then patch -p1 -s -d "$work/one" -i "$here/format-$2.patch"; fi
  rm -rf "$1"; cp -r "$work/one/crates/minikv/src" "$1"; find "$1" -type f -exec touch {} +
}
mkdir -p "$work/.prev"
printf '[package]\nname = "minikv-prev"\nversion = "0.0.0"\nedition = "2021"\nautobins = false\n[lints.rust]\nunexpected_cfgs = "allow"\n' >"$work/.prev/Cargo.toml"
result='{'
try() { # name, before, after, what it is
  version "$work/.prev/src" "$2"; version "$work/crates/minikv/src" "$3"
  (cd "$work/compare" && cargo build -q --release 2>/dev/null)
  local out; out=$("$work/compare/target/release/versions" 20000 || true)
  echo "== $4"; grep opens <<<"$out" | cut -c1-170
  local back=true; grep -q "old_opens_new: ok" <<<"$out" || back=false
  local on=true; grep -q "new_opens_old: ok" <<<"$out" || on=false
  local lives; lives=$(grep -oP "old_opens_new: FAILED in \K\d+" <<<"$out" || echo 0)
  result+="\"$1\": {\"what\": \"$4\", \"forward\": $on, \"back\": $back, \"failed_lives\": $lives, \"lives\": 20000}, "
}
try at_once none read-and-write "one release that reads and writes the new form"
try read_first none read "first release: it only reads the new form"
try write_second read read-and-write "second release: it writes the new form too"
echo "${result%, }}" | python3 -m json.tool --indent 1 >timeline/format.json
