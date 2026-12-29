> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 4: the contract contradicted itself

* **Rules:** sections 5 and 6
* **Source:** [sim-decision-4](../sources/README.md#sim-decision-4)
* **What failed:** all four end-to-end tests with real nodes. No node ever started.
* **Why:** section 6 said `minikv node <dir> <id> ...`. Section 5 puts the folder first for every other command, and the test did the same. The author agent followed section 6, saw the clash, and did not accept both forms, "because that would hide the contradiction".

**Decision: the contract is wrong.** The folder comes first everywhere: `minikv <dir> node <id> ...`. The test stays, and one
line of the code changes.

Two choices of the author agent become part of the contract, because users would trip over them: `retry` doesn't
mean "it didn't happen", and a node's folder refuses direct writes.

**Kind of mistake:** the contract. A check of a new section against the older ones, before any code, would
have found it. That check is now part of the method.
