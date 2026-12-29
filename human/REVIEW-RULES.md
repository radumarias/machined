> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person sets these rules. No person wrote or approved them.
> The numbers are starting points, not measured truths.

# When a person has to look

Tests can tell that code is right. They can't tell whether it is good to live with, or
whether the rule itself is right. People's time is short, so it goes where it counts.

Every pull request is first reviewed by an AI agent that did not write it. The agent
rates two things and writes down why:

* **Risk:** how likely is it that this change breaks something? Size, concurrency, `unsafe`, new dependencies, code that has broken before.
* **Criticality:** how bad is it if it does? Anything that touches durable data, recovery, replication or security is critical.

| What the pull request is | Who reviews it |
|---|---|
| Low risk, not critical | The agent alone |
| Risky **or** critical | The agent, then one person |
| **3 or more failed attempts**, while the code was written or in the checks | One person, whatever the rating |
| Changes a decision, an invariant or a hidden test, loosens any test, or changes a contract without an accepted page in [changes](changes/) | One person, always |
| Accepts a slowdown over the limit, or declares a difference from the previous version | One person, always |
| Changes a check, a limit or an exception | One person, always |
| Extreme: a mistake could not be undone, for many users at once | Two people. An option; this sample doesn't use it |

**A failed attempt** is one round of "the agent said it was done, and a check failed".
The number goes in the pull request. **Medium counts as risky.** Many attempts on one rule often mean that the rule is
unclear, so the full review starts with the contract and not with the code.

**A yes to a contract is one yes.** It covers the contract, not the code that comes from it. If that code is low in both ratings, the agent merges it alone.

Some files can never be rated low, however small the change: [always-risky.json](always-risky.json). `scripts/review-gate.py` reads that list and keeps a
pull request red until the right people have looked.

Two things move the rating:

* Can the change be undone by switching off a flag? That lowers the risk.
* Does it change the bytes on disk? That raises it, because a flag can't undo data already written.

When a bug is found, the fix isn't done until somebody has looked for the same mistake in the other files
(from [decision 7](decisions/0007-the-same-mistake-in-the-store.md)).
