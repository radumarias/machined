---
name: write-contract
description: Turn a wish into a contract a person can accept. Use when someone describes something new or different they want, in writing or by talking, before any code.
---

# Write the contract

**You need:** a brief from a person. A few sentences are enough: what they want, for whom, one or two examples. A person may also bring a full contract; then only check it for gaps.

1. **Listen.** If something is missing that you can't guess safely, ask one question at a time, the most important first. Stop asking as soon as a sensible guess would do.
2. **Look at what exists:** `human/contracts/`, `human/decisions/`, `docs/RULES.md`. Use the names that are already there.
3. **Open an issue** with the form "A change". It holds the brief in the person's words, the acceptance criteria and the link to the contract.
4. **Write the contract** in the form of `human/contracts/store.md`: goal, models and calls, rules, constraints, when things fail, out of scope. A new part gets a new page and a `.toml`. A small change edits the page it belongs to.
   * Every rule has an ID, a version and a name, and could be shown wrong by one example. "Fast" is not a rule. "Within 1 second" is.
   * A changed rule gets the next version. Never reuse an ID.
   * Write the calls so that somebody who can't read code understands them, each with an everyday example.
   * Say what happens when things fail, and what the change does to files that already exist.
5. **Write the acceptance criteria** as *given, when, then*, with real values. Three to eight. They become the hidden tests.
6. **List your guesses:** everything the brief didn't say and you filled in. This list is what the person really has to read. The most expensive guess comes first.
7. **Run `check-contract`** in another session and add what it found.
8. **Read it back:** a few sentences, then the guesses, then the clashes. Ask for a yes or for corrections. Silence, "hm" or "looks interesting" is no yes.
9. **When they accept:** write `human/changes/<issue>-<name>.md` with the brief, their key words as quotes, the corrections, who accepted it and when, and the criteria. Add a source to `human/sources/`. Run
   `scripts/contracts.py write`, then `scripts/contracts.py accept <source>`. Commit all of it with `Role: human`.

**Done when** the contract is on a branch, `scripts/contracts.py check` complains only about rules that have no code or test yet, and the person said yes.
