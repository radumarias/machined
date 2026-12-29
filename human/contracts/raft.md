> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Replication

Page version 2. Part of the [contracts](CONTRACTS.md). Builds on [Codec](codec.md), [Store](store.md) and [Disk](disk.md). In the code: `minikv::raft`.

## 1. Goal

A small Raft: elections and log replication. Several nodes agree on one list of entries, and what was agreed on stays, even when nodes crash and messages get lost.

## 2. Models and calls

<!-- made from raft.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Node {
    its own number
    the numbers of the other nodes
    follower, candidate or leader
    the number of the current term
    whom it voted for in this term, if anyone
    the entries, in order
    the last entry it knows to be agreed on
    open(its number, the numbers of the other nodes, a disk)
    campaign()
    heartbeat()
    send_new_only(yes or no)
    propose(data)
    step(a message for this node)
    role()
    term()
    voted_for()
    commit_index()
    last_index()
    entry(an index)
    into_disk()
  }
  Node --> Disk : keeps its files on
  Node --> Entry : has a log of
  Node --> Role : has one
  Node --> Envelope : takes and returns
  Node --> NodeId : has one, and knows those of the others
  class NodeId {
    a whole number from 0 to 255
  }
  class Entry {
    the term of the leader that added it
    what the caller wanted to store
  }
  class Envelope {
    the node that sent it
    the node it is for
    the message
  }
  Envelope --> Msg : carries
  class Msg {
    <<one of>>
    RequestVote
    Vote
    Append
    AppendReply
  }
  Msg --> Entry : can carry
  class Role {
    <<one of>>
    Follower
    Candidate
    Leader
  }
```

**Node:** One member of the cluster. It keeps its term, its vote and its log on disk. Each election starts a new term.

| Part | What it is |
|---|---|
| `id` | its own number |
| `peers` | the numbers of the other nodes |
| `role` | follower, candidate or leader |
| `term` | the number of the current term |
| `vote` | whom it voted for in this term, if anyone |
| `log` | the entries, in order |
| `commit index` | the last entry it knows to be agreed on |

**NodeId:** The number of a node.

| Part | What it is |
|---|---|
| `number` | a whole number from 0 to 255 |

**Entry:** One place in the log.

| Part | What it is |
|---|---|
| `term` | the term of the leader that added it |
| `data` | what the caller wanted to store |

**Envelope:** A message with its sender and its receiver. The caller delivers it.

| Part | What it is |
|---|---|
| `from` | the node that sent it |
| `to` | the node it is for |
| `msg` | the message |

**Msg:** What nodes tell each other. Every message carries the sender's term.

| One of | When |
|---|---|
| `RequestVote` | A candidate asks for a vote. It says where its log ends: the index and the term of its last entry. |
| `Vote` | The answer to that: yes or no. |
| `Append` | A leader sends entries, or none as a sign of life. It names the entry just before them, by index and term, and says how far it has committed. |
| `AppendReply` | The answer to that: whether the entries fit, and up to which index the two logs are now known to be the same. |

**Role:** What a node is at the moment.

| One of | When |
|---|---|
| `Follower` | It takes entries from a leader. |
| `Candidate` | It asked for votes and waits for them. |
| `Leader` | A majority voted for it. It takes new entries and sends them to the others. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Node.open` | its number, the numbers of the other nodes, a disk | the node as its files have it, as a follower | Corrupt, Io | `open 0, [1, 2]` on an empty disk: a follower in term 0 with an empty log |
| `Node.campaign` | nothing | a request for a vote to every other node. The caller says that it is time for an election. A leader ignores it and returns no messages | Invalid, Poisoned, Io | node 0 in term 0: it is a candidate in term 1 now, and there are two messages, for nodes 1 and 2 |
| `Node.heartbeat` | nothing | from a leader: an `Append` for every other node. From any other node: no messages | Poisoned | leader 0 gives two messages, for nodes 1 and 2 |
| `Node.send_new_only` | yes or no | nothing. A leader now sends each entry once, or again with every new one | none | with yes, three proposals in a row send one entry each to node 1. With no, they send one, two and three |
| `Node.propose` | data | the index of the new entry, and the messages that carry it to the others | Invalid, also when this node is not the leader. Poisoned, Io | `propose milk` on a new leader gives index 1 and two messages |
| `Node.step` | a message for this node | the messages to send because of it | Invalid, Poisoned, Io | node 1 gets a request for a vote from node 0 and gives one message back: yes or no |
| `Node.role` | nothing | what this node is at the moment | none | after a majority said yes: Leader |
| `Node.term` | nothing | the number of the current term | none | a new node after its first `campaign`: 1 |
| `Node.voted_for` | nothing | the node it voted for in the current term, or nothing | none | node 1 said yes to node 0 in this term: 0 |
| `Node.commit_index` | nothing | the index of the last entry it knows to be committed, 0 when there is none | none | the first entry is on two of three nodes: the leader says 1 |
| `Node.last_index` | nothing | the index of the last entry in its log, 0 when it is empty | none | after three entries: 3 |
| `Node.entry` | an index | the entry there, or nothing. The first entry has index 1 | none | after `propose milk` on a new leader, `entry 1` gives `milk`, and `entry 2` nothing |
| `Node.into_disk` | nothing | the disk. The node is gone | none | used by tests, to look at the files |

