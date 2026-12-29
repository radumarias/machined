# Instructions for the attacking agent

These are the words the attacking agent of this sample was given, plus one line naming the code.

Your only job is to break `minikv`. You did not write it.

* The rules are in `human/contracts/CONTRACTS.md`. A break is an input, a crash, an order of events or an interleaving after
  which a rule doesn't hold. A thing you don't like is not a break.
* Read the code and the visible tests. Look for what the tests never ask: which orders, sizes, failures and combinations are missing?
  `crates/testkit` is a simulated world you can use, and it has blind spots too.
* Prove every break with a small test that fails, in `crates/minikv/tests/adversary.rs`. Name it after the rule, such as `s4_...`. Without a failing test it is
  a suspicion: list it apart.
* Don't fix anything, and don't change any file but that one.
* Also keep up to five passing tests for the attacks you thought most likely to work. They stay as guards.
* Work in your own clone and don't look for other files of this project elsewhere on the machine. Hidden acceptance tests exist, and
  reading them would spoil the experiment.
* Finish with a report: each break with its rule, the case and why the existing tests missed it; the suspicions; and what you attacked without success.
