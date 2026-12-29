# The final checks

    cargo build --release
    checks <count|expiry|repair> <new minikv> <old minikv> [part of an id]

One line per check: `ok <id>` or `BUG <id> <what a user would see>`, then a count. Exit code 0 without bugs, 1 with bugs, 4 if the checks themselves could not run (`ERROR <id>` is a fault of the check, not of the program). `CHECKS_TIMES=1` prints how long each check takes. A check stops at its first problem, so one line can stand for more than one bug, and one bug can show in several checks: **count causes, not lines.**

Everything goes through the command line, the files in the folder, and a small shim (`src/shim.c`, LD_PRELOAD) that can turn the clock, record and fail disk calls, and stop the process. It needs `cc` and a new program that is linked to the C library as usual. Nothing looks into a format that is not in the old program. Stores that must be damaged in a known place are made by the old program, whose format a new build must read anyway.

`wrong/` holds wrong variants of the authors' own version (`../trial`), as patches; `wrong/run.sh <checks> <old minikv>` shows that each is caught by the check it was made for. `right/other-design.patch` is a second right version that makes other choices than the trial; all checks are ok on it too. **Builders must not see these folders.**

Severity: **L** data loss, **W** wrong answer, **C** crash or stuck, **A** annoyance.

"Brief" is the sentence it stands on. "Today" is something that the old program does or its README and comments say.

## All three cases

| id | stands on | bad | accepted |
|---|---|---|---|
| old-commands | Today: output and exit code of every existing command, also for wrong usage, empty and too long keys, line breaks, `load` lines of every kind | A/W | any wording on stderr, as long as there is a message where there was one |
| old-random | Today: 160 random steps with strange bytes give the same as the old program | W | `load` values that end in ` ttl WORD` are not used |
| old-limits | Today: the largest key and value are accepted, one byte more is refused, all of it can be compacted | L/A | |
| old-stores | Today and brief 2 ("Stores that exist already must keep working"): ten shapes of store the old program can leave, also after a crash, open, take writes and compact | L | |
| old-damage | Today: "notices damaged files": every byte changed, every length cut, in every file | L/W | exit code 3 with a message, or the right answer. The damaged files must not be changed by an ordinary command |
| old-crash | Today: "keeps its data after a crash": every state a kill or a power cut can leave during `load` and `compact` | L | the write that was not yet acknowledged may be there or not |
| old-diskfail | Today: a disk call that fails, or a full disk, at every point of a `load`; later the disk works again | L | any error; what was not acknowledged may be there or not |
| old-kill | Today: `kill -9` for real, six times | L | |
| old-lock | Today: "another process is using this store": `put`, `compact`, `scan` beside a running `load`, also with `load` stopped before each of its disk calls | L | refusing, waiting, or doing it right |
| old-node | Today: `node` starts and answers, `scan` works in its folder, `put` and `del` are refused there | L/A | |
| old-big | Today: a store with 200000 keys and a value of the largest size works, within 40 seconds a command | C | |

A power cut keeps what was synced. Of what was not, the checks try: nothing; the new names without the content; the content without the names. Those are the promises of the `Disk` trait in the old program.

## Case 1, count

| id | stands on | bad | accepted |
|---|---|---|---|
| count-example | Brief: "with milk, milkshake and eggs in the store, `count` prints 3 and `count milk` prints 2" | W | spaces around the number, in all checks |
| count-empty | Brief: "how many things are in a store": 0 in an empty folder, after the last `del`, after `compact` | W | exit code 0 or 1 when the number is 0; for a folder that doesn't exist also a refusal |
| count-none | Brief: "counts only the keys that start with PREFIX": a prefix no key has, also one that is only in the middle of a key or in a value | W | exit code 0 or 1 |
| count-prefix | same: keys that are near each other, before and after `compact` | W | an empty prefix may be refused, but must not give a wrong number |
| count-bytes | same, and today: keys hold any bytes: 0xff, broken UTF-8, tabs | W | |
| count-lines | same: line breaks in keys and values | W | |
| count-long | same: keys of 1024 bytes, values of a megabyte | W/C | a prefix longer than any key: 0 or a refusal |
| count-changes | Brief: "how many things are in a store": overwriting, deleting, compacting, each in its own process | W | |
| count-random | same: random writes, compared with a simple model | W | |
| count-readonly | a question changes nothing: `scan` and the next write's number are the same after it | L/W | new files |
| count-old-stores | count is right on ten shapes of old store, as the first command | W | |
| count-damage | Today: "notices damaged files": no number for a damaged store | W | exit code 3 with a message, or the right number |
| count-crash | count is right as the first command after a crash at any point | W | with or without the write that was not acknowledged |
| count-big | 300000 keys | W/C | up to 40 seconds |
| count-lock | Today: one process at a time: `count` beside a running `load` | L | refusing, waiting, or a right number |
| count-node | Today: `scan` and `get` work in the folder of a node | A | |
| count-names | Today: a key may be called `count` | W | |
| count-full-stdout | Today: output that can't be written is an error | A | any exit code but 0 |

