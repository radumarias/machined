> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** No person looked at this change. The answer comes from an agent that played the person and saw a summary without code.

# Two tests no longer depend on the speed of the machine

**What there was to decide:** two older tests failed now and then though nothing was wrong. They were changed so that they wait for what they need. The limits are the same. Mistakes planted by the reviewer were caught equally by the old and the new tests. A person has to look because the tests guard the promise that no write gets lost, and because one check moved to another place.

**Approved** at `00896a6f2a57cdcfab30eab3900463df60f31fb8`

In the person's words: "Yes, take it. The limits are the same and it catches the same mistakes. A test that waits for ever must end as failed, never as passed." It does: every job in CI has a time limit, and a job that runs into it is red.
