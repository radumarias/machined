> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Store

Page version 2. Part of the [contracts](CONTRACTS.md). Builds on [Codec](codec.md) and [Disk](disk.md).

## 1. Goal

Keep keys and values on a disk, so that nothing that was reported as saved is ever lost, and damage is reported instead of hidden.

## 2. Models and calls

<!-- made from store.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Store {
    keys and values, sorted by key
    the number of the last write
    open(a disk)
    repair(a disk)
    get(a key)
    put(a key, a value)
    delete(a key)
    write(a list of puts and deletes)
    sync()
    compact()
    scan(the first key, optionally the key to stop before)
    last_seq()
    into_disk()
  }
  Store --> Disk : keeps its files on
  Store --> Error : can answer with
  class Error {
    <<one of>>
    Invalid
    Corrupt
    Io
    Poisoned
  }
```

**Store:** A sorted map from keys to values that survives a crash. Every write gets a number.

| Part | What it is |
|---|---|
| `pairs` | keys and values, sorted by key |
| `last write` | the number of the last write |

**Error:** Why a call was refused.

| One of | When |
|---|---|
| `Invalid` | The caller asked for something that can't be stored. Nothing changed. |
| `Corrupt` | What is on the disk is not what was written. |
| `Io` | The disk failed. A write may or may not be there. |
| `Poisoned` | The disk failed before this call. Open the store again. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Store.open` | a disk | the store as its files have it | Corrupt, Io | on an empty disk: a store with no pairs, last write 0 |
| `Store.repair` | a disk | the store with every write up to the first one that can't be read, also when `open` answers Corrupt. The files as they were stay on the disk, under other names | Io | ten writes, and the seventh is damaged: a store with writes 1 to 6, last write 6 |
| `Store.get` | a key | its value, or nothing if the key isn't there | none | after `put milk 2`, `get milk` gives `2` |
| `Store.put` | a key, a value | the number of this write | Invalid, Poisoned, Io | the first `put milk 2` gives 1 |
| `Store.delete` | a key | the number of this write, also when the key wasn't there | Invalid, Poisoned, Io | `delete milk` as the second write gives 2 |
| `Store.write` | a list of puts and deletes | one number for the whole list | Invalid, Poisoned, Io | `[put milk 3, delete eggs]` gives 3, and both happened |
| `Store.sync` | nothing | nothing. Every write so far is now durable | Poisoned, Io | `put milk 2`, `sync`, power cut, `open`: milk is there |
| `Store.compact` | nothing | nothing. Every write so far is now durable, and the log is empty | Poisoned, Io | 1,000 writes to `milk`, then `compact`: the files hold one pair |
| `Store.scan` | the first key, optionally the key to stop before | the pairs in between, in order | none | with a, b and c in the store, `scan a c` gives a and b |
| `Store.last_seq` | nothing | the number of the last write, 0 when there is none | none | after two writes: 2 |
| `Store.into_disk` | nothing | the disk. The store is gone | none | used by tests, to look at the files |

<!-- end of the generated part -->

Keys and values are bytes. The examples show them as words.

## 3. Rules

