> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 1: the test was wrong, not the code

* **Rules:** S3, S6
* **Source:** [sim-decision-1](../sources/README.md#sim-decision-1)
* **What failed:** `s3_s5_a_cut_log_is_a_whole_number_of_writes`. Smallest case: one synced write, log cut to 0 bytes. The test expected an empty store. The store said `Corrupt`.
* **What the author agent said:** S6 forbids losing synced writes silently, and a crash can't remove synced bytes. So this cut is damage. It changed nothing and asked.

**Decision: the agent is right and the test contradicts the contract.** Two tests from the same
contract disagreed: this one wanted a cut log to open, and the S6 one wanted any damage reported.
Nobody noticed while writing them, because each looked fine alone.

| Option | Why (not) |
|---|---|
| **Fix the test** | Chosen. Cut only bytes that were never synced, and add a second test: a cut among synced bytes must be reported |
| Loosen S6 for the end of the log | Many real stores do this. It is cheaper by one disk sync per durable write, but a damaged last write would vanish without a word |
| Let a short log open | Turns the test green by losing acknowledged data |

**The price:** the store needs a second small file and a second sync for each durable write. The first
write after each `open` needs four, as the reviewing agent measured. That is a real cost, and it was chosen here with open eyes. If the benchmark phase shows it hurts, this is
the decision to come back to.

**Kind of mistake:** the test, written by an AI from the contract. The code was right.
