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

**The blind review found 16 of 16, and cleared the harmless ones, in 67 seconds.** Don't read too much into it. Each change was a few lines in a file of its own, the agent knew that some were bugs, and an agent from the same leading session planted them. In real work, reviews were the first to find F5, F8, F12, F16, F18, F21, F22, F26, F27, F28, F30, F39, F40, F43, F45, F47, F48 and F49, and missed F7, F9, F11, F13, F17, F26, F31, F32, F37, F41, F46, F48, F50, F51 and F52.

**Miri** looks for undefined behavior. Its two are in the table only because it runs the example tests, and those failed. It found nothing of its own, not even b14, which reads past the end of a buffer: no example gets there.

**Kani** proves a small function for every input up to a size. Of its three proofs one went through, and only that one is in the table. One ran out of memory, and one gave no answer in the time it was given.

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

cargo-mutants 27.1 changes the code in small ways and runs the tests. The numbers are from before the 13 new tests of [#19](https://github.com/radumarias/machined/pull/19), which cover the misses that matter. The other misses don't break a rule.

| Part | Changes tried | Caught | Missed | Ran too long | Didn't build | Time |
|---|---:|---:|---:|---:|---:|---:|
| codec, store and group commit | 194 | 152 | 13 | 1 | 28 | 5 min 36 s |
| replication and flags | 213 | 176 | 20 | 1 | 16 | 7 min 0 s |

## What it costs

### CI

| Check | Good runs | Middle time |
|---|---:|---:|
| deep | 62 | 296 s |
| quick | 93 | 90 s |
| compare | 84 | 65 s |
| hidden | 79 | 9 s |
| review | 21 | 5 s |
| test | 6 | 95 s |

139 runs so far, 1089 minutes as GitHub counts them, about $6.53 at list price.

### Agents

Recorded as the phases ran. `total_tokens` is the one number the tool reports for a helper agent; it has no split into input, output and cache.

These are the helpers of the leading session. Their own records name neither a model nor an effort, so it says "not recorded". The sessions of the comparisons are in [the timeline](../TIMELINE.md#which-model-and-effort).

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
| reviewer | pull requests 14 and 15, second look | 217,354 | 9.7 min |
| reviewer | pull request 16 | 253,963 | 15.1 min |
| page author | the page | 362,483 | 12.9 min |
| reviewer | pull requests 14 to 16, last look | 206,848 | 8.0 min |
| tester | what got past every tool | 304,335 | 28.9 min |
| collector | the person's messages | 230,346 | 1.5 min |
| reviewer | pull request 19 | 252,378 | 31.5 min |
| reviewer | pull request 19, second look | 180,235 | 6.7 min |
| reviewer | pull request 19, third look | 152,953 | 2.4 min |
| reviewer | pull request 19, fourth look | 190,531 | 5.3 min |
| final checker | 100 final checks for the comparison | 314,098 | 34.0 min |
| reviewer | the story and its page | 294,964 | 7.4 min |
| the person, played | answers to the three proposals | 171,339 | 2.9 min |
| the person, played | answers to open questions | 164,056 | 0.7 min |
| reviewer | the two steadier tests | 170,832 | 7.0 min |
| reviewer | the story, second look | 233,568 | 2.5 min |
| reviewer | the story, third look | 166,915 | 1.4 min |
| the person, played | the story | 147,246 | 0.3 min |
| proposer | the contract that settles the flag | 338,593 | 13.8 min |
| contract checker | the contract that settles the flag | 219,479 | 2.4 min |
| the person, played | answers about the flag | 137,709 | 0.3 min |
| contract editor | the accepted contract about the flag | 248,881 | 3.5 min |
| hidden tester | the flag | 244,362 | 12.0 min |
| author | the flag | 344,958 | 18.4 min |
| author | one wait for the disk, shown to be impossible | 192,240 | 3.2 min |
| reviewer | the guard for the person's yes | 170,045 | 4.2 min |
| reviewer | the guard for the person's yes, after a merge | 141,142 | 0.7 min |
| the person, played | keys that end, and the guard | 146,705 | 0.6 min |
| the person, played | two short answers | 126,742 | 0.1 min |
| reviewer | the staged change with three attempts | 159,620 | 0.8 min |
| attacker | both versions of count, blind | 174,405 | 2.6 min |
| attacker | both versions of keys that end, blind | 188,873 | 2.1 min |
| attacker | both versions of repair, blind | 197,503 | 6.4 min |
| reviewer | three more guards | 173,356 | 4.2 min |
| the person, played | repair | 138,580 | 0.2 min |
| reviewer | the comparison | 206,811 | 3.0 min |
| reviewer | the guards, second look | 169,542 | 2.6 min |
| reviewer | the guards, third look | 155,253 | 1.6 min |
| reviewer | the flag goes away | 255,032 | 5.2 min |
| reviewer | the flag goes away, second look | 147,120 | 1.5 min |
| contract checker | repair keeps more | 188,225 | 1.7 min |
| hidden tester | repair keeps more | 232,295 | 7.8 min |
| author | repair keeps more (counted only after an interruption) | 277,599 | 1.9 min |
| author | repair keeps more, the power-cut line | 230,312 | 6.2 min |
| reviewer | repair keeps more | 226,247 | 4.0 min |
| hidden tester | the hidden tests join main | 237,685 | 25.2 min |
| reviewer | the hidden tests join main | 185,385 | 3.2 min |
| the person, played | backup: do the hidden tests say what I want | 196,514 | 1.7 min |
| the person, played | backup: two open points, S25 version 2 | 191,388 | 1.0 min |
| the person, played | backup: the yes | 141,637 | 0.2 min |
| attacker | backup, all three builds, blind | 239,445 | 8.1 min |
| the person, played | backup: the attack's findings, E13 | 221,758 | 2.8 min |
| author | backup: E13 a second time, not used, because two agents were told to build it | 262,750 | 13.5 min |
| the person, played | backup: the second yes | 153,239 | 0.7 min |
| reviewer | the report on three ways | 244,299 | 5.9 min |
| reviewer | the report on three ways, second look | 251,283 | 5.9 min |
| the person, played | the report on three ways | 145,100 | 0.4 min |
| reviewer | a test that counted twice | 211,493 | 15.9 min |
| the person, played | a test that counted twice | 139,308 | 0.4 min |
| **all** | | **17,226,279** | |

A large part of each run is the same every time: the instructions of the tool that runs the agents. The agent that led the project isn't in this table.
