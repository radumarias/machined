> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 3: the rule was unclear

* **Rule:** G4
* **Source:** [sim-decision-3](../sources/README.md#sim-decision-3)
* **What failed:** nothing. Every check passed on the first attempt. The author agent asked in its report.
* **The question:** a thread's data is synced, and then a later batch fails before that thread wakes up. Is it told `Ok` or `GroupError`? G4 said "no waiting `commit` returns `Ok`", so the agent mostly returns an error. But in a small window it can still return `Ok`, which is true and yet against the letter of the rule.

**First decision: the rule changes.** An `Ok` that G1 already earned *may* be returned.

**After the review: "may" became "must".** The reviewing agent showed that "may" leaves the answer to
chance: with two threads and a sink that fails at its third call, a thread was told `GroupError` for data that was
already safe in 72 of 102 interleavings. A caller that tries again after such an error writes its data twice.
Asking "is it durable?" before "did something fail?" makes that 0 of 102. The rule is now simpler, and it can be tested.

A `GroupError` says plainly what it means: the data may or may not be in the log.

**Kind of mistake:** the contract, and then the first decision about it. It came up because the author agent
was told to say what it was unsure about, and it was settled because another agent disagreed.
