#!/usr/bin/env bash
# Makes the starting point of the plain builds in the folder $1: the same program and the same tests as on
# the commit $2, without anything that belongs to the method. No contracts, rule names, instructions, skills, gates or history.
set -euo pipefail
to=$1 commit=$2
mkdir -p "$to"; [[ -z $(ls -A "$to") ]] || { echo "$to isn't empty"; exit 1; }
git archive "$commit" crates Cargo.toml Cargo.lock .gitignore | tar -x -C "$to"
cd "$to"
rm -f crates/minikv/tests/api.rs crates/minikv/src/proofs.rs
python3 - <<'P'
import re
from pathlib import Path
RULE = r"[SRNCGFE]\d+(?: v\d+)?"
RULES = rf"{RULE}(?:(?:, | and | to ){RULE})*"
for f in [*Path("crates").rglob("*.rs"), *Path("crates").rglob("Cargo.toml"), Path("Cargo.toml")]:
    s = f.read_text()
    if f.suffix == ".toml":
        s = re.sub(r'\[\[test\]\]\nname = "acceptance"\npath = [^\n]*\n\n?', "", s)
        s = re.sub(r'description = [^\n]*', 'description = "A small crash-safe key-value store."', s)
        s = s.replace('exclude = ["fuzz"]\n', "").replace(", 'cfg(kani)'", "")
    s = re.sub(r"^#\[cfg\(kani\)\]\nmod proofs;\n", "", s, flags=re.M)
    s = re.sub(r"^[ \t]*//[/!]? rule: .*\n", "", s, flags=re.M)
    s = re.sub(rf"\s*\((?:rules? )?{RULES}\)", "", s, flags=re.I)
    s = re.sub(rf"(\"|// ?|//[/!] ){RULES}[:.] ", r"\1", s)
    s = re.sub(rf"[:.] Rules? {RULES}(?:, and {RULES} for [^.\n]*)?\.", ".", s)
    s = re.sub(rf": rules {RULES}\.", ".", s)
    s = re.sub(r"\s*\(decision \d+\)", "", s)
    s = re.sub(r"\bfn [a-z]\d+_(?:[a-z]\d+_)*", "fn ", s)
    f.write_text(s)
def edit(f, *pairs):
    p = Path(f); s = p.read_text()
    for a, b in pairs:
        assert a in s, (f, a)
        s = s.replace(a, b)
    p.write_text(s)
edit("crates/minikv/src/lib.rs", ("""//!
//! What each part must do is in `human/contracts/CONTRACTS.md`. The rule IDs in
//! comments (C2, S4, R5 and so on) come from there.
""", ""))
edit("crates/minikv/src/disk.rs", ("""The `Disk` trait was given to the author agent;
//! `FsDisk` is its work.
//!
//! The rules a crash follows are in section 0 of `human/contracts/CONTRACTS.md`.
""", "\n"))
edit("crates/minikv/src/main.rs", ("//! The command line. Sections 5 and 6 of `human/contracts/CONTRACTS.md`.", "//! The command line."))
edit("crates/testkit/src/disk.rs", (", by the rules in section 0 of the contracts", ""))
edit("crates/minikv/tests/adversary.rs", ("//! Written by the attacking agent, which did not write `minikv`. See `agents/adversary.md`.", "//! Tests for bugs that were found once."))
for f, *pairs in [
    ("crates/minikv/src/sync.rs", (" Given to the author agent, not written by it.", "")),
    ("crates/minikv/src/group.rs", ("Stops at the first error: G4 allows no call after it.", "Stops at the first error: no call may follow it.")),
    ("crates/minikv/src/raft.rs", ("S9: a whole frame", "A whole frame")),
    ("crates/minikv/src/store.rs", ("`wal.synced` is what makes S6 possible.", "`wal.synced` is what makes it possible to notice damage.")),
    ("crates/minikv/tests/prop_store.rs", ("Property tests for the store, straight from rules S2 to S13.", "Property tests for the store."), ("S6, as written: damage", "Damage")),
    ("crates/minikv/tests/examples_raft.rs", ("Example tests for replication. Rules R1 to R8, on hand-written", "Example tests for replication, on hand-written")),
    ("crates/minikv/tests/prop_raft.rs", ("Property test for rule R8: a leader", "Property test: a leader"), ("/// R8 for what node 0 sent.", "/// Each entry was sent once by node 0.")),
    ("crates/minikv/tests/prop_codec.rs", ("Property tests for the codec: each rule, for any input.", "Property tests for the codec, for any input.")),
    ("crates/minikv/tests/diff.rs", ("Rule S1 for the store, C1 to C5 for the bytes on disk. ", "The store, and the bytes on disk. ")),
    ("crates/minikv/tests/e2e_nodes.rs", (', "F1");', ");")),
    ("crates/minikv/tests/adversary.rs", ('.expect("N3")', '.expect("not written")'), ("minikv-adversary-", "minikv-regressions-")),
    ("crates/testkit/src/store_sim.rs", ("S1, S3 and S4 after a reopen: the state", "After a reopen: the state")),
    ("crates/testkit/src/cluster.rs", ("The rules R1 to R4 and R8 are checked", "What must always hold is checked"), ("R1, and the other half of R3: a new leader", "A new leader")),
    ("crates/minikv/tests/examples_flags.rs", ("Rules F1, F2, F5 and F7, with", "With")),
    ("crates/minikv/tests/examples_repair.rs", ('first(kept)), "S16");', 'first(kept)));'), ('"S4 goes on"', '"the numbers go on"')),
    ("crates/minikv/tests/e2e_cli.rs", ('"E4, {why}: {out:?}"', '"{why}: {out:?}"'), ('"E4, {why}: no message"', '"{why}: no message"')),
    ("crates/minikv/tests/prop_repair.rs", ("If not, S17 wants the files set aside", "If not, the files are set aside")),
]:
    edit(f, *pairs)
Path("crates/minikv/tests/adversary.rs").rename("crates/minikv/tests/regressions.rs")
P
cat > README.md <<'R'
# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk
    cargo run -p minikv -- mydir put session anna ttl 1800     # ends by itself after 1800 seconds

The other commands are `del`, `scan`, `count`, `load`, `compact`, `repair` and `node`. Run `minikv` without arguments to see them all.

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.
R
mkdir -p .github/workflows
cat > .github/workflows/checks.yml <<'Y'
name: tests
on: { pull_request: { branches: [plain-base-2] } }
permissions: { contents: read }
concurrency: { group: "tests-${{ github.ref }}", cancel-in-progress: true }
jobs:
  test:
    runs-on: ubuntu-latest
    timeout-minutes: 8
    steps:
      - uses: actions/checkout@v4
      - uses: actions/cache@v4
        with: { path: "~/.cargo/registry\ntarget", key: "plain2-${{ hashFiles('Cargo.lock') }}" }
      - run: cargo clippy --workspace --all-targets -q -- -D warnings
      - run: cargo test --workspace -q
Y
