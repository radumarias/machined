# Proposal for issue 47: a copy of a store for another disk

**Not accepted.** An AI agent wrote this proposal, and nobody has agreed to it yet. It is outside `human/` for that reason: only accepted words go there.

* **Issue:** [#47](https://github.com/radumarias/machined/issues/47), with the brief
* **Contract:** [contract.patch](contract.patch) changes two pages, their `.toml` files and the table of the contracts: the command line (page version 6, new rules E7 to E11) and the store (page version 8, new call `Store.backup`, new rules S22 to S24)
* **To read it in place:** `git apply docs/proposals/0047-backup/contract.patch`, then open `human/contracts/cli.md` and `human/contracts/store.md`

When it is accepted, the human role applies the patch with its corrections, writes `human/changes/0047-backup.md` and runs `scripts/contracts.py accept`. This folder goes away then.

## In short

`minikv <dir> backup FOLDER` makes a second store at FOLDER with exactly the keys, values and end times that `<dir>` has at that moment, and prints `ok <number of the last write>`. The copy is an ordinary store (E7, S22), and the first one stays as it is (E8).

The copy is built next to its place, as `FOLDER.unfinished`, and gets its real name in one last step. So at FOLDER there is either nothing or the whole copy, also after a power cut (E9, S23). If anything has that name already, `backup` refuses and touches nothing (E10, S24). It also refuses if there is no store to copy, or a damaged one, or one that is in use (E11).

## Guesses

What the brief didn't say and the agent filled in, the most expensive one first.

1. **A running node can't be copied.** `backup` works on a folder, like the other commands, so a node has to be stopped first. It then copies that node's own store, which may be behind the others, and not the node's own files. The copy is a plain store: every command works on it, but no node starts from it. Copying a running node would be a much larger change, in another part.
2. **It doesn't notice when the copy is on the wrong disk.** If `/mnt/usb` is there as a plain folder and the disk isn't connected, the copy is made on your own disk, with `ok`. The other choice: refuse, or warn, when both are on the same disk. Then a copy on the same disk needs a way to say that you mean it.
3. **The folder that FOLDER is in has to exist.** `backup` makes `monday`, but not `/mnt/usb`. That catches the disk that isn't connected when `/mnt/usb` is missing altogether. The other commands do make all folders.
4. **After Ctrl-C, `kill` or a power cut, the person cleans up.** `/mnt/usb/monday.unfinished` stays behind, and the next `backup` to `monday` refuses and says so, until you delete it. So `backup` never deletes anything that it didn't make in the same run. After a full disk or another error it does clean up itself. The other choice: it removes what a stopped `backup` left. That is more convenient, but then it deletes a folder because of its name and what is in it.
5. **Any name that is taken is refused, also an empty folder.** That is the strict reading of "never overwrites anything". So a folder made with `mkdir` first doesn't work, and neither does the place where a disk is mounted: `/mnt/usb` itself is no FOLDER, `/mnt/usb/monday` is.
6. **No store in `<dir>` means no copy.** For a mistyped name, `backup` exits with 3 and makes nothing, as `repair` does. `count` and `scan` would make an empty store there. An empty copy with `ok 0` could be taken for a good one. A store that exists and has had no writes gives `ok 0` and an empty copy.
7. **A damaged store isn't copied.** `backup` exits with 3 and makes nothing. Run `repair` first.
8. **Nobody else can use the store meanwhile.** Other commands on `<dir>` are refused until `backup` is done, as with `scan`. With a large store and a slow disk that can take minutes.
9. **"Exactly what was in it" means the keys, the values and the end times, and not the files byte for byte.** The copy looks like a store right after `compact`. Deleted keys, keys that have ended, replaced values and the files that `repair` set aside are not in it.
10. **A key with a time ends in the copy at the same moment as in the first store.** So in a copy that you open a month later, such keys may be gone.
11. **It doesn't read the copy back.** It trusts the disk when that says that everything is written. If the copy gets damaged later, the commands say so when you use it.
12. **A FOLDER inside `<dir>` is refused,** because a folder named `snapshot` there would break the store.
13. **Everything is copied each time,** and there is no command to bring a copy back: it is a store, so use it, or `backup` it to where you want it.
14. **No flag,** because the commands on a folder have none.

## Acceptance criteria

All use the command line, unless the criterion says otherwise. "Ten writes" are `put k1 v1` to `put k10 v10`, each a command of its own, in a new folder `shop`. The copies go into a folder `usb` that exists and is empty. "Refused" means: nothing on stdout, a message on stderr, exit code 3, and every file and folder in `usb` and `shop` is as before, except for an empty file `lock` in a `shop` that holds a store.

1. **The example from the brief (E7, E8, S22).** *Given* ten writes, *when* I run `minikv shop backup usb/monday`, *then* it prints `ok 10`, nothing on stderr, and exits with 0. `get k3` on `usb/monday` prints `v3`, `scan` prints the same there as on `shop`, and `usb` holds nothing but `monday`. *When* I then run `put k3 new` on `usb/monday`, *then* it prints `ok 11`, and `get k3` on `shop` still prints `v3`. `put k11 v11` on `shop` prints `ok 11` too, and `get k11` on `usb/monday` exits with 1.
2. **What is in it, and what isn't (S22).** *Given* `put milk 2`, `put milk 3`, `put eggs 12`, `del eggs`, `put session anna ttl 1000` and `put brief secret ttl 1`, and two seconds later, *when* I run `backup usb/monday`, *then* it prints `ok 6`, `scan` on the copy prints milk with 3 and session with anna and nothing else, and no file in `usb/monday` holds the text `eggs`, `brief` or `secret`. The same holds if I run `compact` on `shop` first. *Given* a store with a clock that the test moves, and a key put for 1800 seconds at 12:00, *when* `Store::backup` runs at 12:10, *then* the copy has the key at 12:29 and doesn't have it at 12:30.
3. **Nothing is overwritten (E10, S24).** *Given* ten writes, and `usb/monday` is a file, an empty folder, a folder with a file in it, a store with other keys, or a link that leads nowhere, *when* I run `backup usb/monday`, *then* it is refused each time. The same holds if there is nothing at `usb/monday`, but a folder with a file in it at `usb/monday.unfinished`; the message then names `monday.unfinished`. *Given* a simulated disk with a store, *when* `Store::backup` is called with it as the other disk, *then* it returns `Invalid`, and no file there changes.
4. **No store, wrong place (E11).** *When* I run `backup usb/monday` on a folder that doesn't exist, or on an empty one, *then* it is refused, the first still doesn't exist, and the second is still empty. *Given* ten writes, *when* I run `backup nowhere/monday`, and there is no folder `nowhere`, or `backup shop/snapshot`, *then* it is refused, there is still no `nowhere`, and `get k3` on `shop` prints `v3`.
5. **A damaged store (E11).** *Given* ten writes and a damaged byte inside the seventh one in `wal`, *when* I run `backup usb/monday`, *then* it is refused. *When* I run `repair` and then `backup usb/monday`, *then* that prints `ok 6`, and the copy has no file with `.damaged-` in its name.
6. **The folder of a node (E7, E8, E11).** *Given* a node that is alone in its list of addresses and answered `put milk 2` with `ok`, *when* I run `backup usb/monday` on its folder while it runs, *then* it is refused. *When* the node is killed with `kill -9` and I run it again, *then* it prints `ok` and a number, `get milk` on the copy prints `2`, `put eggs 12` on the copy works, and there is no file `raft` in it. *When* the node is started again, *then* within 5 seconds `get milk` there gives `value 2`.
7. **A full disk (E9, E8).** *Given* a store with 1,000 writes of 1,000 bytes each, *when* `backup usb/monday` runs and can't write more than 100 KB into one file, *then* there is nothing on stdout, a message on stderr, exit code 3, and `usb` is empty again. All commands on `shop` work as before. *When* I run `backup usb/monday` again without that limit, *then* it prints `ok 1000`.
8. **Stopped at any moment (E9, S23).** *Given* ten writes on a simulated disk, *when* `Store::backup` to a second simulated disk is stopped by a power cut or a failing disk call, at each of its disk calls in turn, *then* `Store::open` on the second disk gives `Corrupt`, or the ten writes with last write 10, or, only if that disk has no file at all, an empty store. After a failing call, the first store still takes a write, which gets number 11. *When* the power of the second disk goes right after `backup` returned, *then* `open` there gives the ten writes. *Given* a store with 20 MB, *when* `minikv shop backup usb/monday` is killed with `kill -9` at different moments, *then* each time there is either nothing at `usb/monday`, or a store with everything that `shop` has.

Not tested: that the *name* of the folder survives a power cut (E7), because the tests can't cut the power of a real disk. The review has to look at that place in the code.
