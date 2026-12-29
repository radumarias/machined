> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 2: the simulator was wrong, not the code

* **Rules:** R3, and the simulator's own demand that a healthy cluster must work again
* **Source:** [sim-decision-2](../sources/README.md#sim-decision-2)
* **What failed:** `clusters_keep_what_they_committed`, seed 9: "a healthy cluster did not commit entry 15 on every node". The author agent counted 62 such seeds in 3,000.
* **What happened:** after the trouble stops, the simulator asks a node to campaign and then expects it to lead. A node that still leads an *old* term ignores `campaign`, as the contract says. The simulator saw "leader", gave it a write, and gave up when the others, in a newer term, refused it.

**Decision: the code follows the contract. The simulator gave up too early.** It now lets the
node send one heartbeat first. A real old leader does that too, and it learns from the answers that it is
no longer in charge.

Rejected: letting `campaign` send heartbeats on a leader. That would change the contract to please a test.

**Kind of mistake:** the test harness, written by an AI. The code was right.

**What to learn from it:** a simulator is code too. A false alarm like this one looks exactly like a
bug, and an agent told to "make it green" could have bent the code around it.
