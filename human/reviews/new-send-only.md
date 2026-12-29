> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** No person looked at this change. The answer comes from an agent that played the person and read the reviewer's record, no code.

# Is the older program good enough as the only way back?

**What there was to decide:** nodes send each write once instead of up to 257 times. Swapping old and new programs under load lost none of 298,056 writes. There is no off switch any more. Is putting the older program back on every node good enough as the only way back?

**Approved** at `1a7a1679353592e7529666aa496b81512f283120`

In the person's words: "Yes, once that check is really green, not by going around it. The older program is good enough as the way back, because you tried that direction too and lost nothing. If the program on main changes before the merge, try the swap again first."

The check is green since [the guards](https://github.com/radumarias/machined/pull/41) are on `main`, and the program on `main` hasn't changed.
