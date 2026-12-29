# What caught what

Made by `scripts/timeline.py write`. Only measured numbers.

## Planted bugs

One agent made 20 small changes to the finished code, at commit `8954b17`. 16 break a rule, 4 are harmless and test for false alarms. It saw the code and the contracts, but no tests. Then every technique ran on each change alone. **These bugs are staged.** The real ones are in [the timeline](../TIMELINE.md).

| Technique | Caught, of 16 | Only it, among the tools | False alarms, of 4 | Time for one run |
|---|---:|---|---:|---:|
| blind review | 16 |  | 0 | 66.9 s |
| examples | 7 | b20 | 0 | 0.1 s |
| simulation | 6 |  | 0 | 6.8 s |
| previous version | 4 |  | 0 |  |
| fuzzing | 3 | b14 | 0 | 64.1 s |
| TLA+ trace | 3 |  | 0 | 2.2 s |
| attack tests | 3 |  | 0 | 24.7 s |
| differential | 2 |  | 0 | 5.5 s |
| interleavings | 2 | b07 | 0 | 0.2 s |
| Miri | 2 |  | 0 | 137.6 s |
| hidden tests | 2 |  | 0 | 0.2 s |
| property | 1 |  | 0 | 0.1 s |
| cost | 1 |  | 0 |  |
| end to end | 0 |  | 0 | 13.0 s |
| Kani | 0 |  | 0 | 5.2 s |

**All tools together: 13 of 16.** No tool alone found more than 7. What got past all of them: b05 (decode_record no longer rejects a payload above MAX_PAYLOAD, so it accepts records that encode_record refuses); b11 (The time limit for a line became a limit for each read, so a client that sends a byte now and then keeps its place forever); b18 (The size of an entry's header leaves out the tag byte, so data one byte too large passes the check and then doesn't fit in a frame).

**The blind review found all of them, and cleared the four harmless ones, in 67 seconds.** Don't read too much into it. Each change was a few lines in a file of its own, the agent knew that some were bugs, and it is the same kind of AI that planted them. In real work, reviews found F5, F8, F12, F16, F18, F21 and F22, and missed F9 and F17.

**Miri** looks for undefined behavior. Its two are in the table only because it runs the example tests, and those failed. It found nothing of its own, not even b14, which reads past the end of a buffer: no example gets there.

### Each bug

| | Rule | What was wrong | How hard to see, says the planter | Caught by |
|---|---|---|---|---|
| b01 | harmless | The failure flag is overwritten at the end of every turn, and the queue is not cleared after a failure. | medium | nothing, rightly |
| b02 | G1 | After a sync, everything queued up to now counts as durable, including items that were queued while the sync ran and never reached the sink. | medium | examples, interleavings, blind review |
| b03 | harmless | The majority index is taken from an ascending list at (n - 1) / 2 instead of from a descending one at n / 2. | medium | nothing, rightly |
| b04 | S4 | open no longer rewrites a whole log that has unsynced writes, so writes left over from a failed sync are later 'synced' by a call that may do nothing. | hard | simulation, attack tests, blind review |
| b05 | C5 | decode_record no longer rejects a payload above MAX_PAYLOAD, so it accepts records that encode_record refuses. | hard | blind review |
| b06 | R4 | A granted vote is only kept in memory and never written to the raft file. | easy | examples, simulation, TLA+ trace, previous version, blind review |
| b07 | G4 | A waiting commit looks at the failure flag before it looks at whether its own data is durable, so it reports an error for data that was synced. | hard | interleavings, blind review |
| b08 | C5 | Decoding checks only the upper limit of the key length, so an op with an empty key is accepted. | easy | property, fuzzing, blind review |
| b09 | R6 | A follower rewrites every entry of an Append, even those it already has, and each rewrite cuts off everything after it. | easy | examples, simulation, TLA+ trace, cost, blind review |
| b10 | harmless | take splits with split_at_unchecked after its own length check, which is exactly the condition that the unsafe call needs. | medium | nothing, rightly |
| b11 | N5 | The time limit for a line became a limit for each read, so a client that sends a byte now and then keeps its place forever. | medium | blind review |
| b12 | R5 | A leader commits whatever a majority has, without checking that the entry is of its own term. | medium | examples, simulation, TLA+ trace, hidden tests, blind review |
| b13 | S7 | An error from removing the old temporary file is ignored, so the store goes on after a failed disk call, and may append to the leftover file. | medium | simulation, attack tests, blind review |
| b14 | C2 | The length check for all op headers is done once before the loop, but it ignores the bytes that keys and values take, so the unsafe read of a later header can go past the end of the payload. | hard | fuzzing, blind review |
| b15 | harmless | compact returns early when the log is empty. | medium | nothing, rightly |
| b16 | S2 | last_seq is raised before the write is validated, so a rejected write uses up a number. | easy | examples, differential, Miri, previous version, blind review |
| b17 | S1 | scan passes both bounds to BTreeMap::range, which panics when the start is above the end. | easy | examples, differential, Miri, previous version, blind review |
| b18 | R7 | The size of an entry's header leaves out the tag byte, so data one byte too large passes the check and then doesn't fit in a frame. | medium | blind review |
| b19 | S8 | compact no longer syncs the log before it writes the snapshot, so a crash can leave the new snapshot next to a torn or shorter old log, which open takes for damage. | medium | simulation, fuzzing, attack tests, hidden tests, previous version, blind review |
| b20 | R3 | A follower limits the leader's commit index by the end of its own log instead of by the last entry that the message proved, so it can commit entries of its own that the leader never had. | hard | examples, blind review |

