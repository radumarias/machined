> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Store

Page version 9. Part of the [contracts](CONTRACTS.md). Builds on [Codec](codec.md) and [Disk](disk.md).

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
    is_fine(a disk)
    repair(a disk)
    get(a key)
    put(a key, a value)
    put_ttl(a key, a value, for how many seconds)
    delete(a key)
    write(a list of puts, with or without an end, and deletes)
    sync()
    compact()
    backup(another disk, without a store)
    scan(the first key, optionally the key to stop before)
    last_seq()
    into_disk()
  }
  Store --> Disk : keeps its files on
  Store --> Error : can answer with
  Store --> SetAside : repair can answer with
  class SetAside {
    the number at the end of the names of the files that were set aside
    how many writes at least were given up, or nothing if it cant tell whether writes are missing
    whether it may only have been a power cut nothing was broken but some entries of the note in wal.synced, and not all of them
  }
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

**SetAside:** What `repair` did to a store that was not fine.

| Part | What it is |
|---|---|
| `number` | the number at the end of the names of the files that were set aside |
| `given_up` | how many writes at least were given up, or nothing if it can't tell whether writes are missing |
| `perhaps_power_cut` | whether it may only have been a power cut: nothing was broken but some entries of the note in `wal.synced`, and not all of them |

**Error:** Why a call was refused.

