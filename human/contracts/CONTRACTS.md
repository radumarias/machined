> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file, before any code exists. No person wrote or approved this text.

# Contracts

Page version 3. A contract says what a part takes in, what it gives back and what it must never break. Each part has a page of its own.
Every rule has an ID and a version, like `S4 v1`. Code, tests, decisions and pull requests refer to rules by ID.
Signatures are part of the contract. How the inside works is up to the author.

## The parts

| Section | Part | What it is about | Rules |
|---:|---|---|---|
| 0 | [Disk](disk.md) | The world the code lives in: files, crashes and failures | no IDs |
| 1 | [Codec](codec.md) | Records as bytes with a checksum, and back | C1 to C6 |
| 2 | [Store](store.md) | Keys and values that survive a crash | S1 to S15 |
| 3 | [Group commit](group.md) | One sync for many threads | G1 to G5 |
| 4 | [Replication](raft.md) | Several nodes that agree on one log | R1 to R8 |
| 5 | [Command line](cli.md) | The `minikv` program | E1, E5 and E6 |
| 6 | [A node](node.md) | One member of a replicated store, as a real process | N1 to N6 |
| 7 | [Flags](flags.md) | Switching new behavior on and off for one node while it runs | F1 to F8 |

Sections 0 to 6 used to be one file, with a section for each part. Where a decision or a comment in the code says
"section 0 of the contracts", the number in this table is meant.

## What is on a page

1. **Goal:** what the part is for, in a sentence or two.
2. **Models and calls:** what there is, what each call takes and returns, and an example of each. This part is made from the
   `.toml` file next to the page.
3. **Rules:** what must always hold.
4. **Constraints:** limits, file names and layouts.
5. **When things fail:** the rules about damage and failure.
6. **Out of scope:** what nobody should expect.

[The table of rules](../../docs/RULES.md) shows which code carries a rule out and which tests check it.
