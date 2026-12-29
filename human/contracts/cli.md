> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Command line

Page version 2. Part of the [contracts](CONTRACTS.md). Builds on [Store](store.md) and [Disk](disk.md).

## 1. Goal

The `minikv` program. `minikv <dir> <command>` works on the store in the folder `dir`, which it creates if needed.

## 2. Models and calls

<!-- made from cli.toml by scripts/contracts.py, don't edit -->

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> put K V` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop put milk 2` as the first write prints `ok 1` |
| `minikv <dir> del K` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop del milk` as the second write prints `ok 2` |
| `minikv <dir> get K` | the value. Exit code 0, or 1 and nothing if missing | after `put milk 2`, `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | a line `K<tab>V` for each pair, in order. Exit code 0 | with milk and eggs in the store, `minikv shop scan` prints a line for eggs, then one for milk |
| `minikv <dir> count` | how many keys there are, and nothing else. Exit code 0, also for `0` | with milk, milkshake and eggs in the store, `minikv shop count` prints `3` |
| `minikv <dir> count PREFIX` | how many keys start with PREFIX, and nothing else. Exit code 0, also for `0` | with the same three, `minikv shop count milk` prints `2`: milk itself and milkshake |
| `minikv <dir> compact` | `ok <last seq>`. Exit code 0 | after 1,000 writes, `minikv shop compact` prints `ok 1000`, and the log is empty |
| `minikv <dir> load` | reads the lines `put K V`, `del K` and `compact`, and prints `ok <seq>` for each, after a sync. Exit code 0 | the lines `put milk 2` and `del milk`, on a new store, print `ok 1` and `ok 2` |

<!-- end of the generated part -->

## 3. Rules

* <a id="e1"></a>**E1 v1 Acknowledged means durable.** What was printed as `ok` is there after `kill -9` or a power cut.
  *Depends on:* [S4 v1](store.md#s4)
* <a id="e2"></a>**E2 v1 The right number.** `count` prints how many keys the store has, which is the number of pairs that `scan` would print. `count PREFIX` prints how many of them start with exactly the bytes of PREFIX. A key that is PREFIX itself counts. An empty PREFIX counts every key. If no key fits, the number is `0`.
  *Depends on:* [S1 v1](store.md#s1)
* <a id="e3"></a>**E3 v1 Counting changes no answer.** On a store that exists, every command after a `count` answers as it would have without it. So no key or value changes, and the next write gets the number it would have got. A folder that belongs to a node can be counted while the node doesn't run, and the node starts again afterwards. Opening the store may tidy up its files after a crash, as every command does. A folder that can't be written to can't be counted, and gives exit code 3.
  *Depends on:* [S2 v1](store.md#s2), [N2 v1](node.md#n2)

## 4. Constraints

* The program reaches the folder through `minikv::disk::FsDisk`, the [`Disk`](disk.md) for real files.
* The folder comes first in every command, also when it starts a [node](node.md).
  *Decided in:* [decision 4](../decisions/0004-where-the-word-node-goes.md)
* A folder that belongs to a node takes no `put`, `del` or `load`: see [the node's constraints](node.md#4-constraints).
* PREFIX is no pattern: `*` and `?` stand for themselves, and `Milk` doesn't count `milk`. It is one argument, so one with a space in it needs quotes.
* `count` needs no new call of the [store](store.md#2-models-and-calls), and no file gets another form. It may take as much time and memory as `scan`.
* In a folder without a store, `count` makes an empty store and prints `0`, as the other commands do. This is so for a folder that doesn't exist and for one that exists but holds no store.
* While `count` runs, other commands on this folder and a node that starts there are refused with exit code 3, and nothing is written. It is the same with `scan`.
* `count` is not behind a flag, because the commands on a folder [have none](flags.md#6-out-of-scope). The commands that existed before it behave as before.

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

* <a id="e4"></a>**E4 v1 No number instead of a wrong one.** When `count` can't count, it prints nothing on stdout, says why on stderr, and exits with 2 for wrong usage and with 3 for anything else: a damaged store, a disk that fails, or a folder that another process is using, such as a running node. For damage in one place, there is an error and never a wrong number.
  *Depends on:* [S6 v1](store.md#s6)

## 6. Out of scope

Options and settings. Counting the values, their size, or the keys between two others. A line `count` for a running [node](node.md): it gets `error`, like any other wrong line. Clients on other machines talk to a [node](node.md).
