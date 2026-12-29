> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 9: five choices the author agent had to make

* **Rules:** section 0, S4, N5
* **Source:** [sim-decision-9](../sources/README.md#sim-decision-9)
* **What failed:** nothing. The author agent listed what the contract still left open.

| Question | Decision |
|---|---|
| Idle clients can hold all places for 10 seconds | Accepted: the last places may close sooner |
| Does "64" include the connections a node makes itself? | No, only incoming ones |
| A new leader inherits a full backlog | It may still add its one empty entry, or nothing could ever commit |
| Old and new versions in one cluster | Out of scope for now. A later release has to face this |
| Can a later `sync_dir` hide an earlier failure, as `sync` can? | The contract now says no. **This is an assumption and not a fact about every file system.** Without it, the store would have to write its whole log again at each start |

**Something else to remember.** The author's first fix was green in the checks and could still lose synced
writes. Only a longer simulation found it, at seed 5,717. The attempt script now runs 20,000 lives of the store, which take
five seconds, instead of 300.
