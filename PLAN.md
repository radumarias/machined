# Plan

**Built** means it ran here and its results are recorded. **In progress** means some of it is in the repo.

| Phase | What | State |
|---|---|---|
| 1. Contracts | Rules with IDs and versions, readable without Rust, the promise of the hidden tests | Built |
| 2. Tests first | Unit, integration and end-to-end tests with real processes, properties, fuzzing, comparison with a reference, simulated crashes and networks, thread interleavings, Miri, a TLA+ model | Built. The model's largest run didn't finish, and of three Kani proofs one went through |
| 3. The rewrite | Agents write the store, group commit, replication and the nodes from the contracts | Built, [#1](https://github.com/radumarias/machined/pull/1) to [#4](https://github.com/radumarias/machined/pull/4) |
| 4. The attack | An agent that didn't write the code tries to break it | Built. It found four ways to break three rules |
| 5. Checks for every pull request | CI, comparison with `main` in answers, files and cost, a limit on complexity, links from rules to code and tests, a gate for reviews | Built |
| 6. The method in writing | [AGENTS.md](AGENTS.md), five skills, [the tutorial](docs/TUTORIAL.md) | Built. Not tested yet with Codex or with a coordinator in the desktop app |
| 7. Releases | Flags, and [a simulated release that goes wrong](docs/RELEASE.md) | Built. The first flag's behavior is the only one now, and the flag is gone, [#18](https://github.com/radumarias/machined/issues/18) |
| 8. Test the tests | Mutation testing, planted bugs against every technique, tests for what got through | Built |
| 9. Every path of a review | One merged with no human ([#19](https://github.com/radumarias/machined/pull/19)), one critical ([#15](https://github.com/radumarias/machined/pull/15)), and four staged ones that were stopped: [too slow](https://github.com/radumarias/machined/pull/37), [a weakened rule](https://github.com/radumarias/machined/pull/38), [a rule without a test](https://github.com/radumarias/machined/pull/39), [three failed attempts](https://github.com/radumarias/machined/pull/40). And a pure speed-up that also takes a settled flag away, [#44](https://github.com/radumarias/machined/pull/44) | Built |
| 10. Is it worth it? | [Three features, each built twice](experiments/both-ways/README.md): by an AI with its own tests, and with the method. Bugs, tokens, time and CI are measured | Done. On these three it cost 5.5 times as much AI and did not let fewer bugs through |
| 10b. A lighter way | [One small feature, built three ways](experiments/three-ways/README.md): plain, light and with the whole method | Done. The light way cost less than half of the full one, and was the only one without the serious bug |
| 10c. Four ways | [A small program built from nothing four times](experiments/four-ways/README.md): plain, light, light with lasting tests and with the whole method, then ten changes each | Done. Light with lasting tests had the fewest weak spots. The whole method cost the most and had about as many as light |
| 11. The story | [Timeline](TIMELINE.md), [results](docs/RESULTS.md) and [an interactive page](docs/index.html) from one set of data | In progress |
| 12. A template | A repo with only the method, a guide for projects that exist already, and a trial on a small real one | Planned. The comparisons are done |
| 13. Blood | An AI rewrite of the store in [Blood](https://blood-lang.org), compared with the Rust version | Planned |
| 14. Lean, through Aeneas | Translate the critical Rust parts to Lean and prove properties of the code that already exists | Planned |
| 15. Rattle | Rewrite only the critical core in [Rattle](https://github.com/anthropics/rattle), check it with Rattle's own checker, compare it with the Rust version | Planned, on a separate x86-64 Linux machine |

## The critical core

Phases 14 and 15 only pay off on a small core, so it is kept small and apart:

* `codec`: the log's encoding and its checksum. Plain functions from bytes to values, no I/O.
* `raft`: the replication rules. No clock, no network and no threads inside. This one is a maybe.

## What to keep in mind

* Phases 13 to 15 each need a toolchain that isn't part of this project. Installing one is a decision of its own.
* Blood is pre-alpha, so expect it to change under the project.
* Rattle is a research preview. Its authors list known holes, and part of its toolchain is trusted rather than proven. A core that passes its checker may be called "checked by Rattle, within those limits", never just "proven correct".
  These points come from reading about it and get checked at the source when phase 15 starts.
* CI minutes on a private repository are limited, so long fuzzing, mutation testing and model checking stay commands to run by hand.
