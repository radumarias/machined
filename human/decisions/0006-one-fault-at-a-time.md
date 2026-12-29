> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 6: the rule promised too much

* **Rule:** S6
* **Source:** [sim-decision-6](../sources/README.md#sim-decision-6)
* **What failed:** no check. The reviewing agent damaged two files at once, the log and the note of how much of it is synced, and synced writes vanished without an error.

**Decision: the rule changes.** It now promises this for damage in one place only. Two files damaged at the
same time is a much rarer case, and each further guard file could be damaged as well. If this store held real data,
copies on other nodes would be the answer to that, not a third file.

Rejected: keeping "any damage" in the text and knowing that it isn't true.

**Kind of mistake:** the contract said more than anyone could keep.
