> **HUMAN PART, WRITTEN BY AI FOR THIS SAMPLE.**
> Normally a person writes this file or corrects and accepts it, before any code exists. No person wrote or approved this text.

# Group commit

Page version 1. Part of the [contracts](CONTRACTS.md). In the code: `minikv::group`.

## 1. Goal

Let many threads write to one log and share its syncs, because a sync is slow. No thread is told that its data is safe before it is.

## 2. Models and calls

<!-- made from group.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class GroupCommit {
    the data that waits for its turn
    new(a log to write to)
    commit(data)
    into_sink()
  }
  GroupCommit --> LogSink : writes to
  GroupCommit --> GroupError : can answer with
  class LogSink {
    <<given from outside>>
    append(data)
    sync()
  }
  class GroupError {
    the data may or may not be in the log
  }
```

**GroupCommit:** Takes data from many threads and makes it durable with few syncs.

| Part | What it is |
|---|---|
| `queue` | the data that waits for its turn |

**LogSink:** The log that the data goes to. The caller brings it.

**GroupError:** The log failed, now or earlier.

| Part | What it is |
|---|---|
| `meaning` | the data may or may not be in the log |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `LogSink.append` | data | nothing. The data is at the end of the log, but not durable yet | I/O error | `append a`, then `append b`: the log holds a, then b |
| `LogSink.sync` | nothing | nothing. Everything appended so far is now durable | I/O error | `append a`, `sync`, power cut: a is there |
| `GroupCommit.new` | a log to write to | a group commit for that log | none | made once, then shared by all threads |
| `GroupCommit.commit` | data | nothing, once the data is durable | GroupError | ten threads commit at the same time: each one waits until its own data is safe, and one or two syncs can be enough for all |
| `GroupCommit.into_sink` | nothing | the log. The group commit is gone | none | used at the end, to get the log back |

<!-- end of the generated part -->

`commit` is called from many threads at once.

## 3. Rules

* <a id="g1"></a>**G1 v1 Durable before Ok.** `commit` returns `Ok` only after a `sync` that began after this data was appended, and that succeeded.
* <a id="g2"></a>**G2 v1 Once, whole.** Each accepted item reaches the sink exactly once, in one `append` call of its own.
* <a id="g3"></a>**G3 v1 No stuck thread.** Every `commit` returns.
* <a id="g5"></a>**G5 v1 Grouping.** The sink's `sync` runs without holding the lock that `commit` needs to queue data, so that one sync can serve many threads.

## 4. Constraints

None beyond the rules. The sink decides where the data goes.

## 5. When things fail

* <a id="g4"></a>**G4 v1 Failure is shared.** After the sink fails once, the sink is not called again and every later `commit` returns `GroupError`. A `commit` that is still waiting returns `Ok` if a sync already made its data durable (G1), and `GroupError` if not. So `GroupError` means "maybe in the log", never "not in the log".
  *Depends on:* [G1 v1](#g1)
  *Decided in:* [decision 3](../decisions/0003-what-an-error-promises.md)

## 6. Out of scope

Reading the log, taking back data that is already queued, and going on after the sink failed.
