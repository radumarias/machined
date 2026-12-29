# Proposal for issue 47: a copy of a store for another disk

**Not accepted.** An AI agent wrote this proposal. It has the person's answers to the guesses and the clashes in it, but the corrected text has no yes yet. It is outside `human/` for that reason: only accepted words go there.

* **Issue:** [#47](https://github.com/radumarias/machined/issues/47), with the brief
* **Everything is in [contract.patch](contract.patch):** the contract pages with their versions, and the new page `human/changes/0047-backup.md` with the guesses, the clashes, the answers and the criteria. An entry for the source is in it too, because that page links to it. `human/rules.json` is not
* **To read it in place:** `git apply docs/proposals/0047-backup/contract.patch`, then open `human/changes/0047-backup.md`

When it is accepted, the human role applies the patch, adds the yes to that page and runs `scripts/contracts.py accept sim-change-47`. This folder goes away then.

## In short

`minikv <dir> backup FOLDER` makes a second store at FOLDER with exactly the keys, values and end times that `<dir>` has at that moment, reads it back, compares it, and prints `ok <number of the last write>`. The copy is an ordinary store (E7, S22, S26) that only you can open (E12), and the first one stays as it is (E8).

The copy is built next to its place, as `FOLDER.unfinished`, and gets its real name in one last step. So at FOLDER there is either nothing or the whole copy (E9, S23). If anything has that name already, `backup` refuses and touches nothing. A folder left by a `backup` that was stopped is never in the way and never removed (E10, S24). `backup` also refuses if there is no store to copy, if `repair` would set files aside, if the store is in use, or if the copy would go into a store (E11, S25).

## What the answers changed

* **New rules:** S25 (`is_fine`), S26 (read back) and E12 (a copy is private). S7 has a version 2: "of its own disk".
* **Changed before anybody accepted them, so still version 1:** E7 to E11 and S22 to S24.
* **The page about the disk** says what is assumed about folders, and the command line page what that means for FAT and exFAT.

## Where an answer can't be kept in full

1. **Reading back (guess 11)** can be served from the computer's memory. It finds a wrong, short or missing file, but not a disk that says "written" and then loses it.
2. **Damage at the end of the log (clash 1)** can't be noticed any more if another command opened the store first, because that one has already cut it off.
