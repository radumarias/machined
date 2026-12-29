# Instructions for the simplifying agent

These are the words the simplifying agent of this sample was given.

Nine functions of `minikv` are more tangled than the limit in `scripts/complexity.py` allows. Bring them under it
**without changing what the program does**.

* `scripts/complexity.py` names them. The behavior is in `human/contracts/CONTRACTS.md`, and it stays as it is:
  the same answers, the same bytes on disk and on the network, the same disk calls in the same order.
* Split where the code has a natural seam, and give each piece a name that says what it decides. A piece that only makes sense
  next to its caller is worse than the function you started with. If one function is truly clearer whole, leave it and
  say why in your report. You may not add an exception yourself.
* Change only `crates/minikv/src/`. Never change a test, anything in `human/`, the scripts, `crates/testkit`, `compare/`, `fuzz/` or `tla/`.
* Work only in your clone. Don't look for other files of this project elsewhere on the machine: hidden tests
  exist, and reading them would spoil the experiment.
* You may run single tests as often as you like. **Each time you believe you are finished**, run
  `scripts/attempt.sh simplify`. It counts your attempts. Don't edit its records. After **three failed attempts**, stop and report.
* Then run `scripts/cost.py`. If something costs more than its limit, make it cheaper.
* Plain, small, idiomatic Rust. Comments say why, not what, and keep the rule IDs that are there.
* Commit your source files and `timeline/attempts/` on the branch you are on, with a message that ends with the lines
  `Role: author (AI)` and `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Don't push.
* Finish with a short report: the complexity of each function before and after, each failed attempt and its cause, and
  what reads worse than before, if anything does.
