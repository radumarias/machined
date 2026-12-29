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
| `minikv <dir> put K V ttl SECONDS` | the same as for `put`. The key ends that many seconds after it was written. `SECONDS` is a whole number from 1 to 1000000000, in digits. Zeros in front don't matter | after `minikv shop put session anna ttl 1800`, `minikv shop get session` prints `anna` for half an hour, and then nothing |
| `minikv <dir> del K` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop del milk` as the second write prints `ok 2` |
| `minikv <dir> get K` | the value. Exit code 0, or 1 and nothing if missing or ended | after `put milk 2`, `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | a line `K<tab>V` for each pair that hasn't ended, in order. Exit code 0 | with milk and eggs in the store, `minikv shop scan` prints a line for eggs, then one for milk |
| `minikv <dir> compact` | `ok <last seq>`. Exit code 0 | after 1,000 writes, `minikv shop compact` prints `ok 1000`, and the log is empty |
| `minikv <dir> load` | reads the lines `put K V`, `put K V ttl SECONDS`, `del K` and `compact`, and prints `ok <seq>` for each, after a sync. Exit code 0 | the lines `put milk 2` and `del milk`, on a new store, print `ok 1` and `ok 2` |

<!-- end of the generated part -->

## 3. Rules

* <a id="e1"></a>**E1 v1 Acknowledged means durable.** What was printed as `ok` is there after `kill -9` or a power cut.
  *Depends on:* [S4 v1](store.md#s4)
* <a id="e5"></a>**E5 v1 Which lines have a time.** Only a line with a value, one space, `ttl`, one space and the seconds has a time. With `TTL`, with two spaces before the seconds or with a space at the end, the whole text is the value, and the key stays. An empty value is a value too: `put session`, two spaces, `ttl 1800` stores an empty value for 1800 seconds, like the command `put session "" ttl 1800`. But `put a ttl 5` with one space stores `ttl 5`, and `put a see ttl` stores `see ttl`. As a command, only the five words `put K V ttl SECONDS` give a time, so a value in quotes, like `"see ttl 5"`, is kept as it is.
  *Depends on:* [S10 v1](store.md#s10)

## 4. Constraints

* The program reaches the folder through `minikv::disk::FsDisk`, the [`Disk`](disk.md) for real files.
* The folder comes first in every command, also when it starts a [node](node.md).
  *Decided in:* [decision 4](../decisions/0004-where-the-word-node-goes.md)
* A folder that belongs to a node takes no `put`, `del` or `load`: see [the node's constraints](node.md#4-constraints).

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

* <a id="e6"></a>**E6 v1 A time that isn't understood.** If the word for `SECONDS` is anything but a whole number from 1 to 1000000000 in digits, `put` exits with 2, prints nothing on stdout and changes nothing. In `load`, such a line stops the program the same way. The lines before it stay done. Zeros in front don't matter: `0060` is 60 seconds. `0` and `000` are wrong.
  *Depends on:* [S14 v1](store.md#s14)

## 6. Out of scope

Options and settings, and showing which keys have a time. What `scan` prints can't be loaded as it is, and it doesn't show times. If you turn it into `put` lines, the keys never end. A value that ends in `ttl` and one more word is then read as a time, or stops `load`. Store such a value with the command `put` and quotes. Clients on other machines talk to a [node](node.md).
