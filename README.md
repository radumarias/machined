# machined

**A small, runnable project that shows how to test code that an AI wrote.**

**New here? Start with [the tutorial](docs/TUTORIAL.md).** It needs no knowledge of Rust or of this project.

*An agent is an AI that works on its own, step by step. A contract is a page in plain words that says what a program must do. A repo is the folder with all of the project and its history.*

AI agents write code faster than people can review it, and they write the tests too. When the same model writes both, both can share the same mistake: the tests pass and the code is wrong. This project shows a way
out, on something real enough to break: a key-value store that has to survive crashes and copy its data to other machines.

The name comes from "machined fork": an AI rewrite of a part you already have. The question is always the same. How do you know that the rewrite is right?

> **In this sample an AI also played the person.** The contracts and the decisions are a person's job. Here an AI wrote them so that the example is complete, and no person wrote, reviewed or approved them. Each one
> says so in its first lines and its commit. [human/README.md](human/README.md) explains how the line is kept. The wishes that a real person had for this project are kept apart, in [human/sources](human/sources/README.md).

## The method

**One rule carries the rest: whoever writes the code never decides what is correct.**

```mermaid
flowchart TB
  B["🟧 Say what you want,<br/>with an example"]:::person --> P["🟦 Propose a contract<br/>and list the guesses"]:::agent
  P --> C["🟪 Look for clashes with<br/>what exists"]:::other
  C --> A{"🟧 Correct it,<br/>accept it"}:::person
  A --> HT["🟪 Write hidden tests"]:::other
  A --> T["🟦 Tests first,<br/>then code"]:::agent
  T --> K{"⬜ Checks in CI"}:::auto
  HT -.-> K
  K -->|red| T
  K -->|red three times| R
  K -->|green| V["🟪 Review it and<br/>rate the risk"]:::other
  V -->|found something| T
  V -->|low| M["⬜ Merge,<br/>flag off"]:::auto
  V -->|risky, critical,<br/>or a rule changes| R["🟧 Look at it"]:::person
  R --> M
  M --> S["⬜ Flag on for one node,<br/>health check"]:::auto
  S -->|bad| O["⬜ Flag off"]:::auto
  O --> T
  classDef person fill:#f59e0b,stroke:#92400e,color:#111
  classDef agent fill:#3b82f6,stroke:#1e3a8a,color:#fff
  classDef other fill:#a855f7,stroke:#581c87,color:#fff
  classDef auto fill:#e5e7eb,stroke:#6b7280,color:#111
```

🟧 a person, 🟦 the coding agent, 🟪 an independent agent that didn't write the code, ⬜ CI or a script

1. **Contract.** A person says in a few sentences what they want. An agent turns that into rules with examples, and lists every guess it made. [The contracts](human/contracts/CONTRACTS.md) can be read without knowing Rust.
2. **Clash check.** Another agent compares the proposal with every rule and decision so far, before any code exists. The person decides each clash.
3. **Hidden tests.** Another agent turns the acceptance criteria into tests that the coding agent never sees.
4. **Tests first.** Unit, integration and end-to-end tests with real processes, then thousands of random inputs that nobody thought of (property tests and fuzzing).
5. **Heavier tools where there is state or a network.** Simulated crashes and lost messages, a model of the protocol in TLA+, and tools that try every order in which parallel steps can happen (loom) or look for forbidden memory access (Miri).
6. **Two comparisons.** *With a reference:* a slow and simple store that is easy to believe gets the same input, and both must agree. That finds a wrong rewrite. *With the version on `main`:* every pull request must give the same answers, read the other's files and cost
   no more. That finds what a change broke by accident.
7. **Links.** Each rule has a number and a version, and code and tests name the one they follow. [CI finds rules without a test and code behind an old version](docs/RULES.md).
8. **An attacker.** An agent that didn't write the code tries to break it. Each break becomes a permanent test.
9. **Review by risk.** An independent agent rates each pull request. [People look only where it counts](docs/REVIEW.md).
10. **Limits.** No function with more than ten ways through it. A change that is clearly slower than `main` is red.
11. **Easy undo.** New behavior ships [behind a flag](docs/RELEASE.md), and a bad release is switched off in place.
12. **Test the tests.** Mutation testing breaks the code on purpose, and planted bugs show [which technique catches what](docs/RESULTS.md).

## Is it worth it?

We built [three features twice](experiments/both-ways/README.md), once by an AI with its own tests and once with the whole method. **Here it wasn't.** The method cost 5.5 times as much AI, 75.17 dollars against 13.61, and it didn't let fewer bugs
through: four against two, or six against two if the two failed final checks count. The most instructive one came from a contract that promised less than the person had asked for, and everything built from it agreed.

What it did bring: questions asked before the code and not after it, three bugs in `repair` that never got in, and simpler functions. The program already had very good tests, which the method had made, and that helped the plain side too.
So the full method is for the parts where a mistake is expensive.

**For a small change there is a lighter way,** and we measured it too. [One more feature was built three ways](experiments/three-ways/README.md). *Light* means: ask first, then build with the agent's own tests, then one review by another agent with the person's words beside it. It cost 10.02 dollars, against 3.78 for plain
and 22.25 for the full method. Its one review stopped a bug that loses data, and that bug got into the other two. It is one feature and no proof.

## Where to look

| | |
|---|---|
| [**Timeline**](TIMELINE.md) | Phase by phase: which bugs turned up, what caught them, what missed them, where the person came in |
| [Results](docs/RESULTS.md) | Planted bugs against every technique, mutation testing, what it costs |
| [Tutorial](docs/TUTORIAL.md) | How to use the method, step by step, for people |
| [AGENTS.md](AGENTS.md) and [skills](skills) | The same for coding agents |
| [Interactive page](docs/index.html) | The story with moving diagrams. GitHub shows only its source: run `scripts/bundle-page.py` and open `.work/page.html` |
| [Contracts](human/contracts/CONTRACTS.md), [rules](docs/RULES.md), [decisions](human/decisions) | What the program promises, and why |
| [How the pieces fit together](docs/ARCHITECTURE.md) | The store, its nodes and its files |
| [Releases](docs/RELEASE.md) | A release that goes wrong, and what a flag can't undo |
| [Plan](PLAN.md) | What is built, what isn't |

## Try it

You need Rust, and for the checks also Python with `pip install lizard==1.26.2`.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir put session anna ttl 1800
    cargo run -p minikv -- mydir count
    cargo run -p minikv -- mydir repair
    cargo run -p minikv -- mydir backup copy-of-mydir
    scripts/check.sh quick

* **Before your first key with a `ttl`:** a program from before this feature won't open that folder until such keys have ended and `compact` ran. Nothing is lost by going back, it just waits.
* **`repair` gives up what comes after the damage,** and it says so. The old files stay in the folder as copies, but the program can't put them back.
* **`backup` trusts the disk** when that says that the copy is written. It reads the copy back, but that can come from the computer's memory. On FAT and exFAT, which many USB disks have, trust a copy after a power cut only if you saw its `ok`.
