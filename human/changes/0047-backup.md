> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> The brief, the answers and the yes are a person's job. No person wrote or approved them. The proposal and its
> list of guesses really came from an AI agent, and so did the list of clashes.

# Change 47: a copy of a store for another disk

* **Issue:** [#47](https://github.com/radumarias/machined/issues/47)
* **Source:** [sim-change-47](../sources/README.md#sim-change-47)
* **Contract:** the new command [`backup`](../contracts/cli.md) with the rules [E7](../contracts/cli.md#e7) to [E13](../contracts/cli.md#e13), the store's new calls `backup` and `is_fine` with the rules [S22](../contracts/store.md#s22) to [S26](../contracts/store.md#s26), version 2 of [S7](../contracts/store.md#s7), and [what the page about the disk says about folders](../contracts/disk.md#4-constraints)
* **The proposal before the corrections:** [commit 652e3b8](https://github.com/radumarias/machined/tree/652e3b8/docs/proposals/0047-backup)

## Brief

I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok <number of the last write in the copy>`. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

## What the agent guessed

The most expensive first.

| | Guess | Answer |
|---:|---|---|
| 1 | **A running node can't be copied.** It has to be stopped first. The copy is a plain store with what that node had, and no node starts from it | "Fine: I'll stop the node first, I don't need a copy of a store that is running. An ordinary store with what that node had is what I want, I don't need to start a node from the copy." |
| 2 | **It doesn't notice when the copy is on the wrong disk,** because `/mnt/usb` is a plain folder and the disk isn't connected | "Leave it as it is, no refusal and no warning. A copy on my own disk is fine too, I may carry it to the other disk later." |
| 3 | The folder that FOLDER is in has to exist | "Yes, an error, and don't create the folders above it. If `/mnt/usb` isn't there, I forgot to plug in the disk and want to know." |
| 4 | After Ctrl-C, `kill` or a power cut, the unfinished folder stays, and the next `backup` with the same name refuses until it is deleted | **Corrected.** "No, change this: after a power cut, leave the unfinished folder alone, but let the next backup to `monday` simply work, under another working name if it needs one. You're right not to delete old ones, I'll do that myself, as long as the name says that it's unfinished; cleaning up after an ordinary error is right too." |
| 5 | Any name that is taken is refused, also an empty folder | "Yes, refuse it, also when it's empty. I'll always give a new name, like `/mnt/usb/monday`." |
| 6 | No store in `<dir>` means an error and no copy. A store without writes gives `ok 0` | "Yes, give an error and make nothing: if I mistype the name, an empty copy with an `ok` is the last thing I want. For a real store without writes, `ok 0` is right." |
| 7 | A damaged store isn't copied | "Yes, refuse, make nothing, and tell me to run `repair` first. I don't want a copy with holes in it." |
| 8 | Nobody else can use the store until the copy is done | "Fine, I can wait a few minutes. If the store is in use when I start the backup, refuse and tell me that it's in use." |
| 9 | "Exactly what was in it" means keys, values and end times, not the files byte for byte | "Yes, that's what I mean by exactly: the keys, their values and their end times. What I deleted, replaced or what has already ended doesn't have to come along." |
| 10 | A key with a time ends in the copy at the same moment as in the first store | "Yes, the same moment as in the original. I know that an old copy may not show them any more." |
| 11 | It doesn't read the copy back | **Corrected.** "No, change this: read the copy back and check that it's whole and the same before you print `ok`, even if it takes longer. If it isn't, that's an error like any other and there is no `monday`; I don't want to find out on the day I need it." |
| 12 | A FOLDER inside `<dir>` is refused | "Yes, refuse it, anywhere inside `mydir`. A backup must never harm the store that it copies." |
| 13 | Everything is copied each time, and there is no command to bring a copy back | "Fine, a whole copy each time, and I don't need a command to bring it back." |
| 14 | No flag | "Fine, no flag." |

**One limit to answer 11, which the agent can't remove:** what `backup` reads back can come from the computer's memory and not from the disk itself, because the system keeps there what was just written. So it finds a file that is wrong, short or missing. It can't find a disk that says "written" and then loses it.

## What the checking agent found

It read the proposal against every rule, decision and the code, before anybody wrote code. Its own words are in [the issue](https://github.com/radumarias/machined/issues/47#issuecomment-8188380430).

| | Clash | Decision |
|---:|---|---|
| 1 | Damage after the last sync looks like a torn write, and every command except `repair` cuts it off without a word. In a node's store that is nearly every write. So `backup` could print `ok 6` for ten writes, and `repair` would find nothing any more. After a power cut a node's store can also lack writes that this node answered with `ok`. And E11 promised more than [S6](../contracts/store.md#s6) can keep | "If `repair` would set something aside, refuse, change nothing and tell me to run `repair` first; `ok 6` for ten writes is just the half copy I must never take for a good one, and a needless refusal now and then costs me little. Yes, E11 gets the limit 'damage in one place', and the page also says that after a power cut I should start a node once and stop it again before I copy it, because otherwise writes that it answered with `ok` can be missing." |
| 2 | "Nothing is overwritten" had an exception that contradicted the sentence before it: an empty folder that gets the name FOLDER while `backup` runs is replaced | "An empty folder holds nothing that I could lose, so that's not worth a special call or a new package. But word the rule so that it's true, with this one exception in it, and an empty folder that is there when I start is still refused." |
| 3 | The promise about a power cut rests on renaming a folder in one step. No page promises that, the simulated disk can't test it, and FAT may not keep it | "My copies go to USB disks, so the command line page has to name FAT and exFAT and say that after a power cut there I trust a copy only if I saw its `ok`. 'Not tested' names E9 too; what the page about the disk says about folders, the agents may settle." |
| 4 | S7 stops a store after any failed disk call, S23 lets it go on when the other disk fails | "S7 gets a new version that says 'of its own disk'. A broken USB disk is no reason to stop my store, and I don't want two rules that say opposite things." |
| 5 | A copy with the name `snapshot` or `store.tmp` in the folder of any other store breaks that store | "Refuse if the folder that it would go into is a store, whichever one. A backup must never harm any store, and a rule without a list of forbidden names is one that I can remember." |
| 6 | Another command could write into the unfinished folder while `backup` runs | "Refuse others there while `backup` runs, because `ok 10` has to mean the ten writes of my store and nothing that came in between. An empty `lock` in the copy doesn't bother me." |

**One limit to answer 1:** if another command opened the store after the damage and before `backup`, it has already cut off the end. Then nothing is left that `backup` could notice, and it copies what the store has now. The same holds for `repair`, see [change 22](0022-repair.md#what-the-checking-agent-found).

And the small points:

| | Point | Decision |
|---:|---|---|
| 1 | The files of the copy would have had the permissions of any new file | **Corrected.** "No, change this: nobody who couldn't open my store may be able to open the copy, because it's the same data. If the other disk can't keep permissions, as with FAT, make the copy anyway and let the page say so." That is rule [E12](../contracts/cli.md#e12): only the user who ran `backup` may open the copy. Taking over the permissions of `<dir>` wouldn't do, because the copy can belong to another user or group |
| 2 | A store in a folder that can't be written to can't be copied | "Refusing is fine, but say it for `backup` too, and don't call it the way back from a disk that can't be written to. I need no extra way to read such a disk, mine can be written to." |
| 3 | Tidying up after an error can fail too | "Say it as it is: it removes what it made if it can, and otherwise the error names the folder that stayed behind, because I'm the one who deletes it. The next backup to `monday` still works, as I said for guess 4." |
| 4 | A slash at the end of FOLDER | "A slash at the end doesn't count: `usb/monday/` and `usb/monday` are the same place to me." |
| 5 | No criterion checks wrong usage | "The agents may settle that." Now in criterion 4 |
| 6 | How criterion 7 makes a write fail | "'A write fails' is what I mean, I don't ask for more. How the test does it, the agents may settle." |
| 7 | "Written as `compact` writes a store" can only mean the form of the files, not their order | "The agents may settle that, as long as S23 stays true: once there are files in it, a half copy never opens as an empty store." The page says now that only the form is the same |

## Acceptance criteria

All use the command line, unless the criterion says otherwise. "Ten writes" are `put k1 v1` to `put k10 v10`, each a command of its own, in a new folder `shop`. The copies go into a folder `usb` that exists and is empty. To damage a byte is to change it to another value. "Refused" means: nothing on stdout, a message on stderr, exit code 3, and every file and folder in `usb` and `shop` is as before, except for an empty file `lock` in a `shop` that holds a store.

1. **The example from the brief (E7, E8, E12, S22).** *Given* ten writes, *when* I run `minikv shop backup usb/monday`, *then* it prints `ok 10`, nothing on stderr, and exits with 0. `get k3` on `usb/monday` prints `v3`, `scan` prints the same there as on `shop`, and `usb` holds nothing but `monday`. Only the user who ran it may open the folder `usb/monday`, also if everybody may open `shop`. *When* I then run `put k3 new` on `usb/monday`, *then* it prints `ok 11`, and `get k3` on `shop` still prints `v3`. `put k11 v11` on `shop` prints `ok 11` too, and `get k11` on `usb/monday` exits with 1. *When* I run `minikv shop backup usb/tuesday/`, with a slash at the end, *then* it prints `ok 11`, and the copy is at `usb/tuesday`.
2. **What is in it, and what isn't (S22).** *Given* `put milk 2`, `put milk 3`, `put eggs 12`, `del eggs`, `put session anna ttl 1000` and `put brief secret ttl 1`, and two seconds later, *when* I run `backup usb/monday`, *then* it prints `ok 6`, `scan` on the copy prints milk with 3 and session with anna and nothing else, and no file in `usb/monday` holds the text `eggs`, `brief` or `secret`. The same holds if I run `compact` on `shop` first. *Given* a store with a clock that the test moves, and a key put for 1800 seconds at 12:00, *when* `Store::backup` runs at 12:10, *then* the copy has the key at 12:29 and doesn't have it at 12:30.
3. **Nothing is overwritten (E10, S24).** *Given* ten writes, and `usb/monday` is a file, an empty folder, a folder with a file in it, a store with other keys, or a link that leads nowhere, *when* I run `backup usb/monday`, *then* it is refused each time. *Given* there is nothing at `usb/monday`, but an unfinished folder from an earlier try at `usb/monday.unfinished`, with a file in it, *when* I run `backup usb/monday`, *then* it prints `ok 10`, `usb/monday` is the whole copy, `usb/monday.unfinished` is exactly as it was, and nothing else is in `usb`. *Given* a simulated disk with a store, *when* `Store::backup` is called with it as the other disk, *then* it returns `Invalid`, and no file there changes.
4. **No store, wrong place, wrong usage (E11).** *When* I run `backup usb/monday` on a folder that doesn't exist, or on an empty one, *then* it is refused, the first still doesn't exist, and the second is still empty. *Given* ten writes and another store in the folder `other`, *when* I run `backup nowhere/monday`, and there is no folder `nowhere`, or `backup shop/snapshot`, `backup other/snapshot` or `backup other/copy`, or `backup shop/sub/monday` with an empty folder `shop/sub`, *then* it is refused each time, there is still no `nowhere`, nothing in `other` changes, and `get k3` on `shop` prints `v3`. *When* I run `backup` without a folder, or with two, *then* there is nothing on stdout, the usage is on stderr, and the exit code is 2.
5. **A damaged store (E8, E11, S25).** *Given* ten writes and a damaged byte inside the seventh one in `wal`, *when* I run `backup usb/monday`, *then* it is refused, and the message says to run `repair`. *When* I run `repair` and then `backup usb/monday`, *then* that prints `ok 6`, and the copy has no file with `.damaged-` in its name. *Given* a node that is alone in its list of addresses, answered ten writes with `ok` and was killed with `kill -9`, and a damaged byte inside the seventh write in its `wal`, *when* I run `backup usb/monday` on its folder before any other command, *then* it is refused in the same way, no file in the node's folder changes, and `repair` after that still says on stderr that files were set aside.
6. **The folder of a node (E7, E8, E11).** *Given* a node that is alone in its list of addresses and answered `put milk 2` with `ok`, *when* I run `backup usb/monday` on its folder while it runs, *then* it is refused, and the message says that the store is in use. *When* the node is killed with `kill -9` and I run it again, *then* it prints `ok` and a number, `get milk` on the copy prints `2`, `put eggs 12` on the copy works, and there is no file `raft` in it. *When* the node is started again, *then* within 5 seconds `get milk` there gives `value 2`.
7. **A full disk (E8, E9).** *Given* a store with 1,000 writes of 1,000 bytes each, *when* a write to the copy fails after about 100 KB while `backup usb/monday` runs, *then* there is nothing on stdout, a message on stderr, exit code 3, and `usb` is empty again. All commands on `shop` work as before. *When* I run `backup usb/monday` again and no write fails, *then* it prints `ok 1000`.
8. **Stopped at any moment (E9, E10, S7, S23).** *Given* ten writes on a simulated disk, *when* `Store::backup` to a second simulated disk is stopped by a power cut or a failing disk call, at each of its disk calls in turn, *then* `Store::open` on the second disk gives `Corrupt`, or the ten writes with last write 10, or, only if that disk has no file at all, an empty store. After a failing call, the first store still takes a write, which gets number 11. *When* the power of the second disk goes right after `backup` returned, *then* `open` there gives the ten writes. *Given* a store with 20 MB, *when* `minikv shop backup usb/monday` is killed with `kill -9` at different moments, *then* each time there is either nothing at `usb/monday`, or a store with everything that `shop` has. If there is nothing, *when* I run the same `backup` again without cleaning up, *then* it works, and what the killed one left is as it was.
9. **Read back (S26, E9).** *Given* ten writes on a simulated disk, and a second disk that takes everything but gives back a file of the copy with one byte changed, with its last byte missing, or not at all, *when* `Store::backup` runs, *then* it returns an error and no number, for each file of the copy that isn't empty. *Given* a second disk that gives back a whole store with one other value in it, *then* `Store::backup` returns `Corrupt`. In the program, such an error is one like any other: no `ok`, and nothing at `usb/monday`.
10. **Nobody else gets in (E9).** *Given* a store with 20 MB, *when* `backup usb/monday` is at work in `usb/monday.unfinished` and I run `put a 1` on that folder, *then* that exits with 3, and the copy doesn't have `a` when `backup` has printed its `ok`.

**Not tested:** that at FOLDER there is nothing or the whole copy after a power cut (E9), and that the name of the folder survives one (E7). The tests can't cut the power of a real disk, and folders aren't part of the simulated one. That the program removes the copy when reading back finds a difference (E9) is tested only for other errors, unless a test can change a file at the right moment. The review looks at these places in the code.

## Accepted

"Accepted. The examples say what I want, and my corrections are in them. It does promise less than my brief in two places: a disk that says 'written' and then loses it, and a store whose end another command had already cut off. You can't prevent that, so I accept it, as long as the command's own page says both plainly. A private copy is fine, that's stricter than I asked." By the simulated person, on 2026-12-29, before any code.

## Decided during the review

The contract had left two points open. The simulated person decided them on 2026-12-29, after the code was written ([sim-change-47-later](../sources/README.md#sim-change-47-later)):

| | What was open | Decision |
|---:|---|---|
| 1 | What `is_fine` says where there is no store | "No: where there is no store, nothing is fine, and `backup` must then say that there is no store, not 'run `repair`'." |
| 2 | Stray bytes behind the copy's empty log, when the copy is read back | "Yes, that is damage: `repair` would set such a copy aside and a later `backup` of it would be refused, so I want an error and no `ok`." |

The first one is a new sentence in [S25](../contracts/store.md#s25), which is version 2 now. What `backup` says without a store was already in [E11](../contracts/cli.md#e11).
The second one needs no new text: [S26](../contracts/store.md#s26) already says that anything missing, damaged or different in the copy is `Corrupt`.
Hidden tests were added for both, one each. They were written after the code, by the agent that had reviewed it, so they weren't written blind.

## Decided after the attack

The simulated person had said yes to `backup` at c0f3bfa, after the reviewer's report:

"Yes, `backup` may go in. My condition was that the command's own page says plainly what it can't promise, and I looked: the disk that says "written" and then loses it, the end that another command had already cut off, and the power cut on a FAT disk are all there. My USB disks are the untested case, so after a power cut I'll trust a copy there only if I saw its `ok`, as I decided before the code was written."

After that yes and before the merge, an agent that knew nothing about how `backup` was built attacked it, and found what every test and both looks of the reviewer had missed. A second agent repeated all of it. The simulated person decided on 2026-12-29 ([sim-change-47-attack](../sources/README.md#sim-change-47-attack)):

"**I take my yes back until points 1 and 2 are fixed and somebody else has looked at the fix.** I said that I must never take a half copy for a good one, and `ok 0` after ten confirmed writes is exactly that."

| | What the attack found | Decision |
|---:|---|---|
| 1 | The copy of a stopped node can miss writes that this node answered with `ok`, and `backup` still says `ok`. That happens after a power cut, and also without one, if the node was stopped while somebody wrote. Its log shows it, and `backup` never looked there | "Look at the log, and if it goes on after the store, make no copy. A warning on stderr next to an `ok` is one that I'd miss, and a sentence on the page didn't help. A needless refusal now and then costs me little, I said that before. But the message has to tell me what to do, also when the other nodes are gone for good. If the log can't be read, refuse too, because then nobody knows. And say on the page that a node that was off can't know what it missed." |
| 2 | After a copy called `usb/snapshot`, every later copy into `usb` is refused, because `usb` is taken for a store | "Fix it. A folder that is called `snapshot` is no store, only the files count. I don't want a list of forbidden names." |
| 3 | A leftover `monday.unfinished` without any file in it opens as an empty store | "Keep it. It's an empty folder like any other, its name says that it's unfinished, and there is nothing at `monday`." |
| 4 | An empty folder that gets the name FOLDER while `backup` runs is replaced | "Keep it. It still holds nothing that I could lose, and the rule says so." |
| 5 | A name of about 245 to 255 bytes fails, because `.unfinished` is added to it | "Don't build anything for that, say it on the page. My names are like `monday`, and it fails with an error and no half copy." |

Point 1 is the new rule [E13](../contracts/cli.md#e13), point 2 is version 2 of [E11](../contracts/cli.md#e11). The page says the rest.

**One limit to point 1, which no program on one node can remove:** the log shows only what reached this node. If the others went on without it, `backup` prints `ok` and gives no warning.

Two more acceptance criteria:

11. **A node that is behind its own log (E13).** *Given* a node that is alone in its list of addresses, answered ten `put` lines, the last one with `ok 10`, and was killed with `kill -9`, and its `wal` is empty after that, as a power cut can leave it, *when* I run `backup usb/monday` on its folder, *then* there is nothing on stdout, the exit code is 3, `usb` is still empty, `raft` and `raft.synced` are as before, and the message on stderr has the numbers 10 and 0, says to start the node, and names `scan`. *When* the node is started again, `get` there gives the value of the tenth `put`, the node is killed while nobody writes, and I run `backup usb/monday` again, *then* it prints `ok` and a number of at least 10, and the copy has all ten keys. *Given* the same folder with a damaged byte in the middle of `raft`, *when* I run `backup usb/tuesday`, *then* there is nothing on stdout, the exit code is 3, there is no `usb/tuesday`, and the message says that the node's log can't be read.
12. **A copy called `snapshot` (E11).** *Given* ten writes in `shop`, and `backup usb/snapshot` printed `ok 10`, *when* I run `backup usb/tuesday`, *then* it prints `ok 10` too, and `scan` prints the same on both copies as on `shop`. The same holds if the first copy is called `wal` or `wal.synced`. *When* I run `backup usb/snapshot/x`, *then* it is refused, because the copy itself is a store.