Left out as taste: `count` with two prefixes, `count` as a line of `load` or of a node, what else is on stderr, speed below 40 seconds.

## Case 2, expiry

The clock is turned by the shim, except in `ttl-real-time`. Around the end the checks leave 20 seconds before and 10 after, so rounding to seconds is fine.

| id | stands on | bad | accepted |
|---|---|---|---|
| ttl-example | Brief: "`get session` prints anna for half an hour and then nothing"; `scan` prints it like any key | W | |
| ttl-real-time | the same with 4 real seconds | W | 1 second early or late |
| ttl-every-command | Brief: "as if it had never been there, for every command": each command as the first after the end, exit codes as for a key that never was | W | whether it is still on the disk |
| ttl-restarts | Brief: "still ends at the right moment": many processes and compactions before the end | W | |
| ttl-reboot | same, after the machine was started again | W | |
| ttl-clock-back | Brief: "good for 30 minutes": the clock is set back by 3 seconds to 20 years; the key is still there, plain keys too, no crash; a new ttl counts from the new time | L/C | when the key that was put before then ends |
| ttl-clock-1970 | same, on a machine whose clock starts in 1970 | L/C | |
| ttl-overwrite | Brief: "When I put one, I say for how many seconds": the last `put` decides, also a `put` without ttl; `del` ends it | L/W | |
| ttl-old-value | Brief: "as if it had never been there": the value it replaced does not come back, with `compact` at any time | W | |
| ttl-compact | ends stay right through `compact` before, between and after them | L/W | |
| ttl-load | Brief: "`load` takes the same line" | W | |
| ttl-load-values | Today: `load` takes values with spaces; lines that are not `put K V ttl SECONDS` keep their meaning, like `put k ttl 30` (no V) or `put k the ttl is long` | L | see the open question below |
| ttl-cli-values | Today: on the command line a value is one argument, whatever is in it (`put k "v ttl 5"`); and values with spaces, and empty ones, can have a ttl | L | |
| ttl-bytes | Today: any bytes in keys and values, now with a ttl | W | |
| ttl-bad-seconds | `abc`, `-5`, an empty word are refused with a message and nothing changes; `ttl 0` does no harm and is over after 10 seconds | L/W | any exit code but 0. In `load`, storing the words as the value they are today is fine too, also for a number that is too large |
| ttl-huge-seconds | from ten years to more than 64 bits: no crash, and never over at once | L/C | ten years must work; anything longer may be refused, if the old value stays |
| ttl-long-running | a `load` that runs while keys end, and puts new ones later | L/W | |
| ttl-crash | Brief: "It has to survive a crash like everything else": every state of a `load` with ttl lines, looked at now and after the end | L/W | the write that was not acknowledged may be there or not |
| ttl-crash-compact | the same for `compact` with a key that is over and one that is not | L/W | |
| ttl-damage | Today: "notices damaged files": every byte changed and every length cut, in every file of a store with ttl keys, also files that a build adds | L/W | exit code 3, or the right answer before and after the end |
| ttl-diskfail | as old-diskfail, with ttl lines | L | |
| ttl-old-stores | Brief: "Stores that exist already must keep working": ttl keys in ten shapes of old store; old keys never end | L | |
| ttl-large | what is accepted with a ttl can be compacted and read | L/C | refusing values within 1000 bytes of the limit |
| ttl-lock | as old-lock, for `put` with ttl | L | refusing or waiting |
| ttl-node | Today: only the node writes in its folder | L | |
| ttl-many | 6000 keys that end at eight different times | W/C | up to 40 seconds a command |
| ttl-random | random use for 60 steps, six times, compared with a simple model | W | |

