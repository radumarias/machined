> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Command line

Page version 1. Part of the [contracts](CONTRACTS.md). Builds on [Store](store.md) and [Disk](disk.md).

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
| `minikv <dir> compact` | `ok <last seq>`. Exit code 0 | after 1,000 writes, `minikv shop compact` prints `ok 1000`, and the log is empty |
| `minikv <dir> load` | reads the lines `put K V`, `del K` and `compact`, and prints `ok <seq>` for each, after a sync. Exit code 0 | the lines `put milk 2` and `del milk`, on a new store, print `ok 1` and `ok 2` |

<!-- end of the generated part -->

## 3. Rules

* <a id="e1"></a>**E1 v1 Acknowledged means durable.** What was printed as `ok` is there after `kill -9` or a power cut.
  *Depends on:* [S4 v1](store.md#s4)

## 4. Constraints

* The program reaches the folder through `minikv::disk::FsDisk`, the [`Disk`](disk.md) for real files.
* The folder comes first in every command, also when it starts a [node](node.md).
  *Decided in:* [decision 4](../decisions/0004-where-the-word-node-goes.md)
* A folder that belongs to a node takes no `put`, `del` or `load`: see [the node's constraints](node.md#4-constraints).

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

## 6. Out of scope

Options and settings. Clients on other machines talk to a [node](node.md).
