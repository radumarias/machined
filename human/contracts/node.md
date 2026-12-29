> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# A node

Page version 5. Part of the [contracts](CONTRACTS.md). Builds on [Replication](raft.md), [Store](store.md) and [Command line](cli.md).

## 1. Goal

One member of a replicated store, as a real process: `minikv <dir> node <id> <addr>,<addr>,...`. It runs `raft` and, on top, a `Store` that gets the committed entries in order.

## 2. Models and calls

<!-- made from node.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Status {
    leader, follower or candidate
    the number of the current term
    the last write it knows to be committed
    the last write that is in its own store
  }
```

**Status:** What a node says about itself.

| Part | What it is |
|---|---|
| `role` | leader, follower or candidate |
| `term` | the number of the current term |
| `commit index` | the last write it knows to be committed |
| `applied index` | the last write that is in its own store |

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> node <id> <addr>,<addr>,...` | starts the node and keeps running. `<id>` is its place in the list of addresses, from 0 | `minikv shop0 node 0 10.0.0.1:7000,10.0.0.2:7000,10.0.0.3:7000` starts the first of three nodes |
| `put K V` | `ok <index>` once it is committed, or `retry` if this node isn't the leader or can't commit it now. After `retry` the write may still happen, so sending it again can apply it twice. `error` if the line asks for a time, like `put K V ttl 60` | `put milk 2` gives `ok 12`: it is entry 12 of the log |
| `del K` | the same as for `put` | `del milk` gives `ok 13` |
| `get K` | `value V` or `none`, from this node's own store, which may be behind | after `put milk 2`, `get milk` gives `value 2` |
| `status` | `<role> <term> <commit index> <applied index>`, with the role as `leader`, `follower` or `candidate` | `leader 3 13 13`: it leads term 3, and all 13 entries are committed and applied |
| `flag <name> on` | `ok` once the new behavior is on for this node, also if it was on already. `error` if no flag has this name | in a test, with the made-up flag `test-a`: `flag test-a on` gives `ok`. In `minikv`, `flag new-send on` gives `error`, because this flag is gone |
| `flag <name> off` | `ok` once it is off for this node, also if it was off already. `error` if no flag has this name | in a test, with the made-up flag `test-a`: `flag test-a off` gives `ok`, and `flag tset-a off` gives `error` |
| `flags` | every flag that exists, in one line, sorted by name, with a space in between. `none` if there is no flag | `flags` gives `none` at the moment. In a test with two made-up flags it gives `test-a=off test-b=on` |

<!-- end of the generated part -->

## 3. Rules