## Mutation testing

cargo-mutants 27.1 changes the code in small ways and runs the tests. The replication run is still missing.

| Part | Changes tried | Caught | Missed | Ran too long | Didn't build | Time |
|---|---:|---:|---:|---:|---:|---:|
| codec, store and group commit | 194 | 152 | 13 | 1 | 28 | 5 min 36 s |

## What it costs

### CI

| Check | Good runs | Middle time |
|---|---:|---:|
| deep | 8 | 301 s |
| quick | 12 | 72 s |
| compare | 8 | 67 s |
| hidden | 1 | 9 s |

16 runs so far, 100 minutes as GitHub counts them, about $0.60 at list price.

### Agents

Recorded as the phases ran. `total_tokens` is the one number the tool reports for a helper agent; it has no split into input, output and cache.

| Role | What | Tokens | Time |
|---|---|---:|---:|
| author | store | 216,286 | 25.0 min |
| author | group | 149,685 | 1.3 min |
| author | raft | 205,750 | 4.8 min |
| author | node | 210,665 | 15.3 min |
| reviewer | pull requests 1 to 3 | 223,552 | 6.0 min |
| attacker | all parts | 272,042 | 19.0 min |
| reviewer | pull request 4 | 199,255 | 4.8 min |
| author | fixes after the attack | 237,569 | 10.8 min |
| planter | 20 changes, 16 of them bugs | 214,810 | 9.0 min |
| author | nine simpler functions | 210,946 | 5.9 min |
| reviewer | pull request 6 | 195,957 | 11.0 min |
| reviewer | the 20 planted changes, blind | 194,504 | 1.1 min |
| contract editor | contracts in the new form, and names in the code | 331,853 | 5.9 min |
| reviewer | pull request 9 | 189,537 | 6.2 min |
| proposer | the contract for flags | 213,186 | 3.4 min |
| checker | the contract for flags against everything else | 215,535 | 3.2 min |
| reviewer | pull request 11 | 246,086 | 1.9 min |
| author | the locked-out node | 219,834 | 25.0 min |
| reviewer | pull request 14 | 209,435 | 3.7 min |
| reviewer | pull request 15 | 197,872 | 13.9 min |
| hidden tester | 23 hidden tests for flags | 256,673 | 12.7 min |
| author | flags | 347,890 | 20.5 min |
| **all** | | **4,958,922** | |

About 125,000 tokens of each run are the tool's own instructions: an agent that only answered "ok" was counted with 130,226. The agent that led the project isn't in this table.
