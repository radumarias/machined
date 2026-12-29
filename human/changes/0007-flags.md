> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The brief, the corrections and the yes are a person's job. No person wrote or approved them. The proposal and its
> list of guesses really came from an AI agent, and so did the list of clashes.

# Change 7: switch new behavior on and off while a node runs

* **Issue:** [#7](https://github.com/radumarias/machined/issues/7)
* **Source:** [sim-change-7](../sources/README.md#sim-change-7)
* **Contract:** [Flags](../contracts/flags.md), rule [R8](../contracts/raft.md#r8) of the replication, version 2 of [N5](../contracts/node.md#n5) and three new lines for a [node](../contracts/node.md)

## Brief

New behavior should be something I can switch on for one node while it runs. I look at how it does, and I can switch it off again without restarting anything and without sending out a new program. Everything new starts switched off. When I switch something off, it has to be off right away. And I want to see what is on.

For example, I switch the new way of sending entries on, on node 2 only. The others stay as they are. After five minutes it looks bad, so I switch it off, and node 2 goes on as before. No write was lost on the way.

## What the agent guessed

| | Guess | Answer |
|---:|---|---|
| 1 | A restart switches everything off | Yes. A node that crashes because of something new has to come back healthy |
| 2 | Every new behavior can be switched at any moment | Yes |
| 3 | Whoever can write to a node can switch its flags | Yes, as with everything else on that port |
| 4 | "Right away" means from the `ok` on, within a second | Yes, see clash 5 |
| 5 | A full node keeps a way in for these lines | Yes, but see clashes 1 and 2 |
| 6 | One flag exists from the start, with nothing behind it yet | **No, corrected.** A switch with nothing behind it can't be shown to work. The first new behavior comes with it: a leader sends each entry once. That is rule R8 |
| 7 to 11 | Only nodes have flags, by a line, one node each, a fixed list, and `flags` also shows what is off | Yes |
| 12 | No record of who switched what | **No, corrected.** When something goes wrong, the first question is what changed. The node says it on stderr. That is rule F8 |
| 13 | Going back to an older program isn't covered | Yes, but the constraints now say that a flag can't take back what is on a disk |

## What the checking agent found

It read the proposal against every rule, decision and the code, before anybody wrote code. Eight clashes, none staged:

| | Clash | Decision |
|---:|---|---|
| 1 | "Closed after any other line" would lock out a node that comes back. With two of three nodes up, no write would succeed | The words are gone. The code had this fault already: [#12](https://github.com/radumarias/machined/issues/12), fixed first |
| 2 | Others can take the one extra place for flag lines, so "within 1 second" can't be promised | The promise is smaller and true: whoever tries again for 5 seconds gets in (F4) |
| 3 | The example of the brief would pass with nothing behind the flag, because only a leader sends entries | See guess 6. In criterion 3 node 2 has to lead |
| 4 | "Nothing it does uses the new behavior" can't hold for a message that a node only reads | F3 is about what a node starts. New kinds of messages are not allowed behind a flag alone |
| 5 | One second is too short on a slow disk while a node catches up | "Or right after the one piece of work it is busy with" (F4) |
| 6 | On a full node a typing mistake got no answer, though F7 promises `error` | Every line that starts with `flag` is answered (N5) |
| 7 | Messages handed over before can still arrive for some seconds, if the receiver hangs | Accepted |
| 8 | New behavior in the store can't have a flag, because the commands on a folder have none | Accepted, and written into "Out of scope" |

## Acceptance criteria

All start from three running nodes, 0, 1 and 2, freshly started unless the criterion says otherwise.

1. **Off at the start (F1, F5).** *Given* the three nodes have just started, *when* I send `flags` to each, *then* each answers `new-send=off`.
2. **One node only (F2, F5).** *Given* `new-send` is off everywhere, *when* I send `flag new-send on` to node 2, *then* it answers `ok`, `flags` on node 2 gives `new-send=on`, and `flags` on nodes 0 and 1 gives `new-send=off`.
3. **The example from the brief (F3, F6).** *Given* the leader has `new-send` on and the others don't, and a client writes `put k1 1`, `put k2 2` and so on to `put k1000 1000`, sending a line again after `retry`, *when* I send `flag new-send off` to the leader after about 500 of them, *then* it answers `ok`. All 1,000 writes end with `ok`. Within 5 seconds after the last one every node has every key. No node was restarted.
4. **Off right away, also in trouble (F2, F4).** *Given* `new-send` is on on node 2, and nodes 0 and 1 were killed, *when* I send `flag new-send off` to node 2, *then* it answers `ok` within 1 second, and `flags` on a new connection gives `new-send=off`.
5. **A restart switches off (F1, F6).** *Given* `new-send` is on on node 2, and `put milk 2` was answered with `ok`, *when* node 2 is killed with `kill -9` and started again on the same folder, *then* `flags` there gives `new-send=off`, and within 5 seconds `get milk` there gives `value 2`.
6. **A typing mistake (F7).** *Given* `new-send` is on on node 2, *when* I send it `flag new-sned off`, `flag new-send of` and `flag new-send`, *then* each gets `error`, and `flags` still gives `new-send=on`.
7. **A full node (F4, N5).** *Given* clients hold every place on node 2 and each sends `get a` every 50 ms, *when* somebody says `flag new-send on` on a new connection, and tries again whenever it is closed, *then* there is an `ok` within 5 seconds. *When* a new connection says `get a` instead, *then* it is closed without an answer.
8. **What changed? (F8).** *Given* `new-send` is off on node 2, *when* I send `flag new-send on` twice, *then* both get `ok`, and stderr of node 2 has one line with `new-send` and `on`, not two.
9. **Each entry once (R8).** *Given* a leader with `send_new_only(true)` and two other nodes that don't answer, *when* it gets three proposals in a row, *then* each `propose` sends exactly one entry to each node. *When* it sends a heartbeat then, *then* that one carries all three. With `send_new_only(false)` the three proposals send one, two and three entries.

## Accepted

By the simulated person, with the two corrections above, before any code. The agent that proposed it, the one that checked it, the one that writes the hidden tests and the one that
writes the code are four different sessions.
