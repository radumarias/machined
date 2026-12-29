#!/bin/sh
# Builds each wrong variant from ../../trial and runs its case. usage: wrong/run.sh <checks> <old minikv> [name...]
here=$(cd "$(dirname "$0")" && pwd)
checks=$(realpath "$1") old=$(realpath "$2"); shift 2
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
export CARGO_TARGET_DIR="$work/target"
[ $# -gt 0 ] || set -- $(cd "$here" && ls *.patch | sort -V)
for name; do
    name=${name%.patch}
    rm -rf "$work/src"; mkdir "$work/src"; cp -r "$here/../../trial/Cargo.toml" "$here/../../trial/Cargo.lock" "$here/../../trial/crates" "$work/src"
    (cd "$work/src" && patch -s -p1 < "$here/$name.patch" && cargo build --offline --release -q -p minikv --bin minikv 2> "$work/err") || { echo "$name: doesn't build"; cat "$work/err"; continue; }
    "$checks" "${name%%-*}" "$work/target/release/minikv" "$old" > "$work/out"
    meant=$(sed -n 's/^Caught by: //p' "$here/$name.patch")
    if grep -q "^BUG $meant " "$work/out"; then said=caught; else said=MISSED; fi
    echo "$name: $said by $meant; all: $(grep '^BUG' "$work/out" | cut -d' ' -f2 | tr '\n' ' ')"
    grep "^BUG $meant " "$work/out" | cut -c1-260 | sed 's/^/    /'
done
