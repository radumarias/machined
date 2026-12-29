# One feature, built three ways

After [the first comparison](../both-ways/README.md) there was a guess: for a small change with good tests around it, asking first and one independent review may be enough. So the same brief was built three times, and this time the guess was measured.

* **Plain:** an AI with the brief and its own tests.
* **Light:** the AI first asks what the brief leaves open. Then it builds with its own tests, and one other agent reviews the result with the brief beside it. No contract, no hidden tests, no rule links.
* **Full:** the whole method of this repo: a contract, a check for clashes, hidden tests, links, the limit on complexity, a review.

**The result: the light way was the best here.** It cost 2.7 times as much AI as plain and less than half of the full method. It is the only one of the three that didn't let the serious bug through. One feature is an example and no proof.

The feature is `backup`, a copy of a store for another disk. The brief is in [BRIEFS.md](BRIEFS.md).

## Measured

<!-- three-ways:start -->

| | Plain | Light | Full |
|---|---:|---:|---:|
| AI, at list price | $3.78 | $10.02 | $22.25 |
| AI time | 3.7 min | 11.5 min | 32.5 min |
| CI | 2 min, $0.01 | 4 min, $0.02 | 79 min, $0.47 |
| Changed lines, product and tests | 129 and 375 | 241 and 691 | 226 and 1005 |
| Most complex function | 13 | 11 | 10 |
| Final checks passed | 50 of 50 | 50 of 50 | 48 of 50 |
| Bugs that the blind attack found | 6 | 2 | 5 |
| Of these with data loss | 1 | 0 | 1 |
| Questions answered before the code | 0 | 10 | 27 |
| Changed because of its review | 0 | 3 | 2 |
| Pull request | [#49](https://github.com/radumarias/machined/pull/49) | [#51](https://github.com/radumarias/machined/pull/51) | [#54](https://github.com/radumarias/machined/pull/54) |

<!-- three-ways:end -->

* **How it was measured** is the same as [in the first comparison](../both-ways/README.md#measured): the same model, the same prices, the usage that the sessions reported. From start to end it took 9, 70 and 86 minutes, with the waiting for answers and for each other in it. So these don't compare.
* **The state that is compared** is the one that each way would have shipped: after its last review and, for the full one, after the simulated person's yes. The full one got better afterwards, see below. That isn't in the table.
* **Changed lines** leave out the 41 hidden tests of the full one, 1,662 lines more.
* **Not in the table:** the agent that played the person, and the one that led the comparison.

## The serious bug

The store can run on several nodes. A node says `ok` when a write is safe in its `raft` log. The store in the same folder gets the write a moment later, and nobody waits for the disk there. So the folder of a stopped node can hold a store that lacks writes, and a log that has them.

`backup` copies the store. In the plain and in the full build it said `ok 9` after ten writes, and `ok 0` after a power cut. The user had asked: "I must never take a half copy for a good one."

| | What happened |
|---|---|
| Plain | Nobody noticed |
| Light | The builder didn't notice either. **Its reviewer did,** in the one review it got. It had the brief and the program, killed three nodes right after their last `ok`, and counted. Now `backup` refuses and says what to do |
| Full | The agent that looks for clashes saw half of it before any code: after a power cut a node's store may lack writes. The person was asked and chose a sentence on the command's page. From then on it was settled. The hidden tests, the reviewer's two looks and the person's yes all followed the contract. **Nobody asked again whether the brief still held,** and that it happens without a power cut too was never said |
| The final checks | They didn't have it. All three builds pass every check about nodes. It took somebody who tried to break it |

It is the same lesson as in [the first comparison](../both-ways/README.md#what-got-through): a contract makes everybody agree, also about a mistake. The reviewer had since been told to compare the contract with the brief. It did, and it named two places where the contract promises less. This one it didn't name.

## What else got through

The blind attack was the same as before: one agent, the brief, and three programs named X, Y and Z, without comments in the source.

| | Plain | Light | Full |
|---|---|---|---|
| Data loss | the bug above | | the bug above |
| Stuck | a copy named `snapshot` or `raft` in another store's folder breaks that store | a node can't be backed up when most others are gone for good, and the message doesn't help | after a copy named `snapshot`, no other copy can go beside it |
| Small | a private store gets a copy that everybody can read. It doesn't always name what it left behind. A leftover can look like an empty store. Very long names | the copy is open to all if only the files of the store were private | a leftover can look like an empty store, and an empty folder may be replaced: the person knew both and had said yes. Very long names |

Two more are the same in all three and not counted: a node that was switched off can't know what it missed, and leftovers of a stopped `backup` stay until somebody deletes them.

**The final checks** were finished before the first build. The full build fails two of 50 as they were then. A write that a crash cut off can't be told from damage at the end of the log. The checks wanted a copy there, and the person of the full build had been asked and wanted a refusal. [The checks](checks/CHECKS.md) accept both now.

## What each way brought

* **Light: the questions.** Ten before the code, answered in one go. Its review led to three changes: the bug above, a private store whose copy anybody could read, and long names.
* **Full: more questions, and a record.** 27 points before the code. `backup` reads the copy back before it says `ok`, because the person was asked and wanted that. Its copy is always private. The review found a way in which a failed clean-up left a folder that looks like an empty store. Every rule has a test, and somebody said yes to it.
* **Plain** wrote its choices down after the code, and most of them were good.

## After the comparison

The attack ran before pull request 54 was merged. So the simulated person took their yes back, the rule was corrected ([E13](../../human/contracts/cli.md#e13)), and the fix went through the method again. What that cost isn't in the table.

## Why this may not hold elsewhere

* **One feature, one run each.** Whether a reviewer thinks of a node on that day is partly luck. A second run could come out the other way.
* **The start was unusually good,** as in the first comparison: the program came with tests that the full method had made.
* **The same kind of AI** built, reviewed, attacked, wrote the final checks and played the person.
* **Nobody was blind.** The names of the sessions said that this is a comparison. The plain and the light one were shown notes about the project. Both say that they didn't use them.
* **The full one had more to do.** Because its person had been asked, it also reads the copy back.
* **Who counts matters.** The AI that led the comparison decided what is one bug and what is serious.

## What follows for the method

* **For a small change, take the light way:** questions first, the agent's own tests, one review by another agent with the brief beside it.
* **The full method is for parts where a mistake is expensive** and where the rules have to outlive the people who made them. Here it didn't show that it stops more bugs in one feature.
* **In both, an attack that knows only the brief is worth its price.** It took eight minutes here and found what all 91 checks and hidden tests had missed. It is the one step that a contract can't mislead.

## Do it again

[plain-base.sh](plain-base.sh) makes the starting point of the plain and the light build. The hash of the final checks was in [issue 47](https://github.com/radumarias/machined/issues/47) before the first build, for the version before the change that [CHECKS.md](checks/CHECKS.md) describes.
