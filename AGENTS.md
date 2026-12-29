# How work is done here

This file is for every coding agent. It is the whole method in short; each step has a skill in `skills/` with the details.
Use the skill when its step comes up, also when nobody names it. "Build this contract" or "I want keys to expire" is enough.

**One rule carries the rest: whoever writes the code never decides what is correct.**

| Step | Who | Skill |
|---|---|---|
| 1. A short brief: what is wanted, and a few examples | A person | `write-contract` |
| 2. The full contract, with a list of guesses | An agent proposes | `write-contract` |
| 3. Does it clash with anything we already have? | Another agent | `check-contract` |
| 4. Correct and accept | **A person** | `write-contract` |
| 5. Hidden tests from the examples | An agent in a session of its own | `write-hidden-tests` |
| 6. Tests first, then code, until every check passes | The coding agent | `build-change` |
| 7. Rate the risk and review | An agent that didn't write it | `review-change` |
| 8. Merge if it is low, else ask | The agent, or **a person** | `review-change` |

## When to come back to the person

After step 4 you work alone, to the end, merge included. You come back only when

* the reviewer's rating or `human/always-risky.json` asks for a person;
* three attempts failed;
* the contract would have to change, or a test would have to get weaker;
* the brief and the contract disagree.

Collect the questions and ask them in one short list. Go on with everything that doesn't depend on the answers. "It would be good to know" is no reason to stop: choose, and write the
choice into `docs/CHOICES.md` with its reason.

## What a person says counts, however it is said

A person can write a brief, a contract or a decision, or just say it to you, here or in a chat that coordinates other sessions. You write the files. It counts as accepted only after you read back a short
version with your guesses in it and they clearly said yes. A later "actually, make it 30 seconds" is a change of the contract: new version, new yes. Quote their key words apart from yours, and record
where they said it (`human/sources/`). If you can't write to the repository, hand the text to a session that can.

## Fixed rules

* `human/` belongs to people. Only a commit with the trailer `Role: human` may touch it, and only with words a person accepted. In this sample an AI played the person, and every such text says so.
* **The session that writes the code records no yes and changes no accepted rule**, not even with the person's words in hand. The session that talked with the person does that. If a rule turns out unclear while you build, ask and wait for its commit.
* What is recorded in `human/rules.json` is never replaced. A new text gets a new version, also if the old one was never merged. If `main` took the number in the meantime, take the next one. A merge with a conflict in `human/` is the person's side to solve.
* Never open hidden tests, their branch (`hidden/...`) or their run's output beyond the names of the rules that failed.
* Never weaken, skip or delete a test to make a check pass. If a test is wrong, stop and say why.
* Every commit has a trailer: `Role: author (AI)`, `tester (AI)`, `hidden tester (AI)`, `reviewer (AI)`, `attacker (AI)`, `scaffolding (AI)` or `human`.
* Every function that carries out a rule, and every test, says so: `// rule: S4 v1`.
* New behavior is off by default, behind a flag (`human/contracts/flags.md`), unless its contract says why not.

## Two short ways

* **A bug:** the contract is right and the code doesn't keep it. Open an issue, write a test that fails, then `build-change` and `review-change`. No new contract.
* **Tooling, documents, checks:** open an issue that says how we know that it works. Then the same.

## One agent, one role

The steps that say "another agent" need another session, because one that knows the code can't write honest hidden tests for it. Start one if you can. If you can't, ask the person or the chat that
coordinates to start it, and give the exact words to say. Never play two of these roles in one session.

## The checks

| Command | What it runs |
|---|---|
| `scripts/check.sh quick` | complexity, rules and links, build, lint, all tests. About a minute |
| `scripts/compare.sh` | this version against the one on `main`: answers, files, cost |
| `scripts/check.sh deep` | long simulations, thread interleavings, Miri, fuzzing, the TLA+ trace. About five minutes |
| `scripts/attempt.sh <part>` | the checks of one part, and counts the attempt |
| `scripts/review-gate.py` | whether the right people looked |

CI runs the same scripts. Nothing here depends on one tool's settings or hooks.

## What the contracts cover

[human/contracts/CONTRACTS.md](human/contracts/CONTRACTS.md) lists the parts. [docs/RULES.md](docs/RULES.md) leads from each rule to its code and tests. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
shows how the parts fit together.
