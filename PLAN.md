# Plan

States: **built** means it ran here and its results are recorded. **In progress** means some of it is in the repo.

| Phase | What | State |
|---|---|---|
| 1. Contracts | Rules with IDs, review rules, the promise of the hidden tests | Built |
| 2. Tests first | Unit, integration and end-to-end tests, properties, fuzzing, comparison with the reference, simulated crashes and networks, thread interleavings, Kani proofs, a TLA+ model | In progress: the store's tests are written and fail as they should; the tests with real node processes are next |
| 3. The rewrite | Agents write the store, group commit and replication from the contracts | Planned |
| 4. The attack | An agent that didn't write the code tries to break it | Planned |
| 5. Pull requests | Review by risk: one low-risk, one critical, one escalated after repeated failures, one that tries to weaken a rule | Planned |
| 6. Benchmarks | Each pull request against its base; one that is right but slow gets caught | Planned |
| 7. CI and releases | Short GitHub Actions runs, flags, a simulated release that goes wrong and is switched off, one flag cleaned up | Planned |
| 8. Test the tests | Mutation testing, and planted bugs against every technique | Planned |
| 9. The story | Timeline, results table, article notes and an interactive page, all from one data file | Planned; the data is collected as the phases run |
| 10. Blood | An AI rewrite of the store in [Blood](https://blood-lang.org), compared with the Rust version | Planned, after the Rust version works |
| 11. Lean, through Aeneas | Translate the critical Rust parts to Lean and prove properties of the code that already exists | Planned |
| 12. Rattle | Rewrite only the critical core in [Rattle](https://github.com/anthropics/rattle), check it with Rattle's own checker, compare it with the Rust version | Planned, on a separate x86-64 Linux machine |

## The critical core

Phases 11 and 12 only pay off on a small core, so it is kept small and apart:

* `codec`: the log's encoding and its checksum. Plain functions from bytes to values, no I/O.
* `raft`: the replication rules. No clock, no network and no threads inside. This one is a maybe.

## What to keep in mind

* Phases 10 to 12 each need a toolchain that isn't part of this project. Installing one is a decision of its own.
* Blood is pre-alpha, so expect it to change under the project.
* Rattle is a research preview. Its authors list known holes, and part of its toolchain is
  trusted rather than proven. A core that passes its checker may be called "checked by Rattle, within
  those limits", never just "proven correct". These points come from reading about it and get
  checked at the source when phase 12 starts.
* CI minutes on a private repository are limited, so long fuzzing, mutation testing and model checking stay commands to run by hand.
