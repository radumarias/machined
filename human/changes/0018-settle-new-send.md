> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The brief, the answers, the corrections and the yes are a person's job. No person wrote or approved them. An AI played the person, and the quotes on this page are its words. The proposal with its
> list of guesses really came from an AI agent, and the list of what doesn't fit from another one.

# Change 18: the new way of sending is the only one

* **Issue:** [#18](https://github.com/radumarias/machined/issues/18)
* **Source:** [sim-change-18](../sources/README.md#sim-change-18)
* **Contract:** version 2 of [R8](../contracts/raft.md#r8), and the call `send_new_only` is gone; version 2 of [F5](../contracts/flags.md#f5), the flag `new-send` is gone, and there are made-up flags for tests; the new rule [N7](../contracts/node.md#n7) of a [node](../contracts/node.md)
* **Proposal, before the answers:** [the commit that holds it](https://github.com/radumarias/machined/commit/339fbe9ef7fc7f43a67af9f48682714b8ccd3573)

## Brief

The new way of sending is good. It has been on in the simulated release and nothing went wrong, and with the old way a node that restarts under load may never catch up. So make the new way the only one, and take the switch for it out. I don't want old switches lying around. The switches themselves have to stay, because the next new thing needs one. Nodes with the program from before must still work together with the new ones while I replace them one after the other.

## What the agent guessed

The most expensive first. As it was proposed, with the answers. Since then the branch `story` has come to `main`.

| | Guess | Answer |
|---:|---|---|
| 1 | **What the simulated release showed is enough.** After this there is no switch to go back with. Undoing it means the older program on every node. In that release the flag was on for 11 seconds without a planted bug, the last 4 of them on all nodes, with four clients on one machine and one restart. Its record is on the branch `story`, not on `main`. The other choice: leave the flag in and on for longer, under real load | Yes, and **plainly:** the flag was on for only 11 seconds, and the only undo is the older program on every node. The page of a node says both |
| 2 | **The new way is much better, but it is no promise that a node catches up.** On a quiet machine it took 1 to 2 seconds, with the old way 24 seconds or more. On an overloaded one the new way also took up to 30 seconds, see the measurements. So the contract promises no time. The other choice: a leader that takes fewer writes while a node is far behind. That is a change of its own | Yes. No promise about time, and no slowing down of writes |
| 3 | **Only the tests have a flag.** A second program, `minikv-test-node`, starts the same node with made-up flags that do nothing, and F1 to F8 are tested with it. In [change 7](0007-flags.md) you said that a switch with nothing behind it can't be shown to work. That is still so for one half: the tests show that the switch turns in time, on the right node, on record and without losing a write, but not that a new behavior obeys it. So a new flag may only come with tests of F3 and F6 for what it does. The other choices: a flag for practice in `minikv` itself, which is a switch that lies around; made-up flags in `minikv` by a secret setting, which needs no second program but puts a door for tests into the real one; or `new-send` stays until the next flag comes | Yes. "A second program for tests only, no hidden door in the real one. The next real switch must come with tests that it does something." See B, C and F below |
| 4 | **"The program from before" is the last one with the flag `new-send`,** with the flag on or off, and no older or later one. The way back is promised too, because it is the only undo that is left. The other choice: each version works with the one before it, for good. That binds every later change | Yes, with the correction in A below |
| 5 | **The weakness is gone only after the last node.** While an older node leads, it still sends the old way, unless `new-send` is on there, and a restart switches it off. So switch it on on all older nodes before you begin | Yes. "Put it in the instructions as the first step: switch it on on all older nodes, and again on any that restarts before its turn." It is the first step in the [page of a node](../contracts/node.md#4-constraints) |
| 6 | **`flag new-send on` gets `error`,** like any name that no flag has, though the new way is on. A script that still sends the line has to change. The other choice: `ok` for `on`. Then the old name lives on | Yes, `error` |
| 7 | **`flags` answers `none`** when there is no flag. The other choice: an empty line, which looks like a node that is broken | Yes, `none` |
| 8 | Tests of the old way go away or are turned round, see below. Your yes covers that | Yes, for the tests listed below and nothing else. What C below asks for is added |
| 9 | The staged release in `experiments/release/`, on the branch `story`, switches `new-send`. It can be repeated only with the program from before, so its script has to build that one from a fixed commit | Yes, from the same commit as in A below |
| 10 | No flag for this change, because it takes one out. Messages and files keep their form | Yes |

## What the checking agent found

It read the proposal against every rule, decision and the code, before anybody wrote code. Six places that don't fit:

| | What doesn't fit | Decision |
|:---:|---|---|
| A | N7 said "the last program with the flag", but the criteria named commit `45052b8`. That one is older and can't refuse a line with a time ([N6](../contracts/node.md#n6)) | "Always the last version before this change. That's what I'm really replacing, and the way back must work with keys that end. Write its exact commit down when this is merged, and use it in the criteria too." So N7 now names N6 too. The commit stands above the [criteria](#acceptance-criteria) |
| B | The lock on the folder and the refusal of a plain store are in the program `minikv` and not in the code that both programs share. So the test program doesn't have them, though the proposal said that only the list of flags differs | "Say plainly that the test program doesn't have them. Don't copy them and don't move anything. They stay tested with the real program." |
| C | F3, F4 and F6 were shown with a real switch. With a made-up one, two criteria of [change 7](0007-flags.md) would be lost | "Repeat the two old criteria with a made-up switch: one that flaps loses nothing, and switching works without a majority under load. That a switch really changes something comes back with the next real one. Write that down as a gap, so nobody thinks it's tested." They are criteria 9 and 10. The gap is below and on the page [Flags](../contracts/flags.md#4-constraints) |
| D | Once this is merged, `main` is the new program. So nothing old is left to test N7 with | "A promise for this one replacement only, both ways. Run the check before the merge and keep the result. After that, no old version to look after. The next change that needs such a promise has to say so itself." |
| E | A count of the flags doesn't notice one that is swapped for another | "Check the names. Right now the list must be empty, and any name added or swapped needs my yes." The fixed number `HOW_MANY` is now the fixed list `NAMES` |
| F | Nothing keeps the test program out of a release | "It belongs to the test tools, not to the program's own package. Say so in the contract, and let a check fail if it ever ends up in what we ship." |

## A gap: not tested until the next real flag

**No test shows that a switch really changes what a node does.** While `minikv` has no flag, the tests show with made-up ones that a switch turns in time, on the right node, on record and without losing a write. They don't show

* that a new behavior starts and stops with its switch ([F3](../contracts/flags.md#f3));
* that nodes with a new behavior on and nodes with it off work together, and read what the others wrote ([F6](../contracts/flags.md#f6)).

The next real flag has to bring tests of both. Without them it doesn't go in.

## What happens to the tests

* **Gone or turned round, because they say what the old way does.** In `examples_raft.rs`: `r8_it_may_be_switched_between_two_entries` goes. `r8_a_new_node_sends_all_that_is_not_confirmed` and `r8_a_restart_goes_back_to_the_old_way` now say the opposite: each entry once, from the start and after a restart. `r8_one_heartbeat_is_enough_for_a_node_that_is_far_behind` runs for one way instead of two.
* **Stricter.** `prop_raft.rs` and the simulated clusters switched at random and checked R8 only while the new way was on. Now they check it always. Five more examples of R8 only lose the line that switched.
* **The same with a made-up flag.** The 3 tests in `examples_flags.rs` and the 10 in `e2e_nodes.rs` that switch `new-send`. With two flags they can also show that switching one leaves the other alone (F2), which nothing could show before.
* **Split.** `f3_a_flag_changes_what_a_node_really_sends` in `e2e_wire.rs` keeps its half about R8. Its half about F3 needs a flag with something behind it, so it goes until there is one (guess 3). The code names F6 only at `send_new_only`, so that name moves to where a node switches.
* **New, for N7.** Until now the switch was also what mixed the two ways of sending in the tests. Without it nothing would test a mixed cluster. Before the merge, and only then, the comparison with `main` gets simulated clusters with nodes of both versions, and real nodes are replaced one after the other. The result is kept in `timeline/`. In the ordinary tests, a test plays an older leader that sends everything unconfirmed again. It needs no older program, so it stays.
* **Added by the answers.** Criteria 9 and 10, the names of the flags, and that the test program is not in what we ship.

## Measured before the proposal

With a copy of the code in which `new-send` is on from the start. That was before keys that end came to `main`, so "older" is commit `45052b8` here. For the program named in A, the check before the merge counts.

**The comparison with `main` passes**, with the same answers and files, and nothing has to be declared as intended or accepted as slower:

| For each write to a cluster of three | Before | After |
|---|---:|---:|
| Entries sent, fast network | 9.94 | 2 |
| Entries sent, slow network | 257 | 2 |
| Messages, fast and slow network | 7.99 and 7.63 | 4.01 and 4.02 |
| Instructions, fast and slow network | 21,756 and 151,746 | 15,264 and 16,101 |

**A node that restarts under load.** Real nodes, 40 clients that write 3,000 bytes each without a break. A follower is away for 3 seconds. Time from its start until it has everything that was committed a second ago, so at least 1 second:

| | Old way | New way |
|---|---|---|
| Quiet machine with 4 cores | 24 s, 28 s, not within 40 s | 1.0, 1.0, 1.0, 1.3 and 1.9 s |
| The same with 8 other programs that never pause | 5 s, 33 s | 1.3, 1.7, 12, 16 and 30 s |

**One node after the other**, killed and started with the other program, under the same load: three times from old to new and twice back. No write that was answered with `ok` was missing on any node, and there was never a longer pause than 0.3 seconds between two writes. `new-send` was off on the older nodes.

Criteria 2 to 6 were tried once with this copy, and hold there. Criteria 1, 7 and 8 need code that doesn't exist yet.

## Asked while the code was being tried

**What happens on the way back?** After going back to the older program its flag `new-send` is off, because no flag survives a restart. Then the old way of sending is in use again, with its known weakness: the same entry can go out many times, and a node that restarts under load may never catch up. Should the page say so?

"Yes, say it on the page, in plain words: after going back, the old weakness returns until you switch the new way on. Advise doing that right after going back, and again after any restart there, since restarting turns it off." By the simulated person, on 2026-12-29.

## Acceptance criteria

"The older program" is `minikv` built from the last commit of `main` before this change: `0b0a67b7c40b4b00942caef76b709a3b67436a33`, the one that brought `repair`. If `main` gets another commit in `crates/minikv/src` before this one is merged, the person's side writes the new one here. Unless a criterion says otherwise, there are three running nodes, 0, 1 and 2, and a client sends a line again after `retry` or a broken connection.

**Criteria 4, 5 and 6 are checked once,** before the merge, and the result is kept (D). All others stay.

1. **The switch is gone (F5, F7).** *Given* three freshly started nodes, *when* I send `flags`, `flag new-send on` and `flag new-send off` to each, *then* they answer `none`, `error` and `error`, and `flags` still gives `none`.
2. **Each entry once (R8).** *Given* a new leader and two other nodes that don't answer, *when* it gets three proposals in a row, *then* each `propose` sends exactly one entry to each node. *When* it sends a heartbeat then, *then* that one carries all three. *When* a fourth proposal comes, *then* only that entry goes out.
3. **Also after a restart (R8).** *Given* the leader of criterion 2 is opened again on its disk and elected again, *when* it gets two proposals in a row and the other nodes don't answer, *then* each sends exactly one entry to each node.
4. **Replaced one after the other (N7).** *Given* three nodes with the older program, and a client that writes `put k1 1` to `put k1000 1000`, *when* after about 250, 500 and 750 writes one more node is killed with `kill -9` and started again on its folder with the new program, *then* all 1,000 writes end with `ok`, none takes longer than 5 seconds, and within 5 seconds after the last one every node has every key with its value. The same holds when `flag new-send on` was sent to all three before.
5. **Halfway, whoever leads (N7).** *Given* one node with the older program and two with the new one, *when* whichever node leads is killed and started again with the program it had, five times, with 50 writes in between, *then* each write ends with `ok` within 5 seconds, and at the end every node has every key. The same holds for two older nodes and one new one.
6. **The way back (N7).** *Given* three nodes with the new program, and `put milk 2` was answered with `ok`, *when* they are killed one after the other and each is started again on its folder with the older program, *then* a write in between and one at the end get `ok` within 5 seconds, `get milk` gives `value 2` on every node within 5 seconds, and `flags` gives `new-send=off`. *When* I send `put session anna ttl 1800` to each node, before the first is replaced and again at the end, *then* each answers `error`, and the key `session` isn't there (N6).
7. **The switches still work (F1, F2, F5, F8).** *Given* three nodes started with `minikv-test-node` and the flags `test-a,test-b`, *when* I send `flag test-b on` to node 2 twice, *then* both get `ok`. `flags` gives `test-a=off test-b=on` on node 2 and `test-a=off test-b=off` on the others. Stderr of node 2 has one line with `test-b` and `on`, not two. *When* node 2 is killed and started again in the same way, *then* `flags` there gives `test-a=off test-b=off`.
8. **Also in trouble (F4, F7).** *Given* the nodes of criterion 7, and nodes 0 and 1 were killed, *when* I send `flag test-a on` to node 2, *then* it answers `ok` within 1 second. *When* I send `flag tset-a off`, `flag test-a of` and `flag new-send on`, *then* each gets `error`, and `flags` still gives `test-a=on test-b=off`.
9. **A switch that never stands still (F6).** *Given* three nodes started with `minikv-test-node` and the flag `test-a`, and a client that writes `put k1 1` to `put k1000 1000`, *when* somebody sends `flag test-a on` and `flag test-a off` to every node in turn, again and again without a break, until the last write is answered, *then* each of these lines gets `ok`, and all 1,000 writes end with `ok`. Within 5 seconds after the last one every node has every key with its value. No node was restarted.
10. **A full node, also without a majority (F4, N5).** *Given* the nodes of criterion 9, all running, and clients hold every place on node 2 and each sends `get a` every 50 ms, *when* somebody says `flag test-a on` on a new connection, and tries again whenever it is closed, *then* there is an `ok` within 5 seconds. *When* a new connection says `get a` instead, *then* it is closed without an answer. The same holds when nodes 0 and 1 were killed before.

Criteria 9 and 10 are criteria 3 and 7 of [change 7](0007-flags.md) with a made-up flag, and a little stricter, as the person's words in C ask: the switch flaps on all nodes instead of going off once on the leader, and the full node is also tried without a majority.

Three more checks run in CI and are no hidden tests:

* `scripts/compare.sh` passes, with fewer entries sent for each write than on `main` and no new entry in `human/intended-differences.json` or `human/accepted-slowdowns.json`.
* The names of the flags in the program are the ones in the contract. At the moment there are none (E).
* `minikv-test-node` is not in the package of `minikv` (F).

## Accepted

"Accepted, with these corrections. If one of them can't be done as I said, or changes something else I'd notice, ask me again first." By the simulated person, with the answers and corrections above, on 2026-12-29 before any code. The agent that proposed it, the one
that checked it, the one that wrote these answers down, the one that writes the hidden tests and the one that writes the code are different sessions.