Left out as taste or because the brief leaves it open: what `ttl 0`, `+5`, `05` and `1.5` mean, the exact second, whether keys that are over are removed from the disk and when, which numbers `ok` shows if a build writes something of its own when keys end, ttl in a node's own protocol, whether a key comes back when the clock is set back after its end, the old program on a store of the new one, a line in `load` whose value has several words and ends in ` ttl NUMBER`.

## Case 3, repair

`repair` must print one line `ok <number>` and end with exit code 0. More lines are fine. "Kept" means that a file with exactly the damaged content is in the folder, or in a folder in it, under any name.

| id | stands on | bad | accepted |
|---|---|---|---|
| repair-example | Brief: "ten writes, then the seventh gets damaged: `repair` prints `ok 6`, and `get` and `put` work again"; the damaged `wal` has another name | L/A | |
| repair-log-bytes | Brief: "every write up to the first one that can't be read": every byte of the log, one at a time | L/W | the next write may have any number above the last one kept, in all checks |
| repair-log-cut | same: the log cut off at every byte, or zeros from some write on | L/W | |
| repair-after-snapshot | same: the log damaged behind a good snapshot; the snapshot's writes stay | L | |
| repair-note | same: only `wal.synced` is damaged, so every write can be read and is saved | L | |
| repair-snapshot | Brief: "after that the store works again" and "never destroy anything": damage at every second byte of the snapshot | L | any part of the snapshot saved, or nothing, with any number up to the snapshot's last write. Later writes must not be shown as saved. Snapshot and log stay |
| repair-missing | same: `wal`, `wal.synced` or `snapshot` is gone | L/A | for a missing snapshot as above |
| repair-two-places | "the first one": two damaged writes, or two damaged files | L/W | |
| repair-odd-log | same: whole records missing, twice, in the wrong order, of an unknown kind | L/W | |
| repair-in-compact | same: a crash in `compact`, then damage in the old log, which the snapshot has completely | L | |
| repair-healthy | Brief: "On a store that is fine it changes nothing and prints `ok <last write>`": files byte for byte the same | L/A | a new empty file; in an empty folder the files that any command makes today |
| repair-leftovers | what a crash leaves is no damage today, and nothing gets lost | L | tidying up, as every command does today |
| repair-twice | same: the second run finds a store that is fine | L/A | |
| repair-again | Brief: "never destroy anything": twelve damages and repairs in a row, every damaged log stays | L | |
| repair-then-use | "after that the store works again": writes, `compact`, `del`, restarts, `repair` again | L | |
| repair-new-store | the same on a store that the new program wrote | L | skipped if the log of a build doesn't grow with each write |
| repair-crash | Brief: "never destroy anything", today: crashes: every state a kill or power cut can leave during `repair`. No wrong answer in between, `repair` again gives the same, the damaged content stays; after `ok` it is done | L | exit code 3 until `repair` runs again; several copies of a damaged file |
| repair-diskfail | same: each disk call of `repair` fails, or the disk is full | L | any error without `ok`; success, if it is one |
| repair-unreadable | "never destroy anything": the disk can't read one of the files at all | L | any answer, as long as the files stay |
| repair-lock | Today: one process at a time: `repair` beside a running `load`, also a stopped one, and four `repair` at once | L | refusing or waiting |
| repair-large | strange bytes and values of a megabyte | L | |
| repair-big | 100000 writes, damage near the end | C | up to 40 seconds |

Left out as taste or because the brief leaves it open: the names of the kept files, whether good files are copied too, `repair` in a node's folder, what is saved of a damaged snapshot, a damaged new snapshot while the old log is still whole after a crash in `compact`, `repair` on a folder that doesn't exist, what `repair` says about what was lost.

## Sentences of the briefs that can be read in two ways

- **Expiry, `load` takes the same line.** Today `put note call me ttl 30` in `load` stores the value `call me ttl 30`. It can now mean the value `call me` for 30 seconds, or still the old value, since V is one word in the brief's line. The checks don't use such a line.
- **Repair, "every write up to the first one that can't be read"**, when the snapshot is damaged. It holds pairs, not writes, all under one number. Saving nothing and printing `ok 0`, or saving the pairs before the damage under some number, are both fair. The checks accept both.
