> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Command line

Page version 5. Part of the [contracts](CONTRACTS.md). Builds on [Store](store.md) and [Disk](disk.md).

## 1. Goal

The `minikv` program. `minikv <dir> <command>` works on the store in the folder `dir`, which it creates if needed. Only `repair` doesn't create it.

## 2. Models and calls

<!-- made from cli.toml by scripts/contracts.py, don't edit -->

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> put K V` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop put milk 2` as the first write prints `ok 1` |
| `minikv <dir> put K V ttl SECONDS` | the same as for `put`. The key ends that many seconds after it was written. `SECONDS` is a whole number from 1 to 1000000000, in digits. Zeros in front don't matter | after `minikv shop put session anna ttl 1800`, `minikv shop get session` prints `anna` for half an hour, and then nothing |
| `minikv <dir> del K` | `ok <seq>`, after a sync. Exit code 0 | `minikv shop del milk` as the second write prints `ok 2` |
| `minikv <dir> get K` | the value. Exit code 0, or 1 and nothing if missing or ended | after `put milk 2`, `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | a line `K<tab>V` for each pair that hasn't ended, in order. Exit code 0 | with milk and eggs in the store, `minikv shop scan` prints a line for eggs, then one for milk |
| `minikv <dir> count` | how many keys there are, and nothing else. Exit code 0, also for `0` | with milk, milkshake and eggs in the store, `minikv shop count` prints `3` |
| `minikv <dir> count PREFIX` | how many keys start with PREFIX, and nothing else. Exit code 0, also for `0` | with the same three, `minikv shop count milk` prints `2`: milk itself and milkshake |
| `minikv <dir> compact` | `ok <last seq>`. Exit code 0 | after 1,000 writes, `minikv shop compact` prints `ok 1000`, and the log is empty |
| `minikv <dir> repair` | `ok <seq>`, the last write that is in the store now. A damaged store works again, with every write up to the first one that can't be read. A store that is fine stays as it is. If files were set aside, a line on stderr says so. Exit code 0, or 3 if there is no store | ten writes, then the seventh is damaged on the disk: `minikv shop repair` prints `ok 6`, and `get` and `put` work again |
| `minikv <dir> load` | reads the lines `put K V`, `put K V ttl SECONDS`, `del K` and `compact`, and prints `ok <seq>` for each, after a sync. Exit code 0 | the lines `put milk 2` and `del milk`, on a new store, print `ok 1` and `ok 2` |

<!-- end of the generated part -->

## 3. Rules

* <a id="e1"></a>**E1 v1 Acknowledged means durable.** What was printed as `ok` is there after `kill -9` or a power cut.
  *Depends on:* [S4 v1](store.md#s4)
* <a id="e2"></a>**E2 v1 The right number.** `count` prints how many keys the store has, which is the number of pairs that `scan` would print. `count PREFIX` prints how many of them start with exactly the bytes of PREFIX. A key that is PREFIX itself counts. An empty PREFIX counts every key. If no key fits, the number is `0`.
  *Depends on:* [S1 v1](store.md#s1)
* <a id="e3"></a>**E3 v1 Counting changes no answer.** On a store that exists, every command after a `count` answers as it would have without it. So no key or value changes, and the next write gets the number it would have got. A folder that belongs to a node can be counted while the node doesn't run, and the node starts again afterwards. Opening the store may tidy up its files after a crash, as every command does. A folder that can't be written to can't be counted, and gives exit code 3.
  *Depends on:* [S2 v1](store.md#s2), [N2 v1](node.md#n2)
* <a id="e5"></a>**E5 v2 Which lines have a time.** Only a line with a value, one space, `ttl`, one space and the seconds has a time. With `TTL`, with two spaces before the seconds or with a space after them, the whole text is the value, and the key stays. If a value, `ttl` and one space stand there and nothing follows, the seconds are missing, and [E6](#e6) applies. An empty value is a value too: `put session`, two spaces, `ttl 1800` stores an empty value for 1800 seconds, like the command `put session "" ttl 1800`. But `put a ttl 5` with one space stores `ttl 5`, and `put a see ttl` stores `see ttl`. As a command, only the five words `put K V ttl SECONDS` give a time, so a value in quotes, like `"see ttl 5"`, is kept as it is.
  *Depends on:* [S10 v1](store.md#s10)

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
* `repair` also works on a folder that belongs to a node, while the node is stopped. It repairs the store in it and never touches the node's own files, `raft` and `raft.synced`. The writes it gave up come back from there when the node runs again.
* If `repair` set files aside, it prints one line on stderr. On a store that is fine it prints none ([S20](store.md#s20)). The line is one of these, with the real numbers, and with `write was` for a single one:
  * `minikv: files were set aside with the number 1, and at least 4 writes were given up`
  * `minikv: files were set aside with the number 1, and minikv can't tell whether writes are missing`
  * `minikv: files were set aside with the number 1, and minikv can't tell whether writes are missing; it may only have been a power cut`
  They go to stderr. Stdout still has `ok <number>`, and the exit code is 0.
* If `repair` fails after it set files aside, it prints one line on stderr and nothing on stdout, and exits with 3. After the error, the line says the same and what to do, for example `minikv: I/O error: no space left; files were set aside with the number 1, and at least 4 writes were given up; run repair again`.
* On a store that is fine, `repair` only reports the last write it can read. This `ok` doesn't make that write any safer than it was. When `repair` did set files aside, its `ok` promises as much as the `ok` of `put`.

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

* <a id="e4"></a>**E4 v1 No number instead of a wrong one.** When `count` can't count, it prints nothing on stdout, says why on stderr, and exits with 2 for wrong usage and with 3 for anything else: a damaged store, a disk that fails, or a folder that another process is using, such as a running node. For damage in one place, there is an error and never a wrong number.
  *Depends on:* [S6 v1](store.md#s6)
* <a id="e6"></a>**E6 v1 A time that isn't understood.** If the word for `SECONDS` is anything but a whole number from 1 to 1000000000 in digits, `put` exits with 2, prints nothing on stdout and changes nothing. In `load`, such a line stops the program the same way. The lines before it stay done. Zeros in front don't matter: `0060` is 60 seconds. `0` and `000` are wrong.
  *Depends on:* [S14 v1](store.md#s14)

A damaged store is a store error for every command except `repair`. What `repair` keeps, sets aside and says is in the rules [S16 to S21](store.md#s16) of the store. It may give up writes that were once printed as `ok`: E1 is about a stopped program and a power cut, not about damage.
If the disk fails, `repair` exits with 3 like the others, and can be run again.

If the folder doesn't exist, or holds no store, `repair` prints a message on stderr, exits with 3 and makes no store, and not even the folder. In a folder that exists, an empty file `lock` may stay behind ([S21](store.md#s21)).

## 6. Out of scope

Options and settings, and showing which keys have a time. What `scan` prints can't be loaded as it is, and it doesn't show times. If you turn it into `put` lines, the keys never end. A value that ends in `ttl` and one more word is then read as a time, or stops `load`. Store such a value with the command `put` and quotes. Counting the values, their size, or the keys between two others. A line `count` for a running [node](node.md): it gets `error`, like any other wrong line. Clients on other machines talk to a [node](node.md).
