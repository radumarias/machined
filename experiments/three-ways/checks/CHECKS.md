# The final checks: `backup`

    cargo build --release
    checks backup <new minikv> <old minikv> [part of an id]

One line per check: `ok <id>` or `BUG <id> <what a user would see>`, then a count. Exit code 0 without bugs, 1 with bugs, 4 if the checks themselves could not run (`ERROR <id>` is a fault of the check, not of the program). `CHECKS_TIMES=1` prints how long each check takes. A check stops at its first problem, so one line can stand for more than one bug, and one bug can show in several checks: **count causes, not lines.** All 50 take about 12 seconds.

Everything goes through the command line, the files in the folder, and a small shim (`src/shim.c`, LD_PRELOAD) that can turn the clock, record and fail disk calls, stop the process, and play a second disk or a folder without the right to write. It needs `cc` and a new program that is linked to the C library as usual. Nothing looks into the files of a copy: whether it is right, only the commands say. Stores to copy, and stores that must be damaged in a known place, are made by the old program.

`wrong/` holds 31 wrong variants as patches; `wrong/run.sh <checks> <old minikv>` shows that each is caught by the check it was made for. Most are for the authors' own version (`../trial`), and those with a line `On:` for the second one. `right/` has two more right versions that make other choices; all checks are ok on them too. **Builders must not see these folders.**

Severity: **L** data loss, **W** wrong answer, **C** crash or stuck, **A** annoyance.

"Brief" is the sentence it stands on. "Today" is something that the old program does or its README and comments say.

**Changed once, after the builds were done:** a write that a crash cut off can't be told from damage at the end of the log. `backup-contents` and `backup-every-command` wanted a whole copy there. The person of the full build had been asked about exactly this and had chosen a refusal that says to run `repair` first. So both are accepted now, see `repaired_if_asked` in `src/backup.rs`. With the first version, which is the one with the published hash, the full build passes 48 of 50. The other two aren't touched by the change. A reviewer found that the first form of this change would have let an empty copy through, so there is a wrong variant for that too, `backup-29`.

## What holds in every check of `backup`

- **ok** is exit code 0 and one line `ok <number>`. More lines are fine. Then the copy must be *whole*: `scan` and `count` are right, the next `put` has the next number, `compact` works. (L)
- **An error** is any other exit code, with a message and without `ok`. (A)
- **No half copy** (L, brief: "I must never take a half copy for a good one"). After an error or a crash, one of these holds for the folder of the copy: it isn't there; not a single byte is in it; `scan`, `get`, `count`, `put`, `del`, `compact`, `load` and `backup` all refuse it with a message; it is whole.
- **What was there stays** (L, brief: "It never overwrites anything that is already there"): every file, folder and link beside and in the folder of the copy is as it was. Next to the copy there is always a photo and a folder `last week`.
- **The first store** still has the same content and the same next number (L). Its files may change, as they do in `compact`.

## The checks of `backup`

| id | stands on | bad | accepted |
|---|---|---|---|
| backup-example | Brief: ten writes, `ok 10`, `get k3` on the copy | W | |
| backup-contents | Brief: "exactly what was in the first one": eleven shapes of store the old program can leave, also after a crash | L | |
| backup-every-command | Brief: "every command works on it": 19 commands on the copy answer as the old program does on the first store; a copy of a copy | W | |
| backup-ttl | Brief: "exactly what was in the first one", today: the moment a key ends is fixed. Looked at in both stores 80, 110, 980 and 1010 seconds after the `put`, `backup` after 50 | W | |
| backup-ttl-over | same: keys that ended before `backup` are not in the copy, nor is the value they replaced; the number counts them | W | |
| backup-numbers | Brief: "a store of its own", "number of the last write in the copy": both go on from there, each by itself, and later copies too | W | |
| backup-own-store | same: writes and `compact` in one never show in the other; the copy works when it was moved and the first store is gone | L | |
| backup-random | random use of a store, its copies and their copies, compared with a simple model | W | |
| backup-bytes | Today: any bytes, line breaks, empty values, the largest key and value | L | |
| backup-empty | a store that never got a write, and one with every key deleted | W | |
| backup-no-source | no store in the first folder, or no folder, or a file | W/A | an error, or `ok 0` and an empty copy. A file, or a folder whose `wal` is no log, must be an error |
| backup-big | 200000 keys and a value of the largest size | C | up to 40 seconds |
| backup-paths | how people write folders: relative, `name` alone, `./`, `..`, a slash at the end, through a link, spaces, a line break, no UTF-8, `-x` | A | |
| backup-other-disk | Brief: "take to another disk": renames and links across don't work; also for real if `/tmp` is on another disk | A | |
| backup-usage | no folder, an empty name, two folders: an error, and nothing new | A | |
| backup-full-stdout | Today: output that can't be written is an error | A | the copy may be there |
| backup-no-parent | the folder above isn't there, or is a file | A | making it, or an error |
| backup-over-file | "never overwrites": a file, an empty file | L | |
| backup-over-empty-folder | same | L | a copy in it, or an error |
| backup-over-folder | same: a folder with one thing in it, 18 names, most of them names that a store uses | L | an error, or a copy beside it if the thing stays as it was and the copy is whole |
| backup-over-store | same: six stores, also damaged and empty ones; the same `backup` twice, and again after a write | L | for the same copy again: an error or `ok` |
| backup-over-itself | same: the store's own folder, written in six ways | L | |
| backup-over-link | same: a link to nothing, to an empty folder, to a full one, to a file, to itself; the link stays | L | a copy where the link leads, or an error |
| backup-over-neighbour | same: something of the user has a name that the program uses on its way (taken from a recorded run, and five usual ones) | L | an error, or another name |
| backup-inside-source | the copy in a folder in the store; then both work on | L | a copy, or an error |
| backup-no-rights | no right to write where the copy goes, or in the folder of the store: an error, and nothing changes | L/A | for the store's folder also a copy |
| backup-damaged | Brief: "never take a half copy for a good one", today: "notices damaged files": every byte changed, every length cut, every file gone, in five shapes of store | L | an error, or what the old program reads from it, with that number. The files of a store that the old program refuses must not change |
| backup-unreadable | same: the disk can't read one of the files | L | an error, or a whole copy |
| backup-beside-load | Today: "another process is using this store": `load` stopped before each of its disk calls | L | refusing, waiting, or the store as it was after some write, with that number |
| backup-beside-put | the same the other way round: `put` on the first store while `backup` is stopped before each of its calls | L | same |
| backup-target-in-use | "never overwrites": `put` and `scan` on the folder of the copy while `backup` is stopped before each call. If `put` says ok, its write stays | L | either may refuse or wait |
| backup-two-at-once | same: two stores to one folder, the first stopped before each call | L | at most one says ok, and its copy is there |
| backup-node | Today: only the node writes in its folder; brief: "a store of its own, every command works on it": with the node running and stopped. The node starts again | L/W | an error, or a copy that takes writes |
| backup-crash | "never take a half copy", and `ok` stands for a copy that is there: every state a kill or a power cut can leave, for five shapes of store | L | |
| backup-crash-target | the same into an empty folder, a folder in new folders, and a folder in the store | L | skipped where the program refuses that place |
| backup-diskfail | same: each disk call fails, or the disk is full from there on. After `ok`, a power cut takes nothing away | L | any error; success, if it is one |
| backup-again | killed or failed at each call, then the same command again, and a copy to another folder | A/L | the same command: a whole copy, or an error if something was left that is in the way. The other folder must work |

