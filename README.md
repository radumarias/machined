# machined

**A small, runnable project that shows how to test code that an AI wrote.**

AI agents write code faster than people can review it, and they write the tests
too. When the same model writes both, both can share the same mistake: the tests
pass and the code is wrong. This project shows a way out, on something real enough
to break: a key-value store that has to survive crashes and copy its data to
other machines.

The name comes from "machined fork": an AI rewrite of a part you already have.
The question is always the same. How do you know that the rewrite is right?

> **In this sample an AI also played the person.** The contracts, the hidden tests and the
> decisions are a person's job. Here an AI wrote them so that the example is complete, and no
> person wrote, reviewed or approved them. Each one says so in its first lines, its commit and its
> pull request. [human/README.md](human/README.md) explains how the line is kept.

## The method

```mermaid
flowchart TB
  H1[Write the contract] --> T[Write the tests<br/>from the contract]
  H1 --> HT[Write the<br/>hidden tests]
  T --> W[Agent 1 writes the code]
  W --> K{Checks}
  K -->|a check fails| H2[Decide: is the code wrong,<br/>or the rule?]
  H2 -->|the code| W
  H2 -->|the rule| H1
  K -->|all pass| X[Agent 2 attacks it]
  X -->|found a break| N[Keep it as a test]
  N --> W
  X -->|found nothing| V[Agent 3 rates the risk]
  V -->|risky, critical or<br/>too many failures| H3[Review it]
  V -->|low| M[Merge, behind a flag]
  H3 --> M
  HT -.-> K
  classDef human fill:#f59e0b,stroke:#92400e,color:#111827
  classDef ai fill:#93c5fd,stroke:#1e40af,color:#111827
  class H1,H2,H3,HT human
  class T,W,X,V,N ai
```

Orange is a person's job, blue is an AI's.

1. **Contract.** A person writes what goes in, what comes out and what must never break.
2. **Tests first.** They come from the contract, before the code: unit, integration and end-to-end tests with real processes.
3. **Rules, not examples.** Property tests and fuzzing try inputs nobody thought of.
4. **Compare with the old code.** The rewrite and the reference get the same input and must agree.
5. **Heavier tools where there is state or a network.** Simulated crashes and lost messages, a TLA+ model, every thread interleaving, Kani and Miri.
6. **An attacker.** An agent that didn't write the code tries to break it. Each break becomes a permanent test.
7. **Decisions stay with a person.** When a check fails, the agent may not decide that the rule was wrong, because weakening a test is the easy way to pass it.
8. **Review by risk.** An agent rates each pull request. [People look only where it counts](docs/REVIEW.md).
9. **Benchmarks.** Each pull request is compared with its base, and a clear slowdown fails.
10. **Easy undo.** New behavior ships [behind a flag](docs/RELEASE.md), and a bad release is switched off, not reverted.
11. **Test the tests.** Mutation testing breaks the code on purpose, and planted bugs show which technique catches what.

## Where to look

| | |
|---|---|
| [PLAN.md](PLAN.md) | What is built, what is in progress and what comes later |
| [Contracts](human/contracts/CONTRACTS.md) | The rules, each with an ID |
| [How the pieces fit together](docs/ARCHITECTURE.md) | The store, its nodes and its files |
| [Review rules](human/REVIEW-RULES.md) | When a person has to look |

The main thing to read will be the timeline: phase by phase, which bugs turned up, which technique
caught them, what it missed, and where the person came in. It only holds measured results, so it grows
as the phases land.
