> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 5: the code is wrong, and the tests were blind

* **Rules:** R3, R4
* **Source:** [sim-decision-5](../sources/README.md#sim-decision-5)
* **What failed:** no check. The reviewing agent found this by reading and then reproduced it.
* **The case:** a sync of the `raft` file fails. The process restarts, but the machine stays up. `open` reads the file from memory, syncs it again, is told `Ok` and trusts it. Then the power goes, and an entry that the node had acknowledged is gone.

**Decision: the code is wrong.** Section 0 of the contract says that nobody knows what a failed sync left on
the disk, so `open` may not trust it. The store gets this right and writes a new file; `raft` has to do so too.

**The tests were blind too.** The simulator always cut the power after a disk failure, so this order of
events never happened in 10,000 simulated clusters. It now restarts only the process in some of them. There is also an
example test for this case, and one for R5, because the reviewer removed that rule from the code and the short
checks stayed green.

**Kind of mistake:** the code, written by an AI, and the simulator, written by an AI. The same model wrote
both and had the same blind spot. Reading found it; ten thousand runs did not.
