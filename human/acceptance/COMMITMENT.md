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

## Change 21, keys that end by themselves

Written by a separate agent from the [criteria](../changes/0021-expiry.md), before it saw any code of the change, and kept on a branch of its own that the coding agent was told not to open. 43 tests.

```
59ef6a16dab4ce298f728be972391976f1e290561306c734ee97706132237088  expiry.rs
```
