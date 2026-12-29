> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Flags

Page version 2. Part of the [contracts](CONTRACTS.md). Used by [A node](node.md).

## 1. Goal

Switch new behavior on for one node while it runs, see what is on, and switch it off again at once, without a restart, without a new program and without losing a write.

## 2. Models and calls

<!-- made from flags.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Flags {
    every flag that exists, each on or off
    new()
    switch(the name of a flag, on or off)
    is_on(a flag)
    list()
  }
  Flags --> Flag : has one switch for each
  Flags --> Unknown : can answer with
  class Flag {
    <<one of>>
    NewSend
  }
  class Unknown {
  }
```

**Flags:** The switches of one running node. Each flag that exists is on or off.

| Part | What it is |
|---|---|
| `switches` | every flag that exists, each on or off |

**Flag:** The flags that exist. Each stands for one new behavior. A new flag is a new line here, so a person agrees to it first.

| One of | When |
|---|---|
| `NewSend` | A person writes it `new-send`. On: a leader sends each entry once instead of again with every new one. See rule [R8](raft.md#r8). |

**Unknown:** Why a switch was refused: no flag has this name. Nothing changed.

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Flags.new` | nothing | the switches, with every flag off | none | a node starts: `new-send` is off |
| `Flags.switch` | the name of a flag, on or off | nothing. The flag is now as asked, also if it was so before | Unknown | `switch new-send on`: it is on. `switch new-sned on`: Unknown |
| `Flags.is_on` | a flag | yes or no | none | the node asks this before it sends entries: `new-send` is off, so it sends them the old way |
| `Flags.list` | nothing | the name of every flag that exists and whether it is on, sorted by name | none | after `switch new-send on`: `new-send`, on |

<!-- end of the generated part -->

A person switches by sending a line to the node: `flag new-send on`, `flag new-send off`, or `flags` to see them all. These lines and their answers are in [A node](node.md).

## 3. Rules

* <a id="f1"></a>**F1 v1 Off at the start.** Each time a node starts, every flag is off, whatever was on before it stopped.
* <a id="f2"></a>**F2 v1 One flag, one node.** Switching a flag changes no other flag and no other node. It works on a leader, a follower and a candidate, also without a majority. Only such a line or a restart changes a flag.
* <a id="f3"></a>**F3 v1 Done when answered.** After a node answered `ok` to `flag <name> off`, it starts nothing in the new way any more. Only messages that it had already handed over for sending may still arrive. After `ok` to `on`, it does everything in the new way.
* <a id="f4"></a>**F4 v1 At once.** A node answers the lines `flag` and `flags` within 1 second after they arrive, or right after the one piece of work it is busy with, if that takes longer. This also holds under load and without a majority. When all its places are taken it may close the connection without an answer, but never keep out somebody who tries again for 5 seconds.
  *Depends on:* [N5 v2](node.md#n5)
* <a id="f5"></a>**F5 v1 See what is on.** `flags` shows every flag that exists, on or off, as it is at that moment on the node that answers.
* <a id="f6"></a>**F6 v1 Switching loses nothing.** Any flags may be on, on any nodes, and may be switched at any moment and as often as somebody likes: N1, N2 and N3 still hold. So nodes with a flag on and nodes with it off work together, and what a node wrote with a flag on can be read with it off.
  *Depends on:* [F1 v1](#f1), [N1 v1](node.md#n1), [N2 v1](node.md#n2), [N3 v1](node.md#n3)
* <a id="f8"></a>**F8 v1 Switches are on record.** Each time a line changes a flag, the node writes one line with the name and the new state on stderr. A line that changes nothing writes nothing.

## 4. Constraints

* The states of the flags are only in memory. No file changes, neither a new one nor one that already exists.
* A flag never changes in the middle of a piece of work, such as answering one line, handling one message or sending one heartbeat.
* The name of a flag is made of small letters, digits and hyphens. When its behavior is settled, the flag is removed, and its name is never used again.
* A behavior behind a flag sends no message and writes no file that a node without it couldn't read. If it has to, reading comes first, in a release of its own. A flag can't take back what is on a disk.
* This change is not behind a flag itself, because flags can't be switched without it. While every flag is off, a node behaves as before, apart from the new lines.

## 5. When things fail

* <a id="f7"></a>**F7 v1 A wrong line switches nothing.** A name that no flag has, or anything but `on` or `off` after the name, gets `error`, and no flag changes.
  *Depends on:* [N4 v1](node.md#n4)

If the connection breaks before the answer, the flag may or may not have been switched. `flags` tells which, and sending the line again does no harm. If the node crashes, F1 holds: it comes back with everything off.

## 6. Out of scope

* Switching several nodes with one line, switching on at the start, and a switch that remembers its state over a restart.
* Deciding by itself that something looks bad. A program outside the node can do that, with these lines.
* Passwords. Whoever may write to a node may switch its flags.
* The commands that work on a folder without a node, such as `minikv <dir> put K V`. They have no flags. They change only when their own contract says so. For example, `load` reads a time in some of its lines since [E5](cli.md#e5).
* Nodes that run different versions of the program, and going back to an older program.
