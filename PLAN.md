# Plan

| Phase | What | State |
|---|---|---|
| 1. Rust | Contracts, all tests first, the store and its replication, every technique, planted bugs, sample pull requests | In progress |
| 2. Blood | An AI rewrite of the store in [Blood](https://blood-lang.org), the real "machined fork", compared with the Rust version by differential tests | Planned, not started |
| 3. Lean, through Aeneas | Translate the critical Rust parts to Lean and prove properties of the code that already exists | Planned, not started |
| 4. Rattle | Rewrite only the critical core in [Rattle](https://github.com/anthropics/rattle), check it with Rattle's own checker, and compare it with the Rust version by differential tests | Planned, not started |

## The critical core

Phases 3 and 4 only pay off on a small core, so phase 1 keeps it small and apart:

* `codec`: the log's encoding and its checksum. Plain functions from bytes to values, no I/O.
* `raft`: the replication rules. No clock, no network and no threads inside. This one is a maybe.

## What to keep in mind for the later phases

* Each needs a toolchain that isn't part of this project. Installing one is a decision of its own.
* Rattle targets x86-64 Linux only, so phase 4 runs on a separate Linux machine, not on a Mac.
* Blood is pre-alpha, so expect it to change under the project.
* Rattle is a research preview. Its authors list known holes, and part of its toolchain is
  trusted rather than proven. A core that passes its checker may be called "checked by Rattle, within
  those limits", never just "proven correct". These points come from reading about it and get
  checked at the source when phase 4 starts.