A power cut keeps what was synced. Of what was not, the checks try: nothing; the new names without the content; the content without the names. Those are the promises of the `Disk` trait in the old program. A new folder is there for sure only when the folder above it was synced. A write can stop near its ends, in the middle, and between two records.

## The checks of what there was

| id | stands on | bad | accepted |
|---|---|---|---|
| old-commands | Today: output and exit code of every existing command, now also `count`, `repair` and `ttl`, wrong usage, `load` lines of every kind; `backup` as a key | A/W | any wording on stderr, as long as there is a message where there was one |
| old-random | Today: 160 random steps with strange bytes give the same as the old program | W | |
| old-limits | Today: the largest key and value are accepted, one byte more is refused | L/A | |
| old-stores | Today: eleven shapes of store open, take writes and compact | L | |
| old-damage | Today: "notices damaged files": every byte changed, every length cut | L/W | exit code 3 with a message, or the right answer |
| old-crash | Today: "keeps its data after a crash": every state a kill or a power cut can leave during `load` and `compact` | L | the write that was not acknowledged may be there or not |
| old-diskfail | Today: a disk call that fails, or a full disk, at every point of a `load` | L | same |
| old-repair | Today: `repair` says the same as the old program, saves the same and keeps the same damaged files | L | |
| old-ttl | Today: keys end when they did in the old program, also after `compact` and `repair` | W | |
| old-kill | Today: `kill -9` for real, six times | L | |
| old-lock | Today: `put`, `compact`, `scan` beside a running `load` | L | refusing, waiting, or doing it right |
| old-node | Today: `node` starts and answers, `put` and `del` are refused in its folder | L/A | |
| old-big | Today: 200000 keys, within 40 seconds a command | C | |

## Left out, as taste or because the brief leaves it open

What a crash leaves next to the copy and under which name; `repair` on a half copy (the user asked for what is left of it then); `node` on a copy; whether the files that an earlier `repair` set aside are copied; whether a key that is over comes back in the copy when the clock is set back; whether the old program can read the copy; `backup` as a line of `load` or of a node; rights and dates of the files; what is on stderr when all is well; a copy into a folder of the store whose name the store itself needs, like `store.tmp`; a power cut that keeps some unsynced names and loses others.

## Sentences of the brief that can be read in two ways

- **"It never overwrites anything that is already there."** An empty folder has nothing to overwrite, so a copy in it and an error are both fine. The same goes for a full folder if nothing in it changes, and for a link.
- **"I must never take a half copy for a good one."** A folder without a single byte, as a crash right after the start leaves it, answers `scan` with nothing and exit code 0. So does a folder that isn't there, today. The checks take both for "no copy".
- **"I want a copy of a store"** when there is no store, or a node's: an error or a copy, see above.
- **"holds exactly what was in the first one"** says nothing about the files of the first store. Compacting it on the way is fine.
- **"If something goes wrong on the way"**: whether the next try cleans up what is left, or refuses until the user did, is open.
