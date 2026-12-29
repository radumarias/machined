> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** Normally a person writes this. No person reviewed or approved this change.

# Review of flags, pull request 16

**Approved** at `f0a8c573fbc37dcd10d7f32ac84677d5420272c8`

* **The question the agent asked me:** may this go in, switched off everywhere? Yes. Switched on, a lost message can hold a node up for a twentieth of a second, no write is lost, and one line undoes it. That is what flags are for.
* The agent took the one line out that connects the flag with the replication, and all tests stayed green, the 23 hidden ones too. The new test plays the other nodes and sees it. I wouldn't have thought of that question.
* A restarted node that can't keep up while the old way is on, as the agent measured, gets its own issue. The new way seems to cure it.
