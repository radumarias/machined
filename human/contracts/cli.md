> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Command line

Page version 7. Part of the [contracts](CONTRACTS.md). Builds on [Store](store.md) and [Disk](disk.md).

## 1. Goal

The `minikv` program. `minikv <dir> <command>` works on the store in the folder `dir`, which it creates if needed. Only `repair` and `backup` don't create it.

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
| `minikv <dir> backup FOLDER` | `ok <seq>`, the last write in the copy. FOLDER is a store of its own now, with exactly what the first one had at that moment, read back and compared. Nothing may have the name FOLDER before. Exit code 0 | after ten writes, `minikv shop backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get milk` prints what `shop` has |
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
* <a id="e7"></a>**E7 v1 Ok means a whole copy.** `backup FOLDER` prints `ok <n>` only when the whole copy is at FOLDER, was read back and is the same as the store, and is durable, with the name of the folder. From then on a `kill -9` or a power cut takes nothing away from it. `scan` prints there what it would have printed for `<dir>` at that moment, `n` is the number of the last write in both, and every command that works on a folder works on the copy as on any other store.
  *Depends on:* [E1 v1](#e1), [S22 v1](store.md#s22), [S23 v1](store.md#s23), [S26 v1](store.md#s26)
* <a id="e8"></a>**E8 v1 The original stays.** Whether `backup` ends well or not, every command on `<dir>` answers afterwards as it would have without it, `repair` included, and the next write gets the number it would have got. On a store that is fine, opening it may tidy up its files after a crash, as every command does. On any other, no file changes ([E11](#e11)).
  *Depends on:* [S22 v1](store.md#s22), [S25 v2](store.md#s25), [N2 v1](node.md#n2)
* <a id="e12"></a>**E12 v1 A copy is private.** From its first moment, only the user who ran `backup` may open the folder of the copy, and an administrator, who can open everything. The permissions of `<dir>` don't matter. So nobody who couldn't open the store can open the copy. On a disk that can't keep permissions, such as FAT, the copy is made all the same, and this doesn't hold there.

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
* FOLDER is a path like any other. If it doesn't start with `/`, it is meant from the folder in which the command is run, and not from `<dir>`. A slash at the end doesn't count.
* The disk with the copy needs room for one copy. FOLDER itself can't be the place where a disk is mounted, only a new name in it.
* `backup` makes FOLDER, but not the folder it is in. If that one isn't there, the disk is probably not connected.
* What `backup` reads back can come from the computer's memory and not from the disk itself. So it finds a wrong, short or missing file, but not a disk that says "written" and then loses it ([the store](store.md#4-constraints)).
* `backup` doesn't check that the copy is on another disk, and gives no warning about it. If `/mnt/usb` is there as a plain folder and no disk is connected, the copy is made in it.
* **USB disks:** many are formatted with FAT or exFAT. There a power cut in the wrong moment can leave something else at FOLDER than nothing or the whole copy ([the disk](disk.md#4-constraints)). So after a power cut, trust a copy on such a disk only if you saw its `ok`. These disks don't keep permissions either: whoever has the disk can read the copy ([E12](#e12)).
* In the instant between making the working folder and taking it, another command could be first there. Then `backup` fails.
* A `backup` that is stopped leaves its working folder behind, and an old one is never removed. Delete it yourself. If you run `repair` on it, you may get an empty store that works.
* While `backup` runs, other commands on `<dir>` and a node that starts there are refused with exit code 3, and nothing is written. It is the same with `scan`, but `backup` takes as long as the other disk needs.
* Like every command, `backup` needs to write to `<dir>`, at least the file `lock`. A folder that can't be written to can't be copied, and gives exit code 3.
* `backup` refuses a store whose end can't be read, even if the other commands take it and cut that end off without a word ([S18](store.md#s18)). After a power cut that can be a harmless store. `repair` settles it. But if another command was first, the end is already gone, and `backup` can't tell.
* `backup` works on a folder that belongs to a node while the node is stopped. It copies the store in it, and not the node's own files. A node writes to its log first, and its store gets the write a moment later. So after a power cut, or if you stop a node while somebody writes, the store can be behind the log, and `backup` refuses ([E13](#e13)). To catch up, the node needs more than half of all nodes running. What is only in the log may include a write that was never answered with `ok`. `backup` can't tell and refuses then too.
* **A node that was switched off, cut off or slower while the others went on can't know what it missed.** `backup` can't know it either and gives no warning: its `ok` is about this node only. So before you copy a node, let it run together with the others until it has caught up, and stop it while nobody writes.
* The copy of a node's store is a plain store: it takes `put`, `del` and `load`, and no node starts on it ([N5](node.md#n5)).
* `backup` adds `.unfinished` to the name while it works, and most disks take names of up to 255 bytes. So a name of more than 240 bytes can be too long for it. Then it exits with 3 and makes nothing. Take a shorter one.
* The copy also has an empty file `lock`, as every store has after its first command.
* `backup` is no line for `load`, and it is not behind a flag, because the commands on a folder [have none](flags.md#6-out-of-scope). The commands that existed before it behave as before.

## 5. When things fail

Wrong usage exits with 2, a store error with 3 and a message on stderr.

* <a id="e4"></a>**E4 v1 No number instead of a wrong one.** When `count` can't count, it prints nothing on stdout, says why on stderr, and exits with 2 for wrong usage and with 3 for anything else: a damaged store, a disk that fails, or a folder that another process is using, such as a running node. For damage in one place, there is an error and never a wrong number.
  *Depends on:* [S6 v1](store.md#s6)
* <a id="e6"></a>**E6 v1 A time that isn't understood.** If the word for `SECONDS` is anything but a whole number from 1 to 1000000000 in digits, `put` exits with 2, prints nothing on stdout and changes nothing. In `load`, such a line stops the program the same way. The lines before it stay done. Zeros in front don't matter: `0060` is 60 seconds. `0` and `000` are wrong.
  *Depends on:* [S14 v1](store.md#s14)
* <a id="e9"></a>**E9 v1 Nothing or the whole copy.** `backup` works in a folder of its own next to FOLDER. That one is called `FOLDER.unfinished`, or `FOLDER.unfinished-2`, `FOLDER.unfinished-3` and so on if the names before are taken. When the copy is whole, this folder gets the name FOLDER in one step. So at every moment, also after a `kill -9`, `backup` has made either nothing at FOLDER, or the whole copy. After a power cut this is so on a disk that renames a folder in one step ([the disk](disk.md#4-constraints)). While `backup` runs, every other command is refused in its working folder with exit code 3.
  If `backup` fails, it prints nothing on stdout, says why on stderr and exits with 3. It removes what it made. If it can't, the message names the folder that stayed behind. If something fails only after the copy got the name FOLDER, the whole copy stays there, and the message says so: without an `ok`, a power cut could still take it away.
  If `backup` is stopped, its working folder stays behind. Every command except `repair` refuses it with exit code 3 as long as a part of the copy is missing. Only if it was stopped before the first file of the copy, they take it for a folder without a store.
  *Depends on:* [S23 v1](store.md#s23)
* <a id="e10"></a>**E10 v1 Nothing is overwritten.** If there is anything with the name FOLDER when `backup` starts, whether a file, a link or a folder, and also an empty one, `backup` names it on stderr, exits with 3 and makes nothing. An unfinished folder from an earlier `backup` is never in the way: the next `backup` to FOLDER works, and leaves the old one exactly as it was. `backup` changes and removes nothing that it didn't make in the same run, with one exception: if somebody makes an empty folder with the name FOLDER while it runs, the copy may take its place. If anything else gets that name meanwhile, `backup` fails and leaves it as it is.
* <a id="e11"></a>**E11 v2 When there is no copy.** In these cases `backup` says why on stderr, exits with 3 and makes nothing, neither at FOLDER nor next to it, nor `<dir>`:
  - `<dir>` doesn't exist or holds no store.
  - The store isn't fine, so that `repair` would set files aside. The message says to run `repair` first. This holds for damage in one place, as in [E4](#e4).
  - Another process is using the store, such as a running node. The message says that it is in use.
  - The folder that FOLDER would be in doesn't exist, or holds a store, whichever one it is.
  - FOLDER would be anywhere inside `<dir>`.
  A folder holds a store if one of the files `wal`, `wal.synced` and `snapshot` is in it. A folder with one of these names, such as an earlier copy called `snapshot`, doesn't count.
  In a `<dir>` that holds a store, an empty file `lock` may stay behind. [E13](#e13) has two more cases, for the folder of a node.
  *Depends on:* [S6 v1](store.md#s6), [S25 v2](store.md#s25)
* <a id="e13"></a>**E13 v1 No copy of a node that is behind its own log.** A `<dir>` with a file `raft` or `raft.synced` belongs to a node, and `raft` is the node's log. In these two cases `backup` says why on stderr, exits with 3, makes nothing, and changes neither of the two files:
  - The log goes on after the last write in the store. The message gives the number of the last entry in the log and of the last write in the store. It says to start the node again together with the others, let it catch up, stop it while nobody writes, and run `backup` again. It also says that `scan` still shows what the store has, if the others are gone for good.
  - The log is damaged, or one of the two files is missing. The message says that the node's log can't be read, and that `scan` still shows what the store has. This holds for damage in one place, as in [E4](#e4).
  If the store isn't fine, [E11](#e11) comes first, and the message says to run `repair`.
  An `ok` only means that this node's own log has no more than the copy. It says nothing about writes that never reached this node.
  *Depends on:* [E11 v2](#e11), [N2 v1](node.md#n2), [R7 v1](raft.md#r7)

A damaged store is a store error for every command except `repair`. What `repair` keeps, sets aside and says is in the rules [S16 to S21](store.md#s16) of the store. It may give up writes that were once printed as `ok`: E1 is about a stopped program and a power cut, not about damage.
If the disk fails, `repair` exits with 3 like the others, and can be run again.

If the folder doesn't exist, or holds no store, `repair` prints a message on stderr, exits with 3 and makes no store, and not even the folder. In a folder that exists, an empty file `lock` may stay behind ([S21](store.md#s21)).

## 6. Out of scope

Options and settings, and showing which keys have a time. For `backup`: a copy of a node that is running, a copy of only what is new, and a command that brings a copy back. The copy is a store, so use it where it is. What `scan` prints can't be loaded as it is, and it doesn't show times. If you turn it into `put` lines, the keys never end. A value that ends in `ttl` and one more word is then read as a time, or stops `load`. Store such a value with the command `put` and quotes. Counting the values, their size, or the keys between two others. A line `count` for a running [node](node.md): it gets `error`, like any other wrong line. Clients on other machines talk to a [node](node.md).
