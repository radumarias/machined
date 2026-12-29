> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 7: the same mistake, in the store

* **Rules:** S4, S6, S7
* **Source:** [sim-decision-7](../sources/README.md#sim-decision-7)
* **What failed:** `s6_a_sync_after_a_restart_trusts_a_note_that_is_not_on_the_disk`, written by the attacking agent.
* **The case:** the note of what is synced was written but never synced itself, and then the process restarted. The store found the note in memory and trusted it.

**Decision: the code is wrong.** A `sync` that returns `Ok` promises S6 as well as S4, so the note has to be durable first.

**What it shows:** decision 5 fixed this kind of mistake in one file, and nobody asked where else it could be. A bug
found once is a question for the whole code. The review rules now say so.

**Kind of mistake:** the code. It got past the tests, the simulator and one review.
