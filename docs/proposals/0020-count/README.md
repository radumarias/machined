# Proposal for issue 20: count what is in a store

**Not accepted.** An AI agent wrote this proposal, and nobody has agreed to it yet. It is outside `human/` for that reason: only accepted words go there.

* **Issue:** [#20](https://github.com/radumarias/machined/issues/20), with the brief
* **Contract:** [contract.patch](contract.patch) changes the page of the command line (version 2, with the new rules E2, E3 and E4), its `.toml` and the table of the contracts
* **To read it in place:** `git apply docs/proposals/0020-count/contract.patch`, then open `human/contracts/cli.md`

When it is accepted, the human role applies the patch with its corrections, writes `human/changes/0020-count.md` and runs `scripts/contracts.py accept`. This folder goes away then.

## In short

`minikv <dir> count` prints how many keys the store has, and `minikv <dir> count PREFIX` how many start with PREFIX. The number always fits what `scan` would print (E2). Counting changes nothing (E3). When the store can't be read, there is an error and no number (E4).

## Guesses

What the brief didn't say and the agent filled in, the most expensive one first.

1. **A running node can't be asked.** `count` works on a folder, as `scan` does. While a node runs on that folder it is refused with exit code 3, and a node gets no line `count`. On a stopped node's folder it works, and counts what that node's own store has, which may be behind the others. If the count should work on a running node, that is a larger change, in another part.
2. **A folder that doesn't exist is created and has 0 keys**, because every command does that today. So a typing mistake in the folder's name gives `0` and not an error, and leaves an empty store there, in which no node can start.
3. **Nothing found is an answer, not a failure:** `0` with exit code 0. `get` exits with 1 when a key is missing, so a script has to look at the number here.
4. **It costs as much as `scan`.** The store gets no new call, so counting reads the whole store, and may hold a second copy of the pairs in memory for a moment. The program reads the whole store for every command anyway.
5. **No flag.** Change 7 decided that the commands on a folder have none. Nothing that exists changes, and `count` was wrong usage before.
6. **PREFIX is taken letter by letter:** capital letters matter, and `*` is a star. A key that is exactly PREFIX counts too, as the brief's example shows.
7. **An empty PREFIX counts everything.** `minikv shop count "$P"` with an empty `P` gives the total and no error.
8. **Only the number is printed**, on a line of its own, without a word such as `ok` or `keys`.
9. **When something is wrong, there is no number at all**, only a message on stderr and exit code 2 or 3. The brief says nothing about failures.
10. **One PREFIX at most.** `count milk eggs` is wrong usage.

## Acceptance criteria

All use the command line and start from a new folder `shop`, unless the criterion says otherwise.

1. **The example from the brief (E2).** *Given* `put milk 2`, `put milkshake 4` and `put eggs 12`, *when* I run `minikv shop count` and `minikv shop count milk`, *then* they print `3` and `2`, each with exit code 0.
2. **Keys, not writes (E2).** *Given* `put milk 2`, `put milk 3`, `put eggs 12` and `del eggs`, *when* I run `count`, *then* it prints `1`. *When* I run `compact` and `count` again, *then* it still prints `1`.
3. **Nothing there (E2).** *Given* a folder that doesn't exist yet, *when* I run `count`, *then* it prints `0`, with exit code 0. *Given* `put milk 2`, *when* I run `count bread`, `count Milk` and `count 'm*'`, *then* each prints `0`, with exit code 0.
4. **Neighbors (E2).** *Given* the keys `a`, `a b`, `ab`, `abc`, `abd` and `b`, *when* I run `count ab`, `count a`, `count 'a '` and `count ''`, *then* they print `3`, `5`, `1` and `6`.
5. **Counting only reads (E3).** *Given* `put milk 2` and `put eggs 12`, *when* I run `count` and `count milk`, and then `put bread 1`, *then* that prints `ok 3`, and `scan` prints bread, eggs and milk with the values 1, 12 and 2.
6. **The folder of a node (E3, E4).** *Given* a node that is alone in its list of addresses and answered `put milk 2` with `ok 1`, *when* I run `count` on its folder while it runs, *then* there is nothing on stdout, a message on stderr, and exit code 3. *When* the node is killed with `kill -9` and I run `count` again, *then* it prints `1`. *When* the node is started again, *then* within 5 seconds `get milk` there gives `value 2`.
7. **A damaged store (E4).** *Given* `put milk 2` and `put eggs 12`, and then one byte in the middle of the file `wal` is changed, *when* I run `count`, *then* there is nothing on stdout, a message on stderr, and exit code 3.
8. **Wrong usage (E4).** *Given* `put milk 2`, *when* I run `count milk eggs`, *then* there is nothing on stdout, the usage is on stderr, and the exit code is 2.
