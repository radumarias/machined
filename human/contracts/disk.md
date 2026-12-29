> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Disk

Page version 2. Part of the [contracts](CONTRACTS.md).

## 1. Goal

The code reaches storage only through `minikv::disk::Disk` (given, in `disk.rs`). This page says what a disk does and what a crash can do to it.

## 2. Models and calls

<!-- made from disk.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Disk {
    <<given from outside>>
    read(a file name)
    append(a file name, bytes)
    truncate(a file name, a length)
    sync(a file name)
    rename(the old name, the new name)
    remove(a file name)
    sync_dir()
  }
  class FsDisk {
    the folder that its files are in
    open(a folder)
  }
  FsDisk --> Disk : is a
```

**Disk:** A folder of files, the only door to storage. In tests a simulated disk stands behind it, which can lose power.

**FsDisk:** The disk for real files.

| Part | What it is |
|---|---|
| `folder` | the folder that its files are in |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Disk.read` | a file name | the whole file, or nothing if there is no such file | I/O error | after `append log one`, `read log` gives `one` |
| `Disk.append` | a file name, bytes | nothing. The bytes are at the end of the file, which is created if needed. A crash can still take them | I/O error | `append log one`, then `append log two`: the file holds `onetwo` |
| `Disk.truncate` | a file name, a length | nothing. The file is cut to that length. A crash can still undo it | I/O error | a file holds `onetwo`. `truncate log 3` leaves `one` |
| `Disk.sync` | a file name | nothing. The file's content is now durable | I/O error | `append log one`, `sync log`, `sync_dir`, power cut: `one` is there |
| `Disk.rename` | the old name, the new name | nothing. The file has the new name, and a file that had it before is gone. A crash can still undo it | I/O error | `rename log.tmp log`: `log` is now what `log.tmp` was |
| `Disk.remove` | a file name | nothing. The file is gone, also when there was none. A crash can still bring it back | I/O error | `remove log.tmp`, then `read log.tmp` gives nothing |
| `Disk.sync_dir` | nothing | nothing. New files, renames and removals are now durable | I/O error | `rename log.tmp log`, `sync_dir`, power cut: the new `log` is there |
| `FsDisk.open` | a folder | a disk that keeps its files in that folder, which is created if needed | I/O error | `open shop` makes the folder `shop` if it isn't there |

<!-- end of the generated part -->

File content is bytes. The examples show it as words.

## 3. Rules

These rules describe the world and not a part of `minikv`, so they have no IDs.

* `append` and `truncate` change a file. They are lost in a crash unless `sync(name)` ran after them.
* A crash keeps some prefix of the unsynced changes of a file. The last surviving append can be
  torn: cut short, or with its tail turned into zeros or garbage.
* Creating, renaming or removing a file is lost in a crash unless `sync_dir()` ran after it, even if
  the file's content was synced. `rename` replaces the target in one step.

## 4. Constraints

* `FsDisk` is the `Disk` for real files.
* A `Disk` is one folder. Folders themselves aren't part of it: the program makes them, and for [`backup`](cli.md#e9) it also renames and removes one. So the simulated disk can't cut the power there. What `minikv` assumes: a folder gets its new name in one step, and keeps it after a power cut if the folder around it was synced after that. The usual disks inside a computer do this. FAT and exFAT, which many USB disks have, keep no journal, and don't promise the one step.

## 5. When things fail

* Any call can return an I/O error. After a failed `sync` nobody knows what reached the disk, and a later `sync` of the same file may say `Ok` without repairing it. A later `sync_dir` does repair an earlier failed one.
  *Decided in:* [decision 5](../decisions/0005-a-failed-sync-and-a-warm-restart.md), [decision 9](../decisions/0009-choices-the-author-had-to-make.md)

## 6. Out of scope

Reading a part of a file, and changing bytes in the middle of one.
