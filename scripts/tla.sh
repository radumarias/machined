#!/usr/bin/env bash
# The TLA+ checks. Needs Java 11 or later. Downloads the TLA+ tools once and checks their hash.
#
#   scripts/tla.sh trace [first-seed]   are the steps of the real code steps of the model?
#   scripts/tla.sh model                every order of events, within the bounds of tla/MC.cfg
#   scripts/tla.sh mistakes             switch on each design mistake: TLC has to find it
set -euo pipefail
cd "$(dirname "$0")/.."
jar=${TLA_JAR:-tools/tla2tools.jar}
if [[ ! -f $jar ]]; then
  mkdir -p tools
  curl -fsSL -o "$jar.part" https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
  echo "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88  $jar.part" | { sha256sum -c - || shasum -a 256 -c -; } >/dev/null
  mv "$jar.part" "$jar"
fi
jar=$(realpath "$jar")
tlc() { (cd tla && java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers auto -metadir "$(mktemp -d)" "$@" 2>/dev/null); }
case ${1:-} in
  trace)
    cargo run --release -q -p testkit --bin trace -- "${2:-0}" 20 150
    tlc -config TraceCheck.cfg TraceCheck | grep -vE '^(Parsing|Semantic|TLC2|Running|Starting|Computed|Computing|  |\()' ;;
  model) tlc -config MC.cfg RaftLite ;;
  mistakes)
    for m in CommitOldTerms ForgetVote BlindTruncate; do
      sed "s/$m = FALSE/$m = TRUE/" tla/Mistakes.cfg > tla/.mistake.cfg
      if out=$(tlc -simulate num=200000 -depth 60 -config .mistake.cfg RaftLite); then
        echo "$m: NOT FOUND"; else echo "$m: found, $(grep -oE 'Invariant [A-Za-z0-9_]+ is violated' <<<"$out" | head -1)"; fi
    done; rm -f tla/.mistake.cfg ;;
  *) echo "usage: scripts/tla.sh trace|model|mistakes"; exit 2 ;;
esac
