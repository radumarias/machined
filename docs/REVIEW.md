# How a pull request gets its review

The rule is in [human/REVIEW-RULES.md](../human/REVIEW-RULES.md). As a picture:

```mermaid
flowchart TB
  PR["🟦 Pull request"]:::agent --> A["🟪 Another agent reviews it,<br/>rates risk and criticality"]:::other
  A -->|a bug| PR
  A --> Q1{"⬜ Changes a contract or<br/>loosens a test?"}:::auto
  Q1 -->|yes| H["🟧 One person looks"]:::person
  Q1 -->|no| Q2{"⬜ Three or more<br/>failed attempts?"}:::auto
  Q2 -->|yes| H
  Q2 -->|no| Q3{"⬜ Risky or<br/>critical?"}:::auto
  Q3 -->|yes| H
  Q3 -->|no| M["⬜ Merge"]:::auto
  H -->|"yes, to this commit"| M
  H -->|the rule is unclear| S["🟧 Fix the contract"]:::person
  S --> PR
  classDef person fill:#f59e0b,stroke:#92400e,color:#111
  classDef agent fill:#3b82f6,stroke:#1e3a8a,color:#fff
  classDef other fill:#a855f7,stroke:#581c87,color:#fff
  classDef auto fill:#e5e7eb,stroke:#6b7280,color:#111
```

🟧 a person, 🟦 the coding agent, 🟪 an independent agent, ⬜ CI. **In this sample an AI played the person.**

`scripts/review-gate.py` enforces this in CI. It is red until an independent agent has rated exactly this version, and until a person has said yes to it where one is needed. Real examples: [#19](https://github.com/radumarias/machined/pull/19) had low
ratings and was merged with no human. [#15](https://github.com/radumarias/machined/pull/15) was critical and waited for one.
