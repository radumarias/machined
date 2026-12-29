# How a pull request gets its review

The rule is in [human/REVIEW-RULES.md](../human/REVIEW-RULES.md). As a picture:

```mermaid
flowchart TB
  PR[Pull request] --> A[Another AI agent reviews it<br/>and rates risk and criticality]
  A --> Q1{Changes a contract,<br/>or loosens a test?}
  Q1 -->|yes| H[One person reviews]
  Q1 -->|no| Q2{3 or more<br/>failed attempts?}
  Q2 -->|yes| H
  Q2 -->|no| Q3{Risky or<br/>critical?}
  Q3 -->|yes| H
  Q3 -->|no| M[Merge]
  H -->|approved| M
  H -->|the rule is unclear| S[A person fixes the contract]
  S --> PR
  classDef human fill:#f59e0b,stroke:#92400e,color:#111827
  classDef ai fill:#93c5fd,stroke:#1e40af,color:#111827
  class H,S human
  class A ai
```

Orange is a person's job. **In this sample an AI played that part.**
