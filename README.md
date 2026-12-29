# machined

**A small, runnable project that shows how to test code that an AI wrote.**

AI agents write code faster than people can review it, and they write the tests
too. When the same model writes both, both can share the same mistake: the tests
pass and the code is wrong. This project shows a way out, on something real enough
to break: a key-value store that has to survive crashes and copy its data to
other machines.

The name comes from "machined fork": an AI rewrite of a part you already have.
The question is always the same. How do you know that the rewrite is right?

## How the method works

1. **A person writes the contract first.** What goes in, what comes out, what must never break.
2. **The tests come from the contract, before the code.** Property tests, fuzzing, a comparison with the old code.
3. **One AI agent writes the code.** It never sees the hidden acceptance tests.
4. **Another agent attacks it.** It doesn't see the author's reasoning. Every input that breaks the code becomes a permanent test.
5. **Heavier tools go where there is state or a network.** A TLA+ model, simulated crashes and lost messages, thread interleavings.
6. **When a check fails, a person decides** whether the code is wrong or the rule is. The agent may not decide that, because the easy way to pass a test is to weaken it.
7. **The tests get tested too.** Mutation testing breaks the code on purpose, and a set of planted bugs records which technique catches what.

## Who wrote what

> **In this sample an AI also wrote the human parts**: the contracts, the hidden
> tests and the decisions. No person wrote, reviewed or approved them. They are here so
> that you can see a complete example. In a real project they are yours to write.

Each of those parts says so in its first lines, in its commit (`Role: human
(AI-simulated)`) and in its pull request. [human/README.md](human/README.md) explains how the
line is kept.

## Status

[PLAN.md](PLAN.md) lists the phases: Rust first, then a rewrite in Blood, and later
proofs with Lean (through Aeneas) and Rattle for the small critical core.

Under construction. Done so far: [the contracts](human/contracts/CONTRACTS.md) and
[the reference store](crates/reference/src/lib.rs) that plays the old code.
