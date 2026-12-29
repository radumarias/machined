> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The answers and the yes are a person's job. An agent played the person, and another one wrote their answers down as rules.

# Change 42: repair gives up less, and keeps every damaged file

* **Issue:** [#42](https://github.com/radumarias/machined/issues/42)
* **Source:** [sim-change-42](../sources/README.md#sim-change-42)
* **Contract:** [S16](../contracts/store.md#s16), [S17](../contracts/store.md#s17) and [S18](../contracts/store.md#s18) of the store, which came with [change 22](0022-repair.md)

## Why

An agent that attacked `repair` after the merge found that it can give up writes that are still there. The [brief](0022-repair.md#brief) says "every write up to the first one that can't be read". The rule that was made from it says less, and everybody read the rule: the code, the hidden tests and the reviews all agreed with it.

## What the person decided

| Point of the issue | Answer |
|---|---|
| 1. Extra bytes behind a snapshot cost every write in it | "I asked for every write up to the first one that can't be read, and these can all be read. The contract promised less than I asked, so correct the contract. Keep the extra bytes with the copies." |
| 2. After a full disk the next try needs more room | "I'm trying again because the disk is full, so the second try mustn't need more room than the first. Use an old copy only if it's complete and exactly the same. Otherwise make a new one." |
| 3. A damaged note is replaced without a copy | "I said damaged files stay, and this one is damaged. Whether something was lost is for me to see afterwards, not for the program to decide silently. Set the files aside first, then tell me." |

The small points 4 to 6 of the issue change no rule. They are to be fixed with this.

## Acceptance criteria

"Ten writes" are `put k1 v1` to `put k10 v10`, each a command of its own, in a new folder, unless a criterion says something else. To damage a byte is to change it to another value.

1. **Bytes behind the snapshot (S16, S17).** *Given* `k1` to `k5`, then `compact`, then `k6` to `k10`, and one more byte at the end of the file `snapshot`, so that `get k1` exits with 3, *when* I run `repair`, *then* it prints `ok 10`, all ten keys have their values, `put a 1` prints `ok 11`, and `snapshot.damaged-1` has the bytes that `snapshot` had, with the extra one. The same holds for 1,000 random bytes, and when the extra bytes are a copy of the whole file `snapshot`.
2. **And damage in the log too (S16).** *Given* the store of criterion 1, and a damaged byte in write 8 in `wal`, *when* I run `repair`, *then* it prints `ok 7`, and `scan` shows exactly `k1` to `k7`.
3. **Damage in the snapshot itself (S16).** *Given* the writes and the `compact` of criterion 1 and a damaged byte in the middle of `snapshot`, or a `snapshot` whose last byte is missing, *when* I run `repair`, *then* it prints `ok 0`, as before.
4. **A damaged note (S17, S18, S20).** *Given* ten writes with one `load`, and a damaged byte in the first 10 bytes of `wal.synced`, and `get k1` still prints `v1`, *when* I run `repair`, *then* it prints `ok 10`, there is a line on stderr that files were set aside with the number 1, and `wal.synced.damaged-1` has the bytes that `wal.synced` had. *When* I run `repair` again, *then* it prints `ok 10`, nothing is on stderr, and no file changes. The same holds when the last byte of `wal.synced` is missing in place of the damage.
5. **A second try needs no more room (S17, S19).** *Given* the damaged store of criterion 1 on a simulated disk, *when* `Store::repair` fails at each of its disk calls in turn, and runs again, *then* the store has the last write 10. If all files of the store still had their old bytes after the failure and all copies had their names, there is only the set with number 1, and the second `repair` answers with 1. Every file from before is there with its old bytes.
6. **Only the same bytes count (S17).** *Given* the damaged store of criterion 2 after `repair`, *when* write 3 is damaged in `wal`, or the first damaged `wal` is put back without its `snapshot`, and I run `repair`, *then* there is a set with number 2 with the bytes from just before, and the set with number 1 hasn't changed.

## Accepted

By the simulated person, as answers to the issue, before any code. The rules above are those answers written down.