* <a id="n1"></a>**N1 v1 Acknowledged means replicated.** A write answered with `ok` is in the store of every later leader, even if any one node is killed at any moment and its files stay.
  *Depends on:* [R3 v1](raft.md#r3), [R4 v1](raft.md#r4)
* <a id="n2"></a>**N2 v1 Same order.** All nodes apply the same writes in the same order, each exactly once, also after a restart.
  *Depends on:* [R3 v1](raft.md#r3), [S2 v1](store.md#s2)
* <a id="n3"></a>**N3 v1 Keeps working.** With a majority up, the cluster elects a leader and accepts writes again within 5 seconds.
* <a id="n5"></a>**N5 v2 Limits.** A node takes at most 64 incoming connections at once and closes any further one right away. The other nodes always have room, even if that means a few more. A line that starts with `flag` is also answered on one of those few more, and then the connection is closed. A client that sends no complete line for 10 seconds is closed. When few places are left, that time may be much shorter, so that idle clients can't lock others out. A leader holds at most 1 MiB or 1,024 entries that are not yet committed. Beyond that it answers `retry` at once and adds nothing to its log, except for the one empty entry a new leader needs. A folder that holds a plain store is refused with exit code 3, and nothing in it changes. When another node gives a different list of addresses, the node says so on stderr.
  *Decided in:* [decision 8](../decisions/0008-a-node-has-limits.md), [decision 9](../decisions/0009-choices-the-author-had-to-make.md), [change 7](../changes/0007-flags.md)
* <a id="n6"></a>**N6 v1 No times.** A node can't let a key end by itself, and doesn't keep quiet about it. A `put` line with a value, one space, `ttl`, one space and a whole number in digits gets `error` and stores nothing, also on a node that doesn't lead. As in `load`, the value may be empty, and `put a ttl 5` with one space is no such line. All other lines work as before: `put note see ttl below` stores `see ttl below`. What a node already holds stays, also if it looks like such a line.
  *Depends on:* [E5 v2](cli.md#e5)
* <a id="n7"></a>**N7 v1 Replaced one after the other.** The program of [change 18](../changes/0018-settle-new-send.md) works together with the program from before, which is the last version before that change and still has the flag `new-send`. While the nodes are stopped one at a time, in any order, and each is started again on its folder with the other program, N1, N2, N3 and N6 hold, whether `new-send` is on or off on the older nodes. So clients can go on writing. The way back, from the new program to the one before, is the same. This is a promise for this one replacement only.
  *Depends on:* [N1 v1](#n1), [N2 v1](#n2), [N3 v1](#n3), [N6 v1](#n6), [R4 v1](raft.md#r4), [R6 v1](raft.md#r6)
  *Decided in:* [change 18](../changes/0018-settle-new-send.md)

## 4. Constraints

* The lines `flag` and `flags` work on every node, whether it leads or not, and never get `retry`. What they promise is in [Flags](flags.md).
* How to replace the nodes, as [N7](#n7) allows it. The first step is there because a leader with the older program sends in the old way as long as `new-send` is off, and then a node that restarts under load may never catch up:
  1. Send `flag new-send on` to every node that has the older program. If one of them restarts before its turn, send it again there, because a restart switches it off.
  2. Stop one node and start it again on its folder with the new program. Then the next one. After the last one nothing is left to switch.
* Taking out the flag `new-send` isn't behind a flag. The only way to undo it is the older program on each node. In the simulated release the flag was on for only 11 seconds without a planted bug.
* After going back, the old weakness returns until the new way is switched on: a node that restarts under load may never catch up. So send `flag new-send on` to each node right after going back, and again after any restart there, because a restart switches it off.
* Which commit the older program is stands in [change 18](../changes/0018-settle-new-send.md). [N7](#n7) is checked with it once, before that change is merged, and the result is kept. After that no older version is kept or tested. A later change that needs such a promise has to say so itself.
* A leader doesn't slow down writes for a node that is far behind.
* It listens on its own address for the other nodes and for clients. A client connects over TCP and sends lines. Each gets one line back.
* The election timeout is random, 150 to 300 ms, and a leader sends a heartbeat every 50 ms.
* How nodes talk to each other is the author's choice. All nodes must be given the same list of addresses, letter by letter.
* While a folder belongs to a node, `put`, `del` and `load` on it are refused with exit code 3, because a write outside `raft` would break [N2](#n2).
  *Decided in:* [decision 4](../decisions/0004-where-the-word-node-goes.md)
* A new value such as `see ttl 5` can't be given to a node any more ([N6](#n6)). That is accepted, because a login that never ends is worse. There is no flag for it: the refusal writes nothing, so going back to the older program leaves nothing behind.

## 5. When things fail

* <a id="n4"></a>**N4 v1 Bad input.** A wrong line, a broken connection or garbage on the port never stops a node. A wrong line gets `error`.

## 6. Out of scope

Keys that end by themselves ([N6](#n6) says what a node does with such a line), a cluster in which other versions of the program run together than those in [N7](#n7), a promise how soon a node that was away has caught up while clients go on writing, links with a round trip above 10 ms, and forged messages between nodes. The port must only be reachable by trusted nodes and clients.
