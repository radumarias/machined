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
