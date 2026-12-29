> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** No person looked at this change. The answer comes from an agent that played the person and read the pull request, its issue and the reviewer's summary, no code.

# The person's yes stays away from the session that writes the code

**What there was to decide:** accepted rules on `main` can no longer be quietly rewritten or removed, and the agent that writes the code may not record the person's yes. Two gaps stay: rules that aren't on `main` yet, and an old version put back in place of a newer one.

**Approved** at `de6af138a05a79851e78ae32dc9e4f5467c0fa18`d438ea91adba75f06063f69e1f34bca65880c061`

In the person's words: "Yes. It closes the hole that really happened, and waiting for a perfect check would leave that open. Open one issue that names both gaps. Until it's solved, the reviewer compares every change to my contracts with main by hand, and writes down that they did. If a rule was swapped back, or a new one changed after my yes, stop and ask me."

Asked again after `main` was merged in, with one conflicting line in the list of checks: "Yes, still yes. Only main was merged in, my contracts are the same, and the checks pass. Keep comparing every contract change with main by hand until issue 35 is closed. If anything else changes before the merge, ask me again."
