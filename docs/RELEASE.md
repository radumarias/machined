# Releases that are easy to undo

> Planned, not built yet. This page describes what the release phase will show.

New behavior ships switched off, behind a flag. Turning it on is a separate step, one
node at a time, and turning it off needs no code change.

```mermaid
flowchart TB
  A[Merge the change,<br/>flag off] --> B[Turn the flag on<br/>for one node]
  B --> C{Health check}
  C -->|good| D[Turn it on<br/>for every node]
  C -->|bad| E[Turn the flag off]
  E --> F[Record the cause,<br/>fix it, try again]
  D --> G[Settled: remove<br/>the flag from the code]
```

**What a flag can't undo:** data that was already written in a new format. So the old
code has to be able to read the new format before the flag goes on anywhere.
