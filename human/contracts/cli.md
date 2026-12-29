> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Command line

Page version 2. Part of the [contracts](CONTRACTS.md). Builds on [Store](store.md) and [Disk](disk.md).

## 1. Goal

The `minikv` program. `minikv <dir> <command>` works on the store in the folder `dir`, which it creates if needed. Only `repair` doesn't create it.

## 2. Models and calls

<!-- made from cli.toml by scripts/contracts.py, don't edit -->

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> put K V` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop put milk 2` as the first write prints `ok 1` |
| `minikv <dir> del K` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop del milk` as the second write prints `ok 2` |
| `minikv <dir> get K` | the value. Exit code 0, or 1 and nothing if missing | after `put milk 2`, `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | a line `K<tab>V` for each pair, in order. Exit code 0 | with milk and eggs in the store, `minikv shop scan` prints a line for eggs, then one for milk |
| `minikv <dir> compact` | `ok <last seq>`. Exit code 0 | after 1,000 writes, `minikv shop compact` prints `ok 1000`, and the log is empty |
| `minikv <dir> repair` | `ok <seq>`, the last write that is in the store now. A damaged store works again, with every write up to the first one that can't be read. A store that is fine stays as it is. If files were set aside, a line on stderr says so. Exit code 0, or 3 if there is no store | ten writes, then the seventh is damaged on the disk: `minikv shop repair` prints `ok 6`, and `get` and `put` work again |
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
* `repair` also works on a folder that belongs to a node, while the node is stopped. It repairs the store in it and never touches the node's own files, `raft` and `raft.synced`. The writes it gave up come back from there when the node runs again.
* If `repair` set files aside, it prints one line on stderr. On a store that is fine it prints none ([S20](store.md#s20)). The line is one of these, with the real numbers, and with `write was` for a single one:
  * `minikv: files were set aside with the number 1, and at least 4 writes were given up`
  * `minikv: files were set aside with the number 1, and minikv can't tell whether writes are missing`
* On a store that is fine, `repair` only reports the last write it can read. This `ok` doesn't make that write any safer than it was. When `repair` did set files aside, its `ok` promises as much as the `ok` of `put`.

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

A damaged store is a store error for every command except `repair`. What `repair` keeps, sets aside and says is in the rules [S16 to S21](store.md#s16) of the store. It may give up writes that were once printed as `ok`: E1 is about a stopped program and a power cut, not about damage.
If the disk fails, `repair` exits with 3 like the others, and can be run again.

If the folder doesn't exist, or holds no store, `repair` prints a message on stderr, exits with 3 and makes nothing, not even the folder ([S21](store.md#s21)).

## 6. Out of scope

Options and settings. Clients on other machines talk to a [node](node.md).
