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
    for some keys, the moment they end
    the number of the last write
    open(a disk)
    open_with_clock(a disk, a clock)
    get(a key)
    put(a key, a value)
    put_ttl(a key, a value, for how many seconds)
    delete(a key)
    write(a list of puts, with or without an end, and deletes)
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
| `ends` | for some keys, the moment they end |
| `last write` | the number of the last write |

**Error:** Why a call was refused.

| One of | When |
|---|---|
| `Invalid` | The caller asked for something that can't be stored. Nothing changed. |
| `Corrupt` | What is on the disk is not what was written. |
| `Io` | The disk failed. A write may or may not be there. |
| `Poisoned` | The disk failed before this call. Open the store again. |

| Fixed number | Value | What for |
|---|---:|---|
| `MAX_TTL` | 1,000,000,000 | The most seconds a key can be given to live: about 31 years. For longer, give it no time. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Store.open` | a disk | the store as its files have it | Corrupt, Io | on an empty disk: a store with no pairs, last write 0 |
| `Store.open_with_clock` | a disk, a clock | the same as `open`, but this clock says what time it is. `open` asks the computer's clock | Corrupt, Io | a test opens a store with a clock that it can move, and doesn't have to wait for half an hour |
| `Store.get` | a key | its value, or nothing if the key isn't there or has ended | none | after `put milk 2`, `get milk` gives `2` |
| `Store.put` | a key, a value | the number of this write | Invalid, Poisoned, Io | the first `put milk 2` gives 1 |
| `Store.put_ttl` | a key, a value, for how many seconds | the number of this write. The key ends that many seconds from now | Invalid, Poisoned, Io | `put session anna` for 1800 seconds at 12:00: at 12:29 `get session` gives `anna`, at 12:30 nothing |
| `Store.delete` | a key | the number of this write, also when the key wasn't there | Invalid, Poisoned, Io | `delete milk` as the second write gives 2 |
| `Store.write` | a list of puts, with or without an end, and deletes | one number for the whole list | Invalid, Poisoned, Io | `[put milk 3, delete eggs]` gives 3, and both happened |
| `Store.sync` | nothing | nothing. Every write so far is now durable | Poisoned, Io | `put milk 2`, `sync`, power cut, `open`: milk is there |
| `Store.compact` | nothing | nothing. Every write so far is now durable, the log is empty, and keys that have ended are gone from the files | Poisoned, Io | 1,000 writes to `milk`, then `compact`: the files hold one pair |
| `Store.scan` | the first key, optionally the key to stop before | the pairs in between that haven't ended, in order | none | with a, b and c in the store, `scan a c` gives a and b |
| `Store.last_seq` | nothing | the number of the last write, 0 when there is none | none | after two writes: 2 |
| `Store.into_disk` | nothing | the disk. The store is gone | none | used by tests, to look at the files |

<!-- end of the generated part -->

Keys and values are bytes. The examples show them as words. A clock answers with the milliseconds since the start of 1970, UTC. The store asks it anew for each call that needs the time.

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
* <a id="s10"></a>**S10 v1 Ends on time.** A key put for `n` seconds is there for `n` seconds from the moment of the `put_ttl`, and from then on `get`, `scan` and `count` answer as if it had been deleted at that moment. To the millisecond, by the store's clock. A put with an end inside a `write` names the moment itself, and that can be any moment. If it has passed already, the key isn't there afterwards. Ending is no write: it uses no number and doesn't change `last_seq`. A key whose time is over is gone. That is not a lost write. So what S1, S3, S5, S8 and E1 say about the state is meant for the moment when somebody asks, and the reference store in S1 follows the same times.
  *Depends on:* [S1 v1](#s1), [S2 v1](#s2), [S3 v1](#s3), [S5 v1](#s5), [S8 v1](#s8), [E1 v1](cli.md#e1)
* <a id="s11"></a>**S11 v1 The last write counts.** Each write to a key replaces its value and its time. After `put` without a time the key doesn't end. After a new `put_ttl` only the new time counts. When a key has ended, an older value never comes back, also not after a reopen or a compaction.
  *Depends on:* [S10 v1](#s10)
* <a id="s12"></a>**S12 v1 The moment stays.** The moment at which a key ends is saved with the write, in the same step. A crash, a reopen or a compaction doesn't move it, and time goes on while no program has the store open.
  *Depends on:* [S3 v1](#s3), [S4 v1](#s4), [S8 v1](#s8)
* <a id="s13"></a>**S13 v1 Room comes back.** After `compact`, the files that the store itself uses hold nothing of a key that had ended before `compact` began: not its name and not its value. Copies that somebody set aside are not meant.
  *Depends on:* [S8 v1](#s8), [S10 v1](#s10)
* <a id="s15"></a>**S15 v1 Old files.** A store from before there were times opens as it is, and none of its keys ends. As long as nobody gives a key a time, the files are byte for byte what they were before this change.

## 4. Constraints

* The log is the file `wal`: one frame per write, each holding one `Record`. Other file names are the author's choice.
* The store trusts its clock. If somebody sets the clock forward, keys end early. If somebody sets it back, they end that much later, and a key that has ended can be there again until the next `compact`. If the clock is ahead when `compact` runs, keys that look ended are gone for good, even if the clock is corrected later.
* Until the next `compact`, the files still hold what has ended. Nothing runs `compact` by itself.
* Once a key with a time is written, the program from before refuses the folder. It loses nothing. Use the newer program again, or wait until all such keys are gone and run `compact` with the newer program before you go back.
* This change is not behind a flag, because the commands on a folder have none ([Flags](flags.md#6-out-of-scope)). Whoever never gives a key a time gets the old behavior and the old files.

## 5. When things fail

* <a id="s6"></a>**S6 v1 Damage is reported.** If any byte of the synced log was damaged, `open` returns `Corrupt`. It never drops synced writes silently, except the last ones if a power cut took the note of them. This holds for damage in one place: if two files are damaged at once, `open` may miss it.
  *Depends on:* [C4 v1](codec.md#c4)
  *Decided in:* [decision 1](../decisions/0001-a-cut-log-is-damage.md), [decision 6](../decisions/0006-one-fault-at-a-time.md)
* <a id="s7"></a>**S7 v1 Failed disk.** After any disk call fails, every later `put`, `delete`, `write`, `sync` and `compact` returns `Poisoned` until the store is reopened. Reads may go on.
* <a id="s9"></a>**S9 v1 Any log.** `open` never panics, whatever bytes the files hold.
  *Depends on:* [C2 v1](codec.md#c2)
* <a id="s14"></a>**S14 v1 A time that can't be.** `put_ttl` with 0 seconds or more than `MAX_TTL` is `Invalid`. Nothing changes and no number is used.
  *Depends on:* [S2 v1](#s2)

## 6. Out of scope

Asking how long a key still has, changing the time of a key without writing its value, and acting on the moment when a key ends. Several programs that open the same folder at once, transactions over more than one call, and encryption.
