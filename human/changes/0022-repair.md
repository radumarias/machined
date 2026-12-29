> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> **A proposal. Nobody has accepted it yet.** The brief is a person's job, and so are the corrections and the yes. No person wrote or approved them. The contract, the guesses
> and the criteria really came from an AI agent.

# Change 22: get a damaged store to work again

* **Issue:** [#22](https://github.com/radumarias/machined/issues/22)
* **Contract:** rules [S10](../contracts/store.md#s10), [S11](../contracts/store.md#s11), [S12](../contracts/store.md#s12) and [S13](../contracts/store.md#s13) of the store, its new call `repair`, and the new [command](../contracts/cli.md) `repair`

## Brief

When a store is damaged, every command refuses to work, and I'm stuck. I want `minikv <dir> repair`. It saves every write up to the first one that can't be read, and after that the store works again. It prints `ok <number of the last write it kept>`. It must never destroy anything: the damaged files stay in the folder, under other names. On a store that is fine it changes nothing and prints `ok <last write>` too. For example, ten writes, then the seventh gets damaged on the disk: `repair` prints `ok 6`, and `get` and `put` work again.

## What the agent guessed

The most expensive first.

| | Guess | Answer |
|---:|---|---|
| 1 | **Damage in a compacted store can cost everything.** `compact` melts all writes so far into one file, `snapshot`. One bad byte in it means that write 1 can't be read any more, so `repair` prints `ok 0` and the store is empty, even if newer writes are fine. That is what "up to the first one that can't be read" says. The old files stay. The other choice: refuse with exit code 3 and leave it to the person | |
| 2 | **It never asks and never warns.** Writes that were once reported as saved are given up as soon as somebody runs `repair`, and it prints only `ok <number>`, not how many are gone. The other choice: a line about it on stderr | |
| 3 | **Numbers are used again.** After `ok 6` the next write is number 7, though there was another write 7 before | |
| 4 | **All files of the store are kept, not only the damaged ones,** as `wal.damaged-1` and so on, because a damaged log is of little use later without the files that belonged to it. This needs free space for a second copy of the store. With too little space, `repair` exits with 3 and the store is as before. Nobody deletes the copies but the person | |
| 5 | **It also works in the folder of a stopped node,** on the store only. The node gets the missing writes back from its own `raft` file. A damaged `raft` file is not repaired | |
| 6 | "Fine" means that the other commands take the store. What a power cut left half done is tidied up by `repair` as `get` does it today, and nothing is set aside then | |
| 7 | If `repair` is stopped halfway, the store is still refused or already repaired, and running it again is safe | |
| 8 | If only the small file `wal.synced` is damaged, every write in the log counts as readable. Nothing is lost, but nothing can tell either whether the end of the log is missing too | |
| 9 | A disk that can't read a file at all, a bad sector for example, gives exit code 3, and nothing changes | |
| 10 | In a folder that doesn't exist yet, `repair` makes an empty store and prints `ok 0`, as the other commands do | |
| 11 | No flag, because flags exist only in a running node | |

## Acceptance criteria

"Ten writes" are `put k1 v1` to `put k10 v10`, each a command of its own, in a new folder. "The files of the store" are all files in the folder except `lock`. To damage a byte is to change it to another value.

1. **The example from the brief (S10).** *Given* ten writes, and a damaged byte inside the seventh one in the file `wal`, so that `get k1` exits with 3, *when* I run `repair`, *then* it prints `ok 6` and exits with 0. `get k1` to `get k6` print `v1` to `v6`, `get k7` to `get k10` exit with 1 and print nothing, and `put k7 new` prints `ok 7`.
2. **Nothing is destroyed (S11).** *Given* the damaged store of criterion 1, *when* I run `repair`, *then* for every file `<name>` that the store had before there is a file `<name>.damaged-1` with the same bytes. *When* I then damage a byte inside the third write in `wal` and run `repair` again, *then* it prints `ok 2`, the files as they were just before are there as `<name>.damaged-2`, and those with `.damaged-1` haven't changed.
3. **A store that is fine (S12).** *Given* ten writes, *when* I run `repair`, *then* it prints `ok 10` and exits with 0, and the store has the same files with the same bytes as before. The same holds when I run `repair` a second time right after the one of criterion 1, with `ok 6`.
4. **After a compaction (S10).** *Given* the writes `k1` to `k5`, then `compact`, then the writes `k6` to `k10`, *when* a byte inside write 8 is damaged in `wal` and I run `repair`, *then* it prints `ok 7`, and `scan` shows exactly `k1` to `k7`.
5. **Damage in the compaction itself (S10, S11).** *Given* the same writes and `compact`, *when* a byte in the middle of the file `snapshot` is damaged and I run `repair`, *then* it prints `ok 0`, `scan` prints nothing, `put a 1` prints `ok 1`, and `snapshot.damaged-1` and `wal.damaged-1` have the bytes that `snapshot` and `wal` had.
6. **Other damage (S10).** *Given* ten writes, *when* `wal` is cut right after the sixth write, *then* `repair` prints `ok 6`. *When* `wal` is deleted instead, *then* `repair` prints `ok 0`. *When* every byte of `wal.synced` is damaged instead, *then* `repair` prints `ok 10`, and all ten keys are there.
7. **Stopped halfway (S13).** *Given* the damaged store of criterion 1 on a simulated disk, *when* `Store::repair` is stopped by a power cut or a failing disk call, at each of its disk calls in turn, *then* `Store::open` gives `Corrupt` or a store with exactly the writes 1 to 6. A further `Store::repair` gives last write 6, and every file from before is there with its old bytes, under its old name or with `.damaged-<n>` added. *When* the power goes right after `repair` returned, *then* `open` gives the writes 1 to 6.
8. **A node's store (S10).** *Given* three nodes, ten writes answered with `ok` that every node has, and node 2 stopped, *when* a byte inside the seventh write is damaged in the `wal` of node 2, `repair` runs on its folder and node 2 starts again, *then* `repair` printed `ok 6`, and within 5 seconds `get k10` on node 2 gives `value v10`.
