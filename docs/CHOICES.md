# Choices the agents made

What a contract left open and an agent decided on its own, with the reason. A person can overrule each of them.

| Where | Choice | Reason |
|---|---|---|
| [N5](../human/contracts/node.md#n5), issue 12 | "A few more" is up to 6 connections beyond the limit, that haven't said yet who they are. 3 may stay, for 100 ms at most, and the other 3 are on their way out | Whether a connection is a node's shows only in its first line, and that arrives at once |
| [N5](../human/contracts/node.md#n5), issue 12 | A client beyond the limit is closed at its first line, without an answer, or after 100 ms if it says nothing | The same. This is what "right away" means here |
| [N5](../human/contracts/node.md#n5), issue 12 | When the 3 are taken, the oldest has to go and not the newest | Otherwise connections that say nothing and keep coming kept a node out for over 5 seconds |
| [R8](../human/contracts/raft.md#r8), change 7 | A leader sends everything unconfirmed again at the first refusal, and ignores further ones until something new is confirmed | One lost entry makes every later one be refused. Sending it all again for each of them would be a flood |
| [R8](../human/contracts/raft.md#r8), change 7 | When a heartbeat has no room for all that was sent and not confirmed, the yes to it is followed by one message without entries | Its answer shows whether the rest is missing. Without it, a node that comes back far behind would get 64 KB for each heartbeat and no more |
| [F4](../human/contracts/flags.md#f4), change 7 | Lines about flags have a queue of their own, which the node looks at before each piece of work | Up to 64 writes can wait before a line. On a slow disk they take longer than a second |
| [N5](../human/contracts/node.md#n5), change 7 | Beyond the limit, the oldest connection that hasn't said who it is has to go. One whose first line starts with `flag` stays for its answer | Otherwise others that keep coming close it before the node gets to answer |
| [F8](../human/contracts/flags.md#f8), change 7 | The line is `minikv: flag <name> on`. The node waits up to 50 ms until it is written, then goes on. While older lines are stuck it doesn't wait, and beyond 1,024 stuck ones a line is lost | The record should be there even if the new behavior ends the node at once. But a pipe that nobody reads may not stop a node (F4) |
| [R8](../human/contracts/raft.md#r8), flags | A refusal doesn't say what it refuses. When two come for the same gap, the second one can cause one needless resend | Harmless, and seen only after a broken connection. A better answer would need a new kind of message |
| [E3 and the constraints](../human/contracts/cli.md#4-constraints), change 20 | The person's sentences about a folder without a store, and about others that are refused while `count` runs, stand in the constraints and not in a rule | They describe what every command does, so they are no promise of `count` alone |
| [S10](../human/contracts/store.md#s10), change 21 | An ended key stays in memory until the next `compact`, and each read asks the clock. No timer runs | Nothing can be late, and a store that nobody asks does no work |
| [S10](../human/contracts/store.md#s10), change 21 | A computer clock from before 1970 counts as the start of 1970, so nothing has ended | It is plainly wrong, and a key that ended by mistake is worse here than one that ends late |
| [Flags](../human/contracts/flags.md), change 18 | The program that starts a node hands it its flags. `minikv` hands over `Flags.new()`, `minikv-test-node` made-up ones | Then both run the same node, and `minikv` needs no secret setting |
| [N7](../human/contracts/node.md#n7), change 18 | `experiments/replace/run.py` is the check before the merge, and `timeline/replace.json` its result. It isn't part of `compare.sh` | The promise is for one replacement only. After the merge `main` has no older version left to compare with |
