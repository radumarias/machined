#!/bin/sh
# Builds each wrong variant from ../../trial and runs all checks. usage: wrong/run.sh <checks> <old minikv> [name...]
# A name with a slash is taken as it is, so ../right/other-design shows a right one.
here=$(cd "$(dirname "$0")" && pwd)
checks=$(realpath "$1") old=$(realpath "$2"); shift 2
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
export CARGO_TARGET_DIR="$work/target"
[ $# -gt 0 ] || set -- $(cd "$here" && ls *.patch | sort -V)
for name; do
    name=${name%.patch}
    rm -rf "$work/src"; mkdir "$work/src"; cp -r "$here/../../trial/Cargo.toml" "$here/../../trial/Cargo.lock" "$here/../../trial/README.md" "$here/../../trial/crates" "$work/src"
    on=$(sed -n 's/^On: //p' "$here/$name.patch")
    (cd "$work/src" && { [ -z "$on" ] || patch -s -p1 < "$here/../$on.patch"; } && patch -s -p1 < "$here/$name.patch" && cargo build --offline --release -q -p minikv --bin minikv 2> "$work/err") || { echo "$name: doesn't build"; cat "$work/err"; continue; }
    "$checks" backup "$work/target/release/minikv" "$old" > "$work/out"
    meant=$(sed -n 's/^Caught by: //p' "$here/$name.patch")
    if [ -z "$meant" ]; then said="right"; elif grep -q "^BUG $meant " "$work/out"; then said="caught by $meant"; else said="MISSED by $meant"; fi
    echo "$name: $said; all: $(grep -E '^(BUG|ERROR)' "$work/out" | cut -d' ' -f1,2 | sed 's/^BUG //' | tr '\n' ' ')"
    [ -z "$meant" ] || grep "^BUG $meant " "$work/out" | cut -c1-300 | sed 's/^/    /'
done
