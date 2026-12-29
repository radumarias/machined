> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The brief, the corrections and the yes are a person's job. No person wrote or approved them. The proposal and its
> list of guesses really came from an AI agent, and so did the list of clashes.

# Change 20: count what is in a store

* **Issue:** [#20](https://github.com/radumarias/machined/issues/20)
* **Source:** [sim-change-20](../sources/README.md#sim-change-20)
* **Contract:** version 2 of the page of the [command line](../contracts/cli.md), with the new rules [E2](../contracts/cli.md#e2), [E3](../contracts/cli.md#e3) and [E4](../contracts/cli.md#e4)
* **The proposal as it was before the corrections:** [commit 2dee7b5](https://github.com/radumarias/machined/tree/2dee7b5/docs/proposals/0020-count)

## Brief

I want to know how many things are in a store without printing them all. `minikv <dir> count` prints the number. `minikv <dir> count PREFIX` counts only the keys that start with PREFIX. For example, with milk, milkshake and eggs in the store, `count` prints 3 and `count milk` prints 2.

## What the agent guessed

| | Guess | Answer |
|---:|---|---|
| 1 | A running node can't be asked. `count` works on a folder, as `scan` does. On a stopped node's folder it counts that node's own store, which may be behind | Yes |
| 2 | A folder that doesn't exist is created and has 0 keys, because every command does that today | **Yes, but in full.** "In a folder without a store, `count` makes an empty store and prints 0, as the other commands do. This is so for a folder that doesn't exist and for one that exists but holds no store." And: "I don't want `count` to behave differently from `scan` here." |
| 3 | Nothing found is an answer and not a failure: `0` with exit code 0, while `get` exits with 1 | Yes |
| 4 | It costs as much time and memory as `scan`. The store gets no new call | Yes |
| 5 | No flag, because the commands on a folder have none ([change 7](0007-flags.md)) | Yes |
| 6 | PREFIX is taken letter by letter. Capital letters matter, `*` is a star, and a key that is exactly PREFIX counts | Yes |
| 7 | An empty PREFIX counts everything | Yes |
| 8 | Only the number is printed, without a word such as `ok` | Yes |
| 9 | When something is wrong, there is no number at all, only a message and exit code 2 or 3 | **Yes, with a limit**, see clash 1. "We can't promise more than the store itself can." |
| 10 | One PREFIX at most | Yes |

## What the checking agent found

It tried each case with `scan`, which opens a store in the same way, before anybody wrote code. Three clashes, none staged. In full: [in the issue](https://github.com/radumarias/machined/issues/20#issuecomment-8181863030).

| | Clash | Decision |
|---:|---|---|
| 1 | E4 promised an error for every damaged store. [S6](../contracts/store.md#s6) promises that only for damage in one place, and [decision 6](../decisions/0006-one-fault-at-a-time.md) says why | E4 gets the same limit: "For damage in one place, there is an error and never a wrong number." "I don't want a promise that isn't true, and I don't want to change the store for this." |
| 2 | "Counting only reads" holds for the answers, not for the folder. Opening a store can make files, tidies up after a crash, and needs a folder that can be written to | Accepted. E3 is now called "Counting changes no answer" and says so: "Opening the store may tidy up its files after a crash, as every command does. A folder that can't be written to can't be counted, and gives exit code 3." |
| 3 | A hole: nothing said what happens to others while `count` has the folder | Accepted, and now in the constraints: "While `count` runs, other commands on this folder and a node that starts there are refused with exit code 3, and nothing is written. It is the same with `scan`." No waiting: "That would be a change of its own." |

## Acceptance criteria

All use the command line and start from a new folder `shop`, unless the criterion says otherwise.

1. **The example from the brief (E2).** *Given* `put milk 2`, `put milkshake 4` and `put eggs 12`, *when* I run `minikv shop count` and `minikv shop count milk`, *then* they print `3` and `2`, each with exit code 0.
2. **Keys, not writes (E2).** *Given* `put milk 2`, `put milk 3`, `put eggs 12` and `del eggs`, *when* I run `count`, *then* it prints `1`. *When* I run `compact` and `count` again, *then* it still prints `1`.
3. **Nothing there (E2).** *Given* a folder that doesn't exist yet, *when* I run `count`, *then* it prints `0`, with exit code 0. *Given* `put milk 2`, *when* I run `count bread`, `count Milk` and `count 'm*'`, *then* each prints `0`, with exit code 0.
4. **Neighbors (E2).** *Given* the keys `a`, `a b`, `ab`, `abc`, `abd` and `b`, *when* I run `count ab`, `count a`, `count 'a '` and `count ''`, *then* they print `3`, `5`, `1` and `6`.
5. **Counting changes no answer (E3).** *Given* `put milk 2` and `put eggs 12`, *when* I run `count` and `count milk`, and then `put bread 1`, *then* that prints `ok 3`, and `scan` prints bread, eggs and milk with the values 1, 12 and 2.
6. **The folder of a node (E3, E4).** *Given* a node that is alone in its list of addresses and answered `put milk 2` with `ok 1`, *when* I run `count` on its folder while it runs, *then* there is nothing on stdout, a message on stderr, and exit code 3. *When* the node is killed with `kill -9` and I run `count` again, *then* it prints `1`. *When* the node is started again, *then* within 5 seconds `get milk` there gives `value 2`.
7. **A damaged store (E4).** *Given* `put milk 2` and `put eggs 12`, and then one byte in the middle of the file `wal` is changed, *when* I run `count`, *then* there is nothing on stdout, a message on stderr, and exit code 3.
8. **Wrong usage (E4).** *Given* `put milk 2`, *when* I run `count milk eggs`, *then* there is nothing on stdout, the usage is on stderr, and the exit code is 2.

## Accepted

By the simulated person, on 2026-12-29 10:13 UTC, with the corrections above, before any code: "With these changes: accepted." The words in quotation marks are the simulated person's. In the criteria only the name of number 5 changed.
The agent that proposed it also writes the code. The one that checked it also writes the hidden tests and the review, and no code.
