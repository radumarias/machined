> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 8: a node needs limits, and the contract has to name them

* **Rules:** N3, N4
* **Source:** [sim-decision-8](../sources/README.md#sim-decision-8)
* **What failed:** three tests of the attacking agent, and four findings of the reviewing agent.

The contract said "keeps working" without saying under what load, on what network or among whom. The code can't be right
about a question that nobody asked. **Decision: the contract gets a rule N5 and an "out of scope" list, and the code has to follow.**

| Question | Answer |
|---|---|
| How many connections? | At most 64 at once. More are closed right away. A connection that sends no complete line for 10 seconds is closed too, unless it is a node's |
| What if the majority is away for long? | A leader keeps at most 1 MiB or 1,024 entries that aren't committed. Beyond that it answers `retry` at once and adds nothing |
| How slow may the network be? | A round trip of up to 10 ms. Slower links are out of scope |
| Who may connect? | Only nodes and clients that are trusted. Somebody who forges messages between nodes is out of scope, so the port must not be open to the world |
| Two lists of addresses that differ? | The node says so on stderr |
| A folder that already holds a plain store? | It is refused, and nothing in it changes |

**Rejected:** a password between nodes, and tuning for slow links. Both are real features. This sample doesn't need them.

**Kind of mistake:** the contract left these questions open.
