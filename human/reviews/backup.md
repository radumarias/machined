> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.** No person looked at this change. The answer comes from an agent that played the person and read the reviewer's summary and record, the rules E11 and E13 and the decisions after the attack, no code.

# May `backup` go in after the attack?

**What there was to decide:** the person had said yes at c0f3bfa, and took it back when an attack found that the copy of a stopped node could miss confirmed writes and still say `ok`. Now `backup` makes no copy if the node's log goes on after the store, and says what to do. A copy called `snapshot` no longer blocks others. The reviewer found nothing that must be fixed, and says that its first two looks had missed what the attack found. It asks two small questions for later.

**Approved** at `78bfa03fab0c3b6907470129d1aba52648542090`

In the person's words: "Yes, it may go in now. I said yes at c0f3bfa and took it back after the attack, until both points were fixed and somebody who didn't build the fix had looked at it. Both have happened. That the same reviewer missed it twice bothers me. What convinces me this time is that it didn't stop at reading: it killed real nodes while somebody wrote, and no copy that said `ok` missed a confirmed write. If the code changes before the merge, look again."

The two answers, for a small change of their own that doesn't hold this one up:

1. **A half-written entry at the end of the node's log:** "Keep the `ok`, and write it into E13. This node never confirmed that entry and never had the whole of it, so it belongs to what a node can't know it missed, and I accepted that limit. If the others are gone for good, a refusal would help nobody."
2. **A store with more writes than the log:** "Refuse. The node itself wouldn't start there, so something is mixed up or lost, and then I don't want to read `ok`. Say that the log doesn't fit the store, and that `scan` still shows what the store has. Put it into E13 too."
