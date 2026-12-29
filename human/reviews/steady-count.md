> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** No person looked at this change. The answer comes from an agent that played the person and read the reviewer's summary, no code.

# May the test of the connection limit count each connection once?

**What there was to decide:** the test that guards the limit on connections was red now and then, because it counted some connections twice. It now counts each one once, and the limit in the test stays 72. The reviewer found nothing that must be fixed, and named an older gap: a node that is only a few connections over the limit isn't noticed every time.

**Approved** at `2dcd5d81f30845d25edf98545d2b1d8e952fa293`

In the person's words: "Yes, it may go in: the cause was shown and not guessed, as issue 58 asked, and the allowed number wasn't raised to make the test green. The gap was there before, so it doesn't hold this up, but write it down as an open point, so that nobody believes this test catches a node that is only a few over. I looked again because the timeline changed after my first yes: it only says now who looked and that the gap is issue 60, as I asked, so my yes stands."
