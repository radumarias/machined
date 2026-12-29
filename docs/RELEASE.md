# Releases that are easy to undo

New behavior ships switched off, behind a flag, which is an on/off switch in the running program. Switching it on is a step of its own, one node at a time. Switching it off needs no new program and no restart.

```mermaid
flowchart TB
  D["🟧 Person: says beforehand<br/>what well means"]:::person --> A["⬜ Merge the change,<br/>flag off"]:::auto
  A --> B["⬜ Flag on for one node"]:::auto
  B --> C{"⬜ Health check"}:::auto
  C -->|good| E["⬜ Flag on for every node"]:::auto
  C -->|bad| F["⬜ Flag off"]:::auto
  F --> G["🟦 Find the cause, fix it"]:::agent
  G --> A
  E --> H["🟦 Settled: remove<br/>the flag from the code"]:::agent
  classDef person fill:#f59e0b,stroke:#92400e,color:#111
  classDef agent fill:#3b82f6,stroke:#1e3a8a,color:#fff
  classDef other fill:#a855f7,stroke:#581c87,color:#fff
  classDef auto fill:#e5e7eb,stroke:#6b7280,color:#111
```

🟧 a person, 🟦 the coding agent, 🟪 an independent agent, ⬜ a script or CI

## A release that goes wrong

**This is staged.** [A bug](../experiments/release/bug.patch) was put into the new way of sending entries: the leader forgets a node that restarts. [A script](../experiments/release/run.py) starts three real
nodes on one machine. Four clients write all the time. The script switches the flag on for the leader, restarts another node, as happens in any week, and looks at all nodes ten times a second. A node that stands still for one
second while the others move on by 100 writes or more is not well.

Each case ran five times. The numbers are the lowest and the highest.

The flag was `new-send`. It is settled and gone since [change 18](../human/changes/0018-settle-new-send.md), so the script builds the program from the last commit that has it.

<!-- release:start -->

| What | Measured |
|---|---:|
| With the flag: from the restart to the bad health check | 1.07 to 1.09 s |
| With the flag: from there until all nodes are well | 0.09 to 0.19 s |
| With the flag: slowest write | 22 to 23 ms |
| With the flag: how far the one node fell behind | 3,247 to 3,347 writes |
| Without a flag: from the bad health check until all are well, with the old program at hand | 0.40 to 0.60 s |
| Without a flag: slowest write | 216 to 277 ms |

<!-- release:end -->

What the numbers say, and what they don't:

* **With the flag** only one node had trouble, no node had to restart to undo it, and no write took longer than usual.
* **Without it** the old program had to go back to every node, one after the other. Each restart costs a new leader or a node that has to catch up, and some writes waited for that.
* On one machine with the old program ready both are fast. In real life the difference is what comes on top without a flag: finding the last good version, building it, and rolling it out to machines far away.
* The health check only sees what it looks for. If a bug gives wrong answers at full speed, this check says that all is well.

## What a flag can't undo

A flag switches behavior. It doesn't change files that were already written. If a release writes a new form of the log and goes wrong, switching it off leaves files that the program before it can't open.

[This was tried](../experiments/release/format.sh), also staged, with the check that compares every pull request with `main`:

A *simulated life* is one run of the store on a pretend disk: a few dozen writes in a random order, with power cuts and failing disk calls in between, and then a look at what is left.

<!-- format:start -->

| Release | Can the new program open old stores? | Can the old program open new stores? |
|---|---|---|
| One release that reads and writes the new form | yes | **no, in 20,000 of 20,000 simulated lives** |
| First release: it only reads the new form | yes | yes |
| Second release: it writes the new form too | yes | yes |

<!-- format:end -->

So a new form takes two releases. CI is red for anything that tries it in one.
