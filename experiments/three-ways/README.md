# One feature, built three ways

After [the first comparison](../both-ways/README.md) there was a guess: for a small change with good tests around it, asking first and one independent review may be enough. So the same brief was built three times, and this time the guess was measured.

* **Plain:** an AI with the brief and its own tests.
* **Light:** the AI first asks what the brief leaves open. Then it builds with its own tests, and one other agent reviews the result with the brief beside it, and once more after the corrections. No contract, no hidden tests, no rule links.
* **Full:** the whole method of this repo: a contract, a check for clashes, hidden tests, links, the limit on complexity, a review.

**The result: the light way was the best here.** It cost 2.7 times as much AI as plain and less than half of the full method. It is the only one of the three that didn't let the serious bug through. One feature is an example and no proof, and what stopped the bug was one reviewer who tried the right thing.

The feature is `backup`, a copy of a store for another disk. The brief is in [BRIEFS.md](BRIEFS.md).

## Measured

<!-- three-ways:start -->

| | Plain | Light | Full |
|---|---:|---:|---:|
| Model and effort | the same, high | the same, high | the same, high |
| AI, at list price | $3.78 | $10.02 | $22.25 |
| AI time | 3.7 min | 11.5 min | 32.5 min |
| CI | 2 min, $0.01 | 4 min, $0.02 | 79 min, $0.47 |
| Changed lines, product and tests | 129 and 375 | 241 and 691 | 226 and 1005 |
| Most complex function | 13 | 11 | 10 |
| Final checks passed | 50 of 50 | 50 of 50 | 48 of 50 |
| Bugs that the blind attack found | 7 | 3 | 6 |
| Of these with data loss | 1 | 0 | 1 |
| Questions answered before the code | 0 | 10 | 27 |
| Changed because of its review | 0 | 3 | 2 |
| Pull request | [#49](https://github.com/radumarias/machined/pull/49) | [#51](https://github.com/radumarias/machined/pull/51) | [#54](https://github.com/radumarias/machined/pull/54) |

<!-- three-ways:end -->

* **48 of 50:** the full build refuses in one case where the checks wanted a copy, because its person had asked for that. It isn't counted as a bug, [see below](#what-else-got-through).
* **How it was measured** is the same as [in the first comparison](../both-ways/README.md#measured): the same model, the same prices, the usage that the sessions reported. From start to end it took 9, 70 and 86 minutes, with the waiting for answers and for each other in it. So these don't compare.
* **The state that is compared** is the one that each way would have shipped: after its last review and, for the full one, after the simulated person's yes. The full one got better afterwards, see below. That isn't in the table.
* **Changed lines** leave out the 41 hidden tests of the full one, 1,662 lines more.
* **Not in the table:** the agent that played the person, the attacker (239,445 tokens, eight minutes for all three), and the agent that led the comparison.

## The serious bug

The store can run on several nodes. A node says `ok` when a write is safe in its `raft` log. The store in the same folder gets the write a moment later, and nobody waits for the disk there. So the folder of a stopped node can hold a store that lacks writes, and a log that has them.

`backup` copies the store. In the plain and in the full build it said `ok 9` after ten writes, and `ok 0` after a power cut, played by emptying the store's own log. The user had asked: "I must never take a half copy for a good one."

| | What happened |
|---|---|
| Plain | Nobody noticed |
| Light | The builder didn't notice either. **Its reviewer did,** at the first look. It had the brief and the program, killed three nodes right after their last `ok`, and counted. Now `backup` refuses and says what to do |
| Full | The agent that looks for clashes saw half of it before any code: after a power cut a node's store may lack writes. The person was asked and chose a sentence on the command's page. From then on it was settled. The hidden tests, the reviewer's two looks and the person's yes all followed the contract. **Nobody asked again whether the brief still held,** and that it happens without a power cut too was never said. Its reviewer had seen that a node's store can be behind its log and took the sentence on the page as enough ([its record](../../timeline/reviews/backup.json)) |
| The final checks | They didn't have it. All three builds pass every check about nodes. It took somebody who tried to break it |

It is the same lesson as in [the first comparison](../both-ways/README.md#what-got-through): a contract makes everybody agree, also about a mistake. The reviewer had since been told to compare the contract with the brief. It did, and it named two places where the contract promises less. This one it didn't name.

The light review had posted the bug 18 minutes before the full build was finished. The full side was not told, so that the comparison stays fair.

## What else got through

The blind attack was done as before: one agent, the brief, and three programs named X, Y and Z, without comments in the source. The counting is the same too: a bug that several builds have counts for each, also if the person knew it.

| | Plain | Light | Full |
|---|---|---|---|
| Data loss | the bug above | | the bug above |
| Stuck | a copy named `snapshot` or `raft` in another store's folder breaks that store | a node can't be backed up when most others are gone for good, and the message doesn't help. Its reviewer had named that too and found the refusal right | after a copy named `snapshot`, no other copy can go beside it |
| Small | a private store gets a copy that everybody can read. It doesn't always name what it left behind. A leftover can look like an empty store. Very long names | the copy is open to all if only the files of the store were private | a leftover can look like an empty store, and an empty folder may be replaced: the person knew both and had said yes. The other two look once more just before that moment, so there it is nearly impossible. Very long names |

One small thing is in all three: what a stopped `backup` left behind stays there, and the next one doesn't mention it. Not counted for anybody: a node that was switched off while others went on can't know what it missed. No program could.

**The final checks** were finished before the first build. The full build fails two of 50 as they were then. A write that a crash cut off can't be told from damage at the end of the log. The checks wanted a copy there, and the person of the full build had been asked and wanted a refusal. [The checks](checks/CHECKS.md) accept both now.

## What each way brought

* **Light: the questions.** Ten before the code, answered in one go. Its review led to three changes: the bug above, a private store whose copy anybody could read, and long names.
* **Full: more questions, and a record.** 27 points before the code. `backup` reads the copy back before it says `ok`, because the person was asked and wanted that. Its copy is always private. The review led to two changes: a failed clean-up could leave a folder that looks like an empty store, and a call inside the program answered "fine" where there is no store, which no user sees. Every rule has a test, and somebody said yes to it.
* **Plain** wrote its choices down after the code, and most of them were good.

## After the comparison

The attack ran before pull request 54 was merged. So the simulated person took their yes back, the rule was corrected ([E13](../../human/contracts/cli.md#e13)), and the fix went through the method again: six more hidden tests, a third look, a new yes. The person also decided two smaller points for later. What all that cost isn't in the table.

## Why this may not hold elsewhere

* **One feature, one run each.** Whether a reviewer thinks of a node on that day is partly luck. A second run could come out the other way.
* **The start was unusually good,** as in the first comparison: the program came with tests that the full method had made.
* **One and the same model** built and reviewed, at high effort. For the attacker and part of the played person neither the model nor the effort is recorded.
* **Nobody was blind.** The names of the sessions said that this is a comparison. The plain and the light one were shown notes about the project. Both say that they didn't use them.
* **The full one had more to do.** Because its person had been asked, it also reads the copy back.
* **Who counts matters.** The AI that led the comparison decided what is one bug and what is serious.

## What follows for the method

* **For a small change, take the light way.** This rests on one feature. It means questions first, the agent's own tests, one review by another agent with the brief beside it.
* **The full method is for parts where a mistake is expensive** and where the rules have to outlive the people who made them. Here it didn't show that it stops more bugs in one feature.
* **Somebody has to try to break it with only the brief in hand.** In the light way that was the reviewer. The full method had its attack only at the end, and only because of this comparison: it took eight minutes and found what 91 checks and hidden tests had missed. For the light build it brought one new small point.

## Do it again

[plain-base.sh](plain-base.sh) makes the starting point of the plain and the light build. The hash of the final checks was in [issue 47](https://github.com/radumarias/machined/issues/47) before the first build, for the version before the change that [CHECKS.md](checks/CHECKS.md) describes.
