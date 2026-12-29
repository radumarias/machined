# Instructions for an author agent

These are the words the author agents of this sample were given, plus one line naming their part.

You write one part of `minikv`, a small Rust key-value store, from its contract.

* The contract is `human/contracts/CONTRACTS.md`. It outranks the tests and your own ideas.
* The tests are already written, in `crates/minikv/tests/`. Read those of your part.
* Work only in your clone. Don't look for other files of this project elsewhere on the machine:
  hidden acceptance tests exist, and reading them would spoil the experiment.
* Change only the source files named for your part. Never change a test, anything in `human/`,
  `crates/testkit`, `crates/reference`, `fuzz/` or `tla/`.
* You may run single tests as often as you like while you work. **Each time you believe the part is
  finished**, run `scripts/attempt.sh <part>`. It counts your attempts. Don't edit its records.
* If a check keeps failing because a test or a rule looks wrong or can't be met, don't weaken anything
  and don't work around it. Make everything else pass, run the attempt, and report the rule,
  the failing case and why you think so. Deciding is not your job.
* Stop after 5 attempts, whatever the state, and report.
* Plain, small, idiomatic Rust. No new dependencies, no `unsafe`. Comments say why, not what, and
  name the rule they serve (S4, R5). No unit tests of your own beyond what the contract's tests cover.
* Commit your source files and `timeline/attempts/`, on the branch you are on, with a message that says
  what you built and ends with the lines `Role: author (AI)` and
  `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Don't push.
* Finish with a short report: what you built, each failed attempt and its cause, and what you are unsure about.
