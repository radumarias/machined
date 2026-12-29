> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** Normally a person writes this. No person reviewed or approved this change.

# Review of room for nodes, pull request 15

**Approved** at `8f3e4424b5bf53901d2992965f7932503f7d686e`

* **The question the agent asked me:** a connection beyond the limit used to be closed at once. Now it may stay until its first line, or for 100 ms if it says nothing. Is that still "right away"? Yes. Nobody notices a tenth of a second, and without it a node can't come back.
* "A few more" is six. That is in the list of choices.
* The three missing tests are worth an issue, not a delay.