| One of | When |
|---|---|
| `Invalid` | The caller asked for something that can't be stored, wants to repair a store that isn't there, or wants a copy on a disk that has a store already. Nothing changed. |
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
| `Store.is_fine` | a disk | yes or no: whether the store there is fine, so that `repair` would set no file aside. No if there is no store. It changes nothing | Io | ten writes, and the seventh is damaged: no. After `repair`: yes. An empty disk: no |
| `Store.repair` | a disk | the store with every write up to the first one that can't be read, also when `open` answers Corrupt. And what was set aside, or nothing if the store was fine | Invalid, Io | ten writes, and the seventh is damaged: a store with writes 1 to 6, files set aside with the number 1, at least 4 writes given up |
| `Store.get` | a key | its value, or nothing if the key isn't there or has ended | none | after `put milk 2`, `get milk` gives `2` |
| `Store.put` | a key, a value | the number of this write | Invalid, Poisoned, Io | the first `put milk 2` gives 1 |
| `Store.put_ttl` | a key, a value, for how many seconds | the number of this write. The key ends that many seconds from now | Invalid, Poisoned, Io | `put session anna` for 1800 seconds at 12:00: at 12:29 `get session` gives `anna`, at 12:30 nothing |
| `Store.delete` | a key | the number of this write, also when the key wasn't there | Invalid, Poisoned, Io | `delete milk` as the second write gives 2 |
| `Store.write` | a list of puts, with or without an end, and deletes | one number for the whole list | Invalid, Poisoned, Io | `[put milk 3, delete eggs]` gives 3, and both happened |
| `Store.sync` | nothing | nothing. Every write so far is now durable | Poisoned, Io | `put milk 2`, `sync`, power cut, `open`: milk is there |
| `Store.compact` | nothing | nothing. Every write so far is now durable, the log is empty, and keys that have ended are gone from the files | Poisoned, Io | 1,000 writes to `milk`, then `compact`: the files hold one pair |
| `Store.backup` | another disk, without a store | the number of the last write in the copy. The other disk now has a store of its own with the same pairs. It is durable, and it was read back and compared | Invalid, Corrupt, Poisoned, Io | after ten writes, `backup` onto an empty disk gives 10, and `open` there gives a store with the same ten writes |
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
* <a id="s22"></a>**S22 v1 A backup is the same store.** `backup` makes a store of its own on another disk. What `open` finds there has the same pairs, the same moments at which keys end, and the same `last_seq` as the first store at the moment of the call, and its next write gets the number after that. Every write that the first store has accepted is in it, synced or not. The files of the copy hold nothing of a key that was deleted or had ended, and no value that was replaced. The first store doesn't change, neither its files nor its answers, and a later write to one of the two never shows up in the other.
  *Depends on:* [S2 v1](#s2), [S10 v1](#s10), [S11 v1](#s11), [S12 v1](#s12)
* <a id="s25"></a>**S25 v2 Fine or not.** `is_fine` says yes if the store is fine as [S18](#s18) means it, so that `repair` would set no file aside, and no in every other case. Where there is no store ([S21](#s21)), nothing is fine, so it says no there too. It changes no file. Like S6, this holds for damage in one place.
  *Depends on:* [S6 v1](#s6), [S18 v3](#s18), [S21 v2](#s21)

## 4. Constraints

* The log is the file `wal`: one frame per write, each holding one `Record`. The files of the store are `wal`, `wal.synced`, `snapshot`, and `store.tmp` if it is there. `wal.synced` is the note of how far the log was synced. What is in the last three is the author's choice.
* The store trusts its clock. If somebody sets the clock forward, keys end early. If somebody sets it back, they end that much later, and a key that has ended can be there again until the next `compact`. If the clock is ahead when `compact` runs, keys that look ended are gone for good, even if the clock is corrected later.
* Until the next `compact`, the files still hold what has ended. Nothing runs `compact` by itself.
* Once a key with a time is written, the program from before refuses the folder. It loses nothing. Use the newer program again, or wait until all such keys are gone and run `compact` with the newer program before you go back.
* This change is not behind a flag, because the commands on a folder have none ([Flags](flags.md#6-out-of-scope)). Whoever never gives a key a time gets the old behavior and the old files.

About `repair`:

* The files that it sets aside are named `<old name>.damaged-<n>`, for example `wal.damaged-1`. `n` is the smallest number from 1 that no file set aside earlier has, and all files of one repair get the same.
* Only the files of the store are set aside. Not `lock`, not `raft`, not `raft.synced`, and no files that an earlier `repair` set aside.
* Nothing in `minikv` uses the content of a file that was set aside, and nothing changes or removes it. The one exception: `repair` reads it to compare it with the store ([S17](#s17)), and never brings anything from it back.
* A power cut while the note is written can leave its last entry half there. Nothing is lost then, but nobody can tell it from damage. So `repair` sets the files aside, and if nothing else was broken, its sentence says that it may only have been a power cut. If every entry of the note is broken it doesn't say so, because a power cut can't do that.
* The files set aside can still hold keys that were deleted or have ended. If they hold something secret, delete them yourself when you no longer need them. `minikv` never does.
* It needs free space for a second copy of the store, and for the new files until they replace the old ones. It uses the same layout as before, so a program without `repair` can read a repaired store if it could read it before the damage.
* If another command opened the store first, it may already have cut off the end, and `repair` can't bring that back.
* On a store that is fine, `repair` only reports the last write it can read. This answer doesn't make that write any safer than it was. When `repair` did set files aside, its answer promises as much as a `sync`.
* It is not behind a flag. Flags belong to a running node, and nothing changes until somebody calls it.

About `backup`:

* The files of the copy have the form that they have after a `compact`: all pairs in `snapshot`, an empty `wal`, and `wal.synced`. The order in which they are written is another one, so that `open` refuses a half copy ([S23](#s23)). No file gets a new form, so a program without `backup` can read the copy if it could read the first store. The bytes of the files differ from those of the first store.
* Only the pairs are copied. Not `lock`, not `raft`, not `raft.synced`, and no files that a `repair` set aside.
* It may take as much memory as the store has pairs, a few times over. The store is in memory anyway.
* What it reads back ([S26](#s26)) may come from the computer's memory and not from the disk itself, because the system keeps there what was just written. So a wrong or missing file is noticed. A disk that says that everything is durable and then loses it can't be found out this way. Damage that comes later is noticed when the copy is opened, as in any store ([S6](#s6)).
* `backup` copies what the store has. If `open` cut something off the log before, it isn't in the copy, and nobody can tell. So ask `is_fine` before `open`. If another command opened the store first, it is too late for that too, as with `repair`.
* It is not behind a flag. Flags belong to a running node, and nothing changes until somebody calls it.

## 5. When things fail

* <a id="s6"></a>**S6 v1 Damage is reported.** If any byte of the synced log was damaged, `open` returns `Corrupt`. It never drops synced writes silently. This holds for damage in one place: if two files are damaged at once, `open` may miss it.
  *Depends on:* [C4 v1](codec.md#c4)
  *Decided in:* [decision 1](../decisions/0001-a-cut-log-is-damage.md), [decision 6](../decisions/0006-one-fault-at-a-time.md)
* <a id="s7"></a>**S7 v2 Failed disk.** After any call of its own disk fails, every later `put`, `delete`, `write`, `sync`, `compact` and `backup` returns `Poisoned` until the store is reopened. Reads may go on. The other disk, onto which `backup` makes a copy, is not its own: if that one fails, the store goes on taking writes.
* <a id="s9"></a>**S9 v1 Any log.** `open` never panics, whatever bytes the files hold.
  *Depends on:* [C2 v1](codec.md#c2)
* <a id="s14"></a>**S14 v1 A time that can't be.** `put_ttl` with 0 seconds or more than `MAX_TTL` is `Invalid`. Nothing changes and no number is used.
  *Depends on:* [S2 v1](#s2)
* <a id="s16"></a>**S16 v2 Repair keeps the start.** After `repair` the state is exactly the first `p` writes, with `last_seq() == p`, and `p` is the largest number for which every write from 1 to `p` can still be read. This holds whatever bytes the files hold. A write can be read if it is undamaged in the log, or if a compaction put it into `snapshot` and everything that the compaction wrote there is undamaged. Bytes that stand behind it in that file don't count, and they are gone from it after `repair`. The writes after `p` count as never made: the next write gets `p + 1`, and S2, S3 and S4 go on from `p`.
  *Depends on:* [C4 v1](codec.md#c4), [S2 v1](#s2), [S3 v1](#s3), [S4 v1](#s4)
* <a id="s17"></a>**S17 v3 Repair destroys nothing.** If `open` would return `Corrupt`, or if `repair` would cut something off the log, or if any entry of the note in `wal.synced` is damaged or only half there, `repair` first sets the files aside: each file that the store had, damaged or not, is afterwards there byte for byte as it was, under its name with `.damaged-<n>` added. Files that were set aside earlier stay as they are, and get no copy. If any earlier set is byte for byte what the store has now, with no file more or less, `repair` uses that set and its number and makes no new one. New files that `repair` writes have names that end in `.unfinished` until they are whole, and never `store.tmp`. So a try that failed adds no file to the store, and trying again after a full disk doesn't need more room.
  *Depends on:* [S6 v1](#s6)
* <a id="s18"></a>**S18 v3 Repair leaves a good store alone.** A store is fine if `open` takes it, `repair` would cut nothing off the log, and every entry of the note in `wal.synced` is whole. Then `repair` does what `open` does, and sets no file aside. It also makes sure that the names of the files survive a power cut. This changes no file. If that fails, there is an error and no `ok`. So if the last program that used the store ended normally, no file changes and none is added. Whenever a store isn't fine, `repair` first sets the files aside, even if the other commands take the store.
  *Depends on:* [S17 v3](#s17)
* <a id="s19"></a>**S19 v1 Repair can be interrupted.** After `repair` returned the store, a crash takes back nothing that it repaired. If a crash or a failed disk stops `repair` at any moment, `open` afterwards returns `Corrupt`, or gives the store that S16 promises, and never anything else. Every file from before is there as a whole, under its old name or set aside, and a further `repair` ends with the same `p`. A file with `.damaged-<n>` in its name is always whole. A copy that isn't finished has another name, and not the name of a file of the store. The next `repair` may remove it.
  *Depends on:* [the disk's crash rules](disk.md), [S16 v2](#s16), [S17 v3](#s17)
* <a id="s20"></a>**S20 v3 Repair says what it gave up.** If `repair` set files aside or used an earlier set, it answers with their number `n`. If the note in `wal.synced`, as it was before, can be read and shows a higher number than the last write kept, the answer also has the difference: at least so many writes were given up. If not, it says that it can't tell whether writes are missing. On a store that is fine it says none of this. If `repair` fails after it set files aside, its error message says the same, and that `repair` should run again.
  *Depends on:* [S16 v2](#s16), [S18 v3](#s18)
* <a id="s21"></a>**S21 v2 No store, no repair.** If none of the files `wal`, `wal.synced` and `snapshot` is there, `repair` returns `Invalid` and changes nothing. A `repair` that was stopped halfway never leads to this when it runs again. If the folder doesn't exist, `repair` doesn't make it. In a folder that exists, an empty file `lock` may stay behind. It is not a store.
* <a id="s23"></a>**S23 v1 No half backup.** After `backup` returned a number, a crash of the other disk takes nothing away from the copy. If a crash or a failing disk call stops `backup` at any moment, `open` on the other disk afterwards returns `Corrupt`, or gives the whole copy with its `last_seq`. The one exception: as long as no file of the copy is there at all, `open` finds what it finds on any disk without a store. Once there is one, a half copy never opens as an empty store.
  *Depends on:* [the disk's crash rules](disk.md), [S22 v1](#s22)
* <a id="s24"></a>**S24 v1 Only where no store is.** If the other disk has any of the files `wal`, `wal.synced`, `snapshot` or `store.tmp`, `backup` returns `Invalid` and changes nothing there.
* <a id="s26"></a>**S26 v1 Read back.** Before `backup` returns a number, it reads the files of the copy from the other disk, as `open` would, and compares what they say with the first store: every pair, every moment at which a key ends, and `last_seq`. If anything is missing, damaged or different, it returns `Corrupt`. If a file can't be read, it returns `Io`. The files stay there then, and whoever called `backup` removes them.
  *Depends on:* [S22 v1](#s22)

## 6. Out of scope

Asking how long a key still has, changing the time of a key without writing its value, and acting on the moment when a key ends. Several programs that open the same folder at once, transactions over more than one call, and encryption.

For `repair`: saving single pairs from a damaged compaction, saving writes that come after the first unreadable one, files that the disk can't read at all (that is `Io`, and nothing changes), and damage in two places that `open` doesn't notice ([S6](#s6)).

For `backup`: copying only what is new since the last copy, a copy of a store that another program writes to, and packing or encrypting the copy.
