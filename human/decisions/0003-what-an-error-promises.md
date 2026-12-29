> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 3: the rule was unclear

* **Rule:** G4
* **What failed:** nothing. Every check passed on the first attempt. The author agent asked in its report.
* **The question:** a thread's data is synced, and then a later batch fails before that thread wakes up. Is it told `Ok` or `GroupError`? G4 said "no waiting `commit` returns `Ok`", so the agent mostly returns an error. But in a small window it can still return `Ok`, which is true and yet against the letter of the rule.

**Decision: the rule changes.** An `Ok` that G1 already earned may be returned. A `GroupError` now says plainly
what it means: the data may or may not be in the log.

**Kind of mistake:** the contract. No test would have found this one. It came up because the agent
was told to say what it was unsure about.