* <a id="s1"></a>**S1 v1 Same answers.** With no crash, every call answers as the reference store does.
* <a id="s2"></a>**S2 v1 Numbering.** Each accepted write gets the next `seq`, from 1, with no gaps, also after a reopen or a compaction. A rejected write uses none.
* <a id="s3"></a>**S3 v1 Crash.** After a crash and reopen, the state is exactly the first `p` writes for some `p`, with `last_seq() == p`. No write is half there.
  *Depends on:* [the disk's crash rules](disk.md)
* <a id="s4"></a>**S4 v1 Durable.** That `p` is at least the `last_seq` at the last `sync` that returned `Ok`.
  *Depends on:* [S3 v1](#s3)
  *Decided in:* [decision 5](../decisions/0005-a-failed-sync-and-a-warm-restart.md), [decision 7](../decisions/0007-the-same-mistake-in-the-store.md)
* <a id="s5"></a>**S5 v1 All or nothing.** A batch is one write: all its operations are there, or none. An empty batch, or one with an invalid operation or too much data, is `Invalid` and changes nothing.
  *Depends on:* [C6 v1](codec.md#c6)
* <a id="s8"></a>**S8 v1 Compaction.** `compact` changes no answer, keeps `last_seq`, makes all accepted writes durable, and leaves the `wal` file empty. A crash at any point inside it obeys S3 and S4.
  *Depends on:* [S3 v1](#s3), [S4 v1](#s4)

## 4. Constraints

The log is the file `wal`: one frame per write, each holding one `Record`. Other file names are the author's choice, except these:

* The files that `repair` sets aside are named `<old name>.damaged-<n>`, for example `wal.damaged-1`. `n` is the smallest number from 1 that no file set aside earlier has, and all files of one repair get the same.
* Nothing in `minikv` reads, changes or removes a file that was set aside. A person may delete it.
* `repair` needs free space for a second copy of the store. It uses the same layout as before, so a program from before this change can read a repaired store.
* `repair` is not behind a flag. Flags belong to a running node, and nothing changes until somebody calls it.

## 5. When things fail

* <a id="s6"></a>**S6 v1 Damage is reported.** If any byte of the synced log was damaged, `open` returns `Corrupt`. It never drops synced writes silently. This holds for damage in one place: if two files are damaged at once, `open` may miss it.
  *Depends on:* [C4 v1](codec.md#c4)
  *Decided in:* [decision 1](../decisions/0001-a-cut-log-is-damage.md), [decision 6](../decisions/0006-one-fault-at-a-time.md)
* <a id="s7"></a>**S7 v1 Failed disk.** After any disk call fails, every later `put`, `delete`, `write`, `sync` and `compact` returns `Poisoned` until the store is reopened. Reads may go on.
* <a id="s9"></a>**S9 v1 Any log.** `open` never panics, whatever bytes the files hold.
  *Depends on:* [C2 v1](codec.md#c2)
* <a id="s10"></a>**S10 v1 Repair keeps the start.** After `repair` the state is exactly the first `p` writes, with `last_seq() == p`, and `p` is the largest number for which every write from 1 to `p` can still be read. This holds whatever bytes the files hold. A write can be read if it is undamaged in the log, or if a compaction put it into its file and that whole file is undamaged. The writes after `p` count as never made: the next write gets `p + 1`, and S2, S3 and S4 go on from `p`.
  *Depends on:* [C4 v1](codec.md#c4), [S2 v1](#s2), [S3 v1](#s3), [S4 v1](#s4)
* <a id="s11"></a>**S11 v1 Repair destroys nothing.** If `open` returns `Corrupt`, then after `repair` every file that the store had, damaged or not, is there byte for byte as it was, under its name with `.damaged-<n>` added. Files that were set aside earlier stay as they are.
  *Depends on:* [S6 v1](#s6)
* <a id="s12"></a>**S12 v1 Repair leaves a good store alone.** If `open` would take the store, `repair` does what `open` does and nothing else, and sets no file aside. So if the last program that used the store ended normally, no file changes.
* <a id="s13"></a>**S13 v1 Repair can be interrupted.** After `repair` returned the store, a crash takes nothing back. If a crash or a failed disk stops `repair` at any moment, `open` afterwards returns `Corrupt` as before, or gives the store that S10 promises, and never anything else. Every file from before is there as a whole, under its old name or set aside, and a further `repair` ends with the same `p`.
  *Depends on:* [the disk's crash rules](disk.md), [S10 v1](#s10), [S11 v1](#s11)

## 6. Out of scope

Several programs that open the same folder at once, transactions over more than one call, and encryption.

For `repair`: saving single pairs from a damaged compaction, saving writes that come after the first unreadable one, files that the disk can't read at all (that is `Io`, and nothing changes), and damage in two places that `open` doesn't notice ([S6](#s6)).
