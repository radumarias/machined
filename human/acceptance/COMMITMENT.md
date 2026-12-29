> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes the hidden tests. No person wrote or approved them.

# Hidden acceptance tests: the promise

The tests exist, but the agents that write the code may not see them. This is the
SHA-256 of the file, committed before any code:

```
8bd8f5a5717efe531310b2c8863ba82224077c4c8a57e9fb896a51d4eb300a2c  acceptance.rs
```

The file joined this folder after the code was finished, with this hash. `git log` shows both
commits. Two things changed afterwards: one helper, see [decision 10](../decisions/0010-the-hidden-test-made-the-same-mistake.md),
and the comments that name the rule of each test.

In a real project, keep hidden tests in a repository or a CI secret that the agent can't read.

## Change 7, flags

Written by a separate agent from the [criteria](../changes/0007-flags.md), before the code was finished, and kept on a branch of its own that the coding agent was told not to open. 23 tests.

```
d1fca78942d6fd121c77357ade975a1992239d9932eaa036a1b487fd079da9d7  flags.rs
```

## Change 20, counting

Written by a separate agent from the [criteria](../changes/0020-count.md), while the code was being written and without reading any of it, and kept on a branch of its own that the coding agent was told not to open. 22 tests. The code was pushed four minutes before this promise, so the commit on that branch is wrong where it says that the code doesn't exist yet.

```
89bc8ce593df89101974610b4e4b68839e4f8c93d6ae57f30ab804a1f87f731b  count.rs
```

The file joined `main` after the change was finished ([#48](https://github.com/radumarias/machined/issues/48)) and runs with every quick check. Only its first lines changed: they say now that anyone may read it.

## Change 21, keys that end by themselves

Written by a separate agent from the [criteria](../changes/0021-expiry.md), before it saw any code of the change, and kept on a branch of its own that the coding agent was told not to open. 44 tests. The first version had 43 and the hash `59ef6a16`. The person then settled an open case of E5 and E6, and one test for it was added. After that only the version of E5 in the comments changed.

```
7d712caae6b39cc95c4c1b621d0673b1653496c47c0cb8dcf1d8ad09db1eabba  expiry.rs
```

The file joined `main` after the change was finished ([#48](https://github.com/radumarias/machined/issues/48)) and runs with every quick check. It had this hash then. Since [change 47](../changes/0047-backup.md) one of its tests names S7 v2 in place of v1. The test itself is the same: it only has the store's own disk, and there both versions say the same.

## Change 22, repair

Written by a separate agent from the [criteria](../changes/0022-repair.md), without reading the code of the change, and kept on a branch of its own that the coding agent was told not to open. 36 tests. The first version had 31 and the hash `de19c3fb`. The person then corrected S18, S20 and S21, and five tests were added for them, for a write after a stopped repair, and for keys with a time.

```
f007387c2f4567101cf0ccce0feacece5eed6d708559820d46a2b6bc51b73384  repair-build.rs
```

The file joined `main` after the change was finished, and after change 42 ([#48](https://github.com/radumarias/machined/issues/48)), and runs with every quick check. So it doesn't have this hash any more. The promised file is still on `hidden/repair-build`. Since the promise a hidden tester, who wrote none of the program, changed this, from the text of the contract:

* **S16 v2:** bytes behind a whole snapshot cost no write. The tests' own count of the writes that can be read says so now. `s16_any_damage_keeps_every_write_up_to_it` and `s20_the_answer_goes_by_the_note_as_it_was` failed without it.
* **S17 v3 and S18 v3:** a store whose note has a broken entry isn't fine, and its files are set aside. `s17_copies_are_made_exactly_when_the_store_is_not_fine` failed without it. Two tests of S18 about stores that are fine check first that the note is whole.
* **S20 v3:** its new words are about using an earlier set, and no test here has one that is the same. Those cases are in `repair-keeps-more.rs`.
* Each test was read again beside the new text of its rule, and its comment names the new version. The others say the same as before.
* `s19_a_second_stop_in_the_next_repair` checks the same cases side by side, to take less time. The first lines say that anyone may read the file.

## Change 18, the new way of sending is the only one

Written by a separate agent from the [criteria](../changes/0018-settle-new-send.md), while the code was being written and without reading any of it, and kept on a branch of its own that the coding agent was told not to open. 16 tests that stay, and 5 for criteria 4 to 6 that run once, before the merge, with the program from before.

```
ffc1cf63df9b1ed4b75a9fbd0e9fb66c89f4f3e908abb542f75e5a3ab64efaf6  new-send-only.rs
428c0ca501882c6dc236612b396cddfb9d060d27f92640dda9164026447ff07a  new-send-only-once.rs
```

## Change 42, repair gives up less

Written by a separate agent from the [criteria](../changes/0042-repair-keeps-more.md), without reading any code of the change or the code of the store before it, and kept on a branch of its own that the coding agent was told not to open. 17 tests.

```
5470a50307e36b458409475823a815e88711cc31089c51d313c28461d7de6498  repair-keeps-more.rs
```

The file joined `main` after the change was finished ([#48](https://github.com/radumarias/machined/issues/48)) and runs with every quick check. No test checks anything else than before. The first lines say now that anyone may read it, two long types got a name, because the linter asked for it, and `s19_a_second_stop_in_the_next_repair` checks the same cases side by side, to take less time.

## Change 47, a copy for another disk

Written by a separate agent from the [criteria](../changes/0047-backup.md), before any code of the change was on its branch, and kept on a branch of its own that the coding agent was told not to open. 47 tests. The first version had 39 and the hash `9f607621`. The person then decided two points that the contract had left open, and one test was added for each. The agent had reviewed the code by then, so those two were not written blind. That version had the hash `4c255d23`. After an attack on `backup` the person added criteria 11 and 12, and six tests came for them. They were written and pushed before the agent read any code of that fix, though it knew the code from before. The same agent had looked for clashes in the proposal before.

```
16c63bf4ad511f77f99c33c9a3bda463251f20c5d3fcbe557e25a4fbe64fb058  backup.rs
```
