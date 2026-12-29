> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person decides this. No person made or approved this decision.

# Decision 10: a hidden test was wrong

* **Rule:** R5
* **Source:** [sim-decision-10](../sources/README.md#sim-decision-10)
* **What failed:** `a6_an_old_entry_on_a_majority_is_not_yet_committed`, one of the nine hidden tests, when they were opened.
* **What happened:** the test asks a node to lead while that node still believes that it leads an older term. So nothing happens, and the test looks for an entry that was never sent.

**Decision: the test is wrong.** It is the mistake of decision 2 again. The same AI wrote the simulator and this test, and
it had the same wrong picture both times.

**What the hidden tests were worth here:** they found nothing in the code. They also missed two real bugs, the ones
of decisions 5 and 7. In this run the attack and the review were worth more. That is one run, not a rule.

**How this sample differs from the method:** the method wants a separate agent to write the hidden tests from a person's
examples in plain words. These nine were written before that was settled, by the same AI that wrote the contracts.