<!-- end of the generated part -->

An entry's data is bytes. The examples show it as words, in a cluster of the nodes 0, 1 and 2.

## 3. Rules

* <a id="r1"></a>**R1 v1 One leader.** At most one node is leader in any term.
* <a id="r2"></a>**R2 v1 Same prefix.** If two logs hold an entry with the same index and term, they are the same up to that index.
* <a id="r3"></a>**R3 v1 Committed stays.** An entry that any node ever reported as committed is in the log of every later leader, and never changes on any node that reported it.
* <a id="r4"></a>**R4 v1 Persist first.** Term, vote and log changes are synced before any message that depends on them is returned. A restarted node keeps its term, vote and every entry it acknowledged. Its commit index restarts at 0.
  *Depends on:* [the disk's crash rules](disk.md)
  *Decided in:* [decision 5](../decisions/0005-a-failed-sync-and-a-warm-restart.md)
* <a id="r5"></a>**R5 v1 Own term only.** A leader moves its commit index only to an entry of its own term, once a majority, itself included, has it.
* <a id="r6"></a>**R6 v1 Old news is harmless.** Messages can be lost, repeated, delayed and reordered. An old `Append` never removes an entry that matches it, and `match_index` covers only what that message proved: `prev_index` plus its entries, or 0 when `ok` is false.
* <a id="r8"></a>**R8 v1 Send once.** After `send_new_only(true)`, a leader that sent an entry to a node sends it to this node again only with a heartbeat, or when an answer from this node shows that it is missing there. After `send_new_only(false)`, and in a new node, each new entry travels together with all those that this node hasn't confirmed yet. It may be switched at any moment, and R1 to R7 hold either way.
  *Depends on:* [R3 v1](#r3), [R6 v1](#r6)
  *Decided in:* [change 7](../changes/0007-flags.md)

## 4. Constraints

* The caller decides when an election starts and carries the messages, so there is no clock and no network inside.
* Its log is the file `raft`. How it is laid out is the author's choice, but every record is a codec frame.
* The list of other nodes that `open` takes excludes the node's own number.

## 5. When things fail

* <a id="r7"></a>**R7 v1 Damage and failure.** S6, S7 and S9 hold for the `raft` file and for `Node` too. Proposing data that does not fit in one frame is `Invalid` and changes nothing.
  *Depends on:* [S6 v1](store.md#s6), [S7 v1](store.md#s7), [S9 v1](store.md#s9), [C6 v1](codec.md#c6)

## 6. Out of scope

No membership change, no log compaction, no timers.
