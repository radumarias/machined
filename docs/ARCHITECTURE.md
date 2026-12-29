# How the pieces fit together

```mermaid
flowchart TB
  C[Client] --> L
  subgraph L[Leader process]
    direction TB
    R1[raft<br/>agrees on the order] --> S1[store<br/>applies it]
  end
  subgraph F[Two follower processes]
    direction TB
    R2[raft] --> S2[store]
  end
  R1 <-->|messages| R2
  R1 --> D1[(raft file)]
  S1 --> D2[(wal + snapshot)]
  R2 --> D3[(raft file)]
  S2 --> D4[(wal + snapshot)]
```

| Part | Job | Why it is hard to get right |
|---|---|---|
| `codec` | Turns records into bytes with a checksum, and back | Any bytes may come in |
| `store` | Log, recovery and compaction | Power can go at any moment |
| `group` | Many threads share one disk sync. Built and tested, but the program doesn't use it yet: each write has a sync of its own | Every interleaving of threads |
| `raft` | Elections and log replication | Lost, late and repeated messages |
| `flags` | Which new behavior is on, for one running node | A switch may come at any moment |
| `backup` | Makes a copy in a working folder next to its place and gives it its name when it is whole | Folders aren't part of `Disk`, so the simulator can't cut the power there |
| `Disk` | The only door to storage, apart from the folders themselves | In tests, a simulated disk stands behind it |

`raft` has no clock, no network and no threads inside. That is what lets the simulator try orders of events that would take years to meet in production.
