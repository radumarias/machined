> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The brief, the corrections and the yes are a person's job. No person wrote or approved them. The proposal and its
> list of guesses really came from an AI agent, and so did the list of clashes.

# Change 22: get a damaged store to work again

* **Issue:** [#22](https://github.com/radumarias/machined/issues/22)
* **Source:** [sim-change-22](../sources/README.md#sim-change-22)
* **Contract:** rules [S16](../contracts/store.md#s16) to [S21](../contracts/store.md#s21) of the store, its new call `repair`, and the new [command](../contracts/cli.md) `repair`
* **The proposal before the corrections:** commit [b836e9c](https://github.com/radumarias/machined/commit/b836e9c), on the branch `repair`. Its rules S10 to S13 are S16 to S19 here, because the change with times comes first and brings rules of its own. S20 and S21 are new and hold the answers to clash 4 and guess 10

## Brief

When a store is damaged, every command refuses to work, and I'm stuck. I want `minikv <dir> repair`. It saves every write up to the first one that can't be read, and after that the store works again. It prints `ok <number of the last write it kept>`. It must never destroy anything: the damaged files stay in the folder, under other names. On a store that is fine it changes nothing and prints `ok <last write>` too. For example, ten writes, then the seventh gets damaged on the disk: `repair` prints `ok 6`, and `get` and `put` work again.

## What the agent guessed

The most expensive first.

| | Guess | Answer |
|---:|---|---|
| 1 | **Damage in a compacted store can cost everything.** `compact` melts all writes so far into one file, `snapshot`. One bad byte in it means that write 1 can't be read any more, so `repair` prints `ok 0` and the store is empty, even if newer writes are fine. That is what "up to the first one that can't be read" says. The old files stay. The other choice: refuse with exit code 3 and leave it to the person | Yes. `ok 0` can mean an empty store. That is what the brief says, the old files are still there, and the message from clash 4 tells it |
| 2 | **It never asks and never warns.** Writes that were once reported as saved are given up as soon as somebody runs `repair`, and it prints only `ok <number>`, not how many are gone. The other choice: a line about it on stderr | It doesn't ask, that is right. **But it must say when something was given up,** see clash 4 |
| 3 | **Numbers are used again.** After `ok 6` the next write is number 7, though there was another write 7 before | Yes |
| 4 | **All files of the store are kept, not only the damaged ones,** as `wal.damaged-1` and so on, because a damaged log is of little use later without the files that belonged to it. This needs free space for a second copy of the store. With too little space, `repair` exits with 3 and the store is as before. Nobody deletes the copies but the person | Yes, with the exact list of files from clash 6, and only whole copies, see clash 7 |
| 5 | **It also works in the folder of a stopped node,** on the store only. The node gets the missing writes back from its own `raft` file. A damaged `raft` file is not repaired | Yes |
| 6 | "Fine" means that the other commands take the store. What a power cut left half done is tidied up by `repair` as `get` does it today, and nothing is set aside then | **Corrected.** "Fine" means that the other commands take the store and that `repair` would cut nothing off the log, see clash 1. Any other tidying up works as with `get`, without copies |
| 7 | If `repair` is stopped halfway, the store is still refused or already repaired, and running it again is safe | Yes |
| 8 | If only the small file `wal.synced` is damaged, every write in the log counts as readable. Nothing is lost, but nothing can tell either whether the end of the log is missing too | Yes |
| 9 | A disk that can't read a file at all, a bad sector for example, gives exit code 3, and nothing changes | Yes |
| 10 | In a folder that doesn't exist yet, `repair` makes an empty store and prints `ok 0`, as the other commands do | **No, corrected.** If the folder doesn't exist, or holds none of `wal`, `wal.synced` and `snapshot`, it prints a message, exits with 3 and makes nothing. After a mistyped name, `ok 0` would say that all data is gone. A `repair` stopped halfway must never lead to this refusal. That is rule S21 |
| 11 | No flag, because flags exist only in a running node | Yes |

## What the checking agent found

It read the proposal against every rule, decision and the code, before anybody wrote code. Its own words are in [the issue](https://github.com/radumarias/machined/issues/22).

| | Clash | Decision |
|---:|---|---|
| 1 | Damage after the last sync looks like a torn write. Every command cuts it off without a word, and `repair` would do the same and keep no copy. In a node's store that is nearly every write | "Whenever `repair` would cut something off the log, it first sets the files aside, even if the other commands take the store." If another command was first, it is too late, and the contract says so. The other commands stay as they are |
| 2 | Criterion 8 passes without any repair | Both: criterion 8 also checks the copy, and the new criterion 9 starts from a store that is refused |
| 3 | On a store that is fine, the `ok` of `repair` promises less than any other `ok` | Accepted, and the contract says it. On a store that is fine nothing changes |
| 4 | Writes are lost without a word | One line on stderr when files were set aside: the number, and how many writes at least were given up, or that it can't tell. Stdout and the exit code stay. That is rule S20 |
| 5 | "Nothing reads a file that was set aside" can't be kept, because looking for a free number reads them | "Nothing in `minikv` uses the content of a file that was set aside." |
| 6 | Three meanings of "the files of the store" | `wal`, `wal.synced`, `snapshot`, and `store.tmp` if it is there. Nobody can know whether that one holds something useful. Not `lock`, not `raft`, not `raft.synced`, and no copies from an earlier `repair` |
| 7 | A copy that is only half there could have the name of a real one | "A file with `.damaged-<n>` in its name is always whole. A copy that isn't finished has another name, and not the name of a file of the store. The next `repair` may remove it." |

One more point came from the change with times: the files set aside can still hold keys that were deleted or have ended. Whoever has secrets in them deletes them.

## Acceptance criteria

"Ten writes" are `put k1 v1` to `put k10 v10`, each a command of its own, in a new folder. "The files of the store" are `wal`, `wal.synced`, `snapshot`, and `store.tmp` if it is there. To damage a byte is to change it to another value.

1. **The example from the brief (S16, S20).** *Given* ten writes, and a damaged byte inside the seventh one in the file `wal`, so that `get k1` exits with 3, *when* I run `repair`, *then* it prints `ok 6` and exits with 0. `get k1` to `get k6` print `v1` to `v6`, `get k7` to `get k10` exit with 1 and print nothing, and `put k7 new` prints `ok 7`. There is also a line on stderr which says that files were set aside with the number 1, and that at least 4 writes were given up.
2. **Nothing is destroyed (S17).** *Given* the damaged store of criterion 1, *when* I run `repair`, *then* for every file `<name>` that the store had before there is a file `<name>.damaged-1` with the same bytes. *When* I then damage a byte inside the third write in `wal` and run `repair` again, *then* it prints `ok 2`, the files of the store as they were just before are there as `<name>.damaged-2`, and those with `.damaged-1` haven't changed. Only the files of the store get a copy with `.damaged-2`. There is no copy of a copy.
3. **A store that is fine (S18, S20).** *Given* ten writes, *when* I run `repair`, *then* it prints `ok 10` and exits with 0, and the store has the same files with the same bytes as before. There is nothing on stderr and no new file. The same holds when I run `repair` a second time right after the one of criterion 1, with `ok 6`.
4. **After a compaction (S16).** *Given* the writes `k1` to `k5`, then `compact`, then the writes `k6` to `k10`, *when* a byte inside write 8 is damaged in `wal` and I run `repair`, *then* it prints `ok 7`, and `scan` shows exactly `k1` to `k7`.
5. **Damage in the compaction itself (S16, S17).** *Given* the same writes and `compact`, *when* a byte in the middle of the file `snapshot` is damaged and I run `repair`, *then* it prints `ok 0`, `scan` prints nothing, `put a 1` prints `ok 1`, and `snapshot.damaged-1` and `wal.damaged-1` have the bytes that `snapshot` and `wal` had.
6. **Other damage (S16, S20).** *Given* ten writes, *when* `wal` is cut right after the sixth write, *then* `repair` prints `ok 6`. *When* `wal` is deleted instead, *then* `repair` prints `ok 0`. *When* every byte of `wal.synced` is damaged instead, *then* `repair` prints `ok 10`, all ten keys are there, and the line on stderr says that files were set aside and that it can't tell whether writes are missing.
7. **Stopped halfway (S19).** *Given* the damaged store of criterion 1 on a simulated disk, *when* `Store::repair` is stopped by a power cut or a failing disk call, at each of its disk calls in turn, *then* `Store::open` gives `Corrupt` or a store with exactly the writes 1 to 6. A further `Store::repair` gives last write 6, and every file from before is there with its old bytes, under its old name or with `.damaged-<n>` added. Every file with `.damaged-<n>` in its name has all the bytes of the file it was made from. *When* the power goes right after `repair` returned, *then* `open` gives the writes 1 to 6.
8. **A node's store that the other commands take (S16, S17, S18).** *Given* three nodes, ten writes answered with `ok` that every node has, and node 2 stopped, *when* a byte inside the seventh write is damaged in the `wal` of node 2, no other command runs on the folder after that, `repair` runs on it and node 2 starts again, *then* `repair` printed `ok 6`, `wal.damaged-1` has the same bytes that the damaged `wal` had, and within 5 seconds `get k10` on node 2 gives `value v10`.
9. **A node's store that is refused (S16).** *Given* three nodes, ten writes answered with `ok` that every node has, node 2 stopped, `compact` run on its folder, and a byte in the middle of its `snapshot` damaged, so that `get k1` exits with 3, *when* `repair` runs on the folder and node 2 starts again, *then* `repair` printed `ok 0`, and within 5 seconds `get k1` on node 2 gives `value v1` and `get k10` gives `value v10`.
10. **No store there (S21).** *Given* a folder name that doesn't exist, *when* I run `repair` on it, *then* there is nothing on stdout, a message on stderr and exit code 3, and the folder still doesn't exist. *Given* an empty folder, *when* I run `repair` on it, *then* the answer is the same, and there is no store in it afterwards.

## Accepted

By the simulated person, with the corrections above, before any code. The agent that proposed it writes the code too. Another one checked it, writes the hidden tests and
does the review, and writes no code.

## Corrected after the code was written

The AI that writes the code found three places where the rules said too little. The person's answers:

| Rule | What was open | Answer |
|---|---|---|
| S18 v2 | On a good store, `repair` also makes the names of the files durable, and "nothing else" forbids that | It is allowed and wanted. If it fails, there is an error and no `ok` |
| S20 v2 | `repair` fails after it set files aside | The error says that files were set aside, what was given up, and that `repair` should run again |
| S21 v2 | A folder that doesn't exist, and the file `lock` | `repair` never makes the folder. An empty `lock` in a folder that exists may stay behind |

And one question of the person's: if the last step of `repair` failed and a `put` comes next, does its `ok` survive a power cut? S4 and E1 say it must. A test shows that it does.

The AI that writes the code had recorded the first acceptance itself (36ba03c). That was wrong, see [change 21](0021-expiry.md#corrected-after-the-code-was-written). From here on only the person's side writes the rules.
A recorded hash is never replaced, so the three rules have a new version, though their first one was never on `main`.

Three changes were written at the same time and gave their pages the same version numbers. The one that comes last takes the next free number: `store.md` 3, `cli.md` 4 and `CONTRACTS.md` 5.
They hold the rules of counting, of keys that end and of repair. Nothing was left out.
