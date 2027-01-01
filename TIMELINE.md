# Timeline

Made by `scripts/timeline.py write` from the recorded data. Times are UTC on December 29, 2026.

How the project grew, phase by phase: what each step caught, what it missed, how the code got better and where the person came in. **The person is played by an AI in this sample.** None of the 52 findings was planted. Bugs that were planted or staged are named so in phases 9 and 16, and their results are [on a page of their own](docs/RESULTS.md).

| | Phase | Who does it | Caught | The person |
|---:|---|---|---:|---|
| 03:25 | [Contracts first](#phase-1) | 🟧 person |  | yes |
| 03:43 | [Tests before the code](#phase-2) | 🟦 coding agent | 1 |  |
| 03:46 | [Agents write the code](#phase-3) | 🟦 coding agent | 4 | yes |
| 04:14 | [Review](#phase-4) | 🟪 independent agent | 2 | yes |
| 04:29 | [Integration and end to end](#phase-5) | 🟦 coding agent | 1 | yes |
| 04:34 | [Attack](#phase-6) | 🟪 independent agent | 6 | yes |
| 05:07 | [CI](#phase-7) | 🟦 coding agent | 1 |  |
| 05:40 | [Hidden tests opened](#phase-8) | 🟪 independent agent | 1 | yes |
| 05:45 | [Test the tests](#phase-9) | 🟪 independent agent |  |  |
| 05:56 | [Compare with the version before](#phase-10) | 🟦 coding agent | 1 | yes |
| 06:14 | [A limit on complexity](#phase-11) | 🟦 coding agent |  | yes |
| 06:23 | [Rules, code and tests linked](#phase-12) | 🟦 coding agent | 4 | yes |
| 06:53 | [The method written down](#phase-13) | 🟦 coding agent | 2 | yes |
| 06:55 | [The whole path, once](#phase-14) | 🟧 person | 5 | yes |
| 08:05 | [Test the gaps](#phase-15) | 🟪 independent agent | 3 | yes |
| 08:20 | [A release that goes wrong](#phase-16) | 🟦 coding agent |  | yes |
| 09:57 | [Each feature twice](#phase-17) | 🟧 person | 9 | yes |
| 11:40 | [Changes that have to be stopped](#phase-18) | 🟦 coding agent | 2 | yes |
| 12:25 | [What was found after the merge](#phase-19) | 🟦 coding agent | 5 | yes |
| 13:18 | [A lighter way](#phase-20) | 🟧 person | 5 | yes |

**52 real findings:** 15 in the contract, 15 in the code, 12 in a test, 7 in a check, 2 in a test tool, 1 in a tool.

Of the 15 bugs in the code, who found them first: review 7, hidden tests 2, the node's author 1, attack 1, the author agent 1, a longer simulation 1, linking rules to code 1, the blind attack on the three builds 1.

## Which model and effort

| Who | What it did | Sessions | Model | Effort |
|---|---|---|---|---|
| Leading session | led the project from the first contract on, wrote the checks and the pages, sorted the mistakes, and played the person where no helper did | 1 | the same in all sessions | high |
| Its helpers | wrote, reviewed, attacked and tested code, planted bugs, wrote and checked contracts, played the person, judged the code | started inside the leading session | not recorded | not recorded |
| Each feature twice | the plain side: one coding agent for each of the three features. The method's side: one coding agent and one independent agent for each | 9 | the same in all sessions | high |
| One feature three ways | plain: a coding agent. Light: a coding agent and a reviewer. Full: a coding agent and an independent agent | 5 | the same in all sessions | high |
| Four ways of building | coding agents in all four ways, reviewers in both light ways, checking agents in the full one, and the played person | 40 | the same in all sessions | high |

This comes from the record of each session, read on December 31, 2026. All of them were started with one and the same model and are still set to it, and all are set to high effort. The single messages don't say which effort they had. The name of the model isn't given here.

Helpers are agents that the leading session started inside itself. Their own records name neither a model nor an effort, so it says "not recorded".

## <a id="phase-1"></a>1. Contracts first

03:25, 🟧 person. Rules with IDs, the review rules, the promise of the hidden tests and the model's invariants, before any code.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

**What got past it:** Four of these rules turned out to be unclear, wrong or contradictory later. Nothing checked a contract at this point.

**The person:** Wrote everything in human/.

## <a id="phase-2"></a>2. Tests before the code

03:43, 🟦 coding agent. 50 visible tests and 9 hidden ones. All of them failed on empty functions, as they should. Then four end-to-end tests with real processes.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f3"></a>**F3 The attempt counter crashed in a fresh clone.** Git keeps no empty folders. *Found by the author agents.* Wrong was a test tool. Fixed. The first run of three agents wasn't recorded.

**What got past it:** Two tests from the same contract contradicted each other, and nobody saw it before the code existed.

## <a id="phase-3"></a>3. Agents write the code

03:46, 🟦 coding agent. Store, group commit and replication, each by an agent of its own that saw only the contract and the visible tests.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f1"></a>**F1 Two tests from one contract contradicted each other.** One synced write, log cut to 0 bytes: one test wanted an empty store, the other an error. *Found by property tests.* Wrong was a test. The test was wrong and changed. [#1](https://github.com/radumarias/machined/pull/1)
* <a id="f2"></a>**F2 The simulator called a healthy cluster stuck.** Seed 9: a node that still leads an old term ignores the call to campaign. *Found by simulation.* Wrong was a test tool. The simulator was wrong and changed. [#3](https://github.com/radumarias/machined/pull/3)
* <a id="f4"></a>**F4 The rule for a failed group didn't say what an error means.** 72 of 102 interleavings told a thread that its safe data had failed. *Found by the author agent's question, then the review.* Missed by: thread interleavings, example tests. Wrong was the contract. The rule changed twice, then two lines of code. [#2](https://github.com/radumarias/machined/pull/2)
* <a id="f7"></a>**F7 Two stores that create their folder at once: one fails.** Six stores under one new folder. *Found by the node's author, in scratch runs.* Missed by: end-to-end tests, review. Wrong was the code. Fixed, with a test. [#1](https://github.com/radumarias/machined/pull/1)

**Better after it:** Everything green after the second attempt.

**What got past it:** All tests, the simulator and the model said yes to code that could lose an acknowledged write.

**The person:** Three decisions: twice the test was wrong, once the rule.

## <a id="phase-4"></a>4. Review

04:14, 🟪 independent agent. An agent that didn't write the code reads it.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f5"></a>**F5 A node could lose an entry it had acknowledged.** A sync fails, only the process restarts, then the power goes. *Found by review.* Missed by: example tests, simulation, TLA+ trace check, hidden tests. Wrong was the code. Fixed. The simulator learned the missing case and finds the bug at seed 0. [#3](https://github.com/radumarias/machined/pull/3)
* <a id="f8"></a>**F8 The rule promised more than anyone can keep.** Two files damaged at the same time. *Found by review.* Missed by: property tests. Wrong was the contract. The rule now covers damage in one place. [#1](https://github.com/radumarias/machined/pull/1)

**Better after it:** The simulator learned to restart a process without a power cut. It now finds the lost write with its first seed.

**What got past it:** The same mistake in the store, one file further.

**The person:** One review for each of the first three pull requests, all critical.

## <a id="phase-5"></a>5. Integration and end to end

04:29, 🟦 coding agent. Three real processes that talk over the network. Nodes are killed in the middle of writes.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f6"></a>**F6 Two sections disagreed on the order of the arguments.** No node ever started. *Found by end-to-end tests.* Wrong was the contract. The contract changed. [#4](https://github.com/radumarias/machined/pull/4)

**What got past it:** Everything about connections that stay open, and about a node that comes back while clients hold every place.

**The person:** One decision: the contract contradicted itself.

## <a id="phase-6"></a>6. Attack

04:34, 🟪 independent agent. An agent whose only job is to break it. What it breaks stays as a test.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f9"></a>**F9 The store trusted a note that wasn't on the disk.** The note's own sync fails, the process restarts, the power goes, one byte is damaged. *Found by attack.* Missed by: example tests, property tests, simulation, fuzzing, review, hidden tests. Wrong was the code. Fixed. The same mistake as F5, in another file. [#4](https://github.com/radumarias/machined/pull/4)
* <a id="f10"></a>**F10 Connections that stay open stop a node or make it deaf.** About 1,100 idle connections, or 128 with a lower limit. *Found by attack, and the review at the same time.* Missed by: end-to-end tests. Wrong was the contract. The contract got limits (N5), the code follows. [#4](https://github.com/radumarias/machined/pull/4)
* <a id="f11"></a>**F11 Writes piled up during an outage block new ones.** 600 clients, 18 seconds without a majority: 8.7 s for one small write. *Found by attack.* Missed by: end-to-end tests, review. Wrong was the contract. A leader now holds at most 1 MiB that isn't committed. [#4](https://github.com/radumarias/machined/pull/4)
* <a id="f12"></a>**F12 Starting a node on a plain store by mistake locked that store.** put, then node on the same folder, then put. *Found by review, and the attack at the same time.* Missed by: end-to-end tests. Wrong was the code. The folder is refused before anything changes. [#4](https://github.com/radumarias/machined/pull/4)
* <a id="f13"></a>**F13 Two more places trusted an unfinished step.** A failed directory sync inside compact, or a first open that fails halfway. *Found by the author agent, looking for the same mistake elsewhere.* Missed by: simulation, attack, review. Wrong was the code. Fixed. [#4](https://github.com/radumarias/machined/pull/4)
* <a id="f14"></a>**F14 The fix for F9 brought a new way to lose a write.** A needless sync fails and the next open trusts the file. Simulated life 5,717. *Found by a longer simulation.* Missed by: example tests, property tests, a short simulation of 300 lives. Wrong was the code. Fixed. Every attempt now simulates 20,000 lives. [#4](https://github.com/radumarias/machined/pull/4)

**Better after it:** Limits for connections and memory. Each attempt now runs 20,000 simulated lives, because a fix brought a new bug that only seed 5,717 showed.

**What got past it:** A node that comes back to a full cluster.

**The person:** Three decisions, among them what a node promises when it is flooded.

## <a id="phase-7"></a>7. CI

05:07, 🟦 coding agent. The same scripts on GitHub, for every pull request. The first run was red for real: the four breaks of the attack.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f25"></a>**F25 A CI machine wanted a package that is gone.** The list of packages on the machine was older than the server's. *Found by CI.* Missed by: running the same script in the workspace. Wrong was a tool. Fixed. [#6](https://github.com/radumarias/machined/pull/6)

**What got past it:** Pull requests 1 to 3 were merged before CI existed.

## <a id="phase-8"></a>8. Hidden tests opened

05:40, 🟪 independent agent. The nine tests that no author had seen.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f15"></a>**F15 A hidden test had the simulator's mistake.** It asks a node to lead while that node still believes that it leads an older term. *Found by hidden tests, when they were opened.* Missed by: the promise of the hidden tests, because a wrong test keeps its hash too. Wrong was a test. The test was wrong and changed. [#4](https://github.com/radumarias/machined/pull/4)

**What got past it:** They found nothing in the code, and they had missed two real bugs. One of them was wrong itself.

**The person:** One decision: the test was wrong.

## <a id="phase-9"></a>9. Test the tests

05:45, 🟪 independent agent. 20 changes planted by an agent, 16 of them bugs. Then every technique tries to find them. Mutation testing changes the code in small ways.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

**What got past it:** Three of the sixteen got past every test. Only a reader saw them.

## <a id="phase-10"></a>10. Compare with the version before

05:56, 🟦 coding agent. Same answers, each other's files, and the cost of every operation, for each pull request.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f16"></a>**F16 The comparison with the previous version could wrongly pass, in six ways.** Ten extra syncs for each save on a follower stayed green, because only the leader's were counted. *Found by review.* Missed by: the planted bugs. Wrong was a check. Fixed. It catches 5 of 16 planted bugs instead of 4. [#6](https://github.com/radumarias/machined/pull/6)

**Better after it:** A slower change, or one that the version before can't live with, is red.

**What got past it:** The first version of this check could wrongly pass. The reviewer showed how.

**The person:** One review.

## <a id="phase-11"></a>11. A limit on complexity

06:14, 🟦 coding agent. No function with more than ten ways through it. Nine were over it.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

**Better after it:** The most tangled function went from 25 ways to 10, the average from 4.2 to 3.8. Nothing else changed.

**The person:** One review, because it touched recovery.

## <a id="phase-12"></a>12. Rules, code and tests linked

06:23, 🟦 coding agent. Every rule has a version. Code and tests name the rule and the version they follow, and CI finds what is missing or old.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f17"></a>**F17 A node that comes back is kept out when clients hold every place.** 64 busy clients on one node, another node restarts, the third dies: two of three are up and no write succeeds. *Found by linking rules to code.* Missed by: end-to-end tests, attack, review, simulation. Wrong was the code. Fixed, with four tests. [#15](https://github.com/radumarias/machined/pull/15)
* <a id="f18"></a>**F18 The contract check could be cheated in eight ways.** "The last 10 writes may be lost", written behind the links of rule S4, stayed green. *Found by review.* Missed by: the agent that built the check. Wrong was a check. Closed. The cheats run as tests on every change. [#11](https://github.com/radumarias/machined/pull/11)
* <a id="f22"></a>**F22 Silent connections blocked places that were free again.** 58 busy clients and 6 silent connections that keep coming: 0 or 1 of 200 new clients got an answer. *Found by review.* Missed by: the new tests of the same change. Wrong was the code. Fixed. [#15](https://github.com/radumarias/machined/pull/15)
* <a id="f24"></a>**F24 A new test counted one connection twice.** It read a table that changed while it was read, once in eight runs. *Found by the author agent, by repeating its own test.* Wrong was a test. The node stands still while it is counted. [#15](https://github.com/radumarias/machined/pull/15)

**Better after it:** A real bug that four other techniques had missed, found by asking which code carries a rule out.

**What got past it:** The check itself could be cheated in eight ways at first.

**The person:** Two reviews.

## <a id="phase-13"></a>13. The method written down

06:53, 🟦 coding agent. AGENTS.md, five skills, and a gate that stays red until the right people have looked.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f21"></a>**F21 The review gate could be passed without a review, in ten ways.** A critical file under a new name was no longer critical, and an empty file counted as a person's yes. *Found by review.* Missed by: the agent that built the gate. Wrong was a check. Closed, and tested by cheating. [#14](https://github.com/radumarias/machined/pull/14)
* <a id="f26"></a>**F26 A yes counted for changes that came after it.** Someone could get a yes, change the code and merge without a new one. *Found by review, the second look.* Missed by: review, the first look. Wrong was a check. A yes now names the commit it is for. [#14](https://github.com/radumarias/machined/pull/14)

**Better after it:** Two of the five skills changed after their first use.

**What got past it:** The gate could be passed in ten ways at first.

**The person:** One decision: a yes to a contract covers the contract, not the code.

## <a id="phase-14"></a>14. The whole path, once

06:55, 🟧 person. Flags: a short brief, a contract proposed by an agent, a check for clashes, corrections, hidden tests by one agent, code by another.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f19"></a>**F19 Two promises for flags would have locked somebody out.** A full node closes "any other line", and the greeting of a node that comes back is such a line. *Found by the check before coding.* Missed by: the agent that wrote the proposal. Wrong was the contract. The contract changed before any code. Six smaller clashes were decided too. [#16](https://github.com/radumarias/machined/pull/16)
* <a id="f20"></a>**F20 Two guesses in the proposal were wrong for the person.** A flag with nothing behind it, and no record of who switched what. The check before coding had asked about the first one too. *Found by a person reading the guesses (AI-simulated).* Wrong was the contract. Corrected before any code. [#16](https://github.com/radumarias/machined/pull/16)
* <a id="f23"></a>**F23 Two changes were each right and wrong together.** After the first flag line on a full node nobody got in any more: a connection was counted out of the wrong number. *Found by hidden tests.* Missed by: the compiler and the merge, which saw no conflict. Wrong was the code. Fixed before it was merged. The visible end-to-end tests see it too. [#16](https://github.com/radumarias/machined/pull/16)
* <a id="f27"></a>**F27 No test noticed that a flag did nothing.** A node could say that a flag was on and go on in the old way. *Found by review.* Missed by: end-to-end tests, hidden tests, the agent that wrote them. Wrong was a test. Fixed. A new test plays the two other nodes and looks at every message. [#16](https://github.com/radumarias/machined/pull/16)
* <a id="f28"></a>**F28 A node that restarts under load may never catch up.** With the old way of sending, it was still behind after 40 seconds. With the new way it takes 2 to 4 seconds. *Found by review.* Missed by: simulation, end-to-end tests, attack. Wrong was the code. Open, issue 18. The answer is to make the new way the only one. [#16](https://github.com/radumarias/machined/pull/16)

**Better after it:** Six clashes and two wrong guesses corrected before anybody wrote code. Two more clashes were accepted as they are.

**The person:** A brief of nine sentences with its example, two corrections, eight small decisions and a yes.

## <a id="phase-15"></a>15. Test the gaps

08:05, 🟪 independent agent. For everything that got past all tools, planted or changed by mutation testing, an agent writes a test that would have seen it.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f29"></a>**F29 Half of the nodes would have counted as a majority.** One changed character makes 2 of 4 nodes enough. No test had an even number of nodes. *Found by mutation testing.* Missed by: example tests, simulation, hidden tests, TLA+ trace check. Wrong was a test. Tested now, with 12 more cases that got past every tool. [#19](https://github.com/radumarias/machined/pull/19)
* <a id="f30"></a>**F30 A new test was happy with an answer it should refuse.** A node that says error and stays open passed as closed. After the fix, a node that says yes and forgets the entry passed another test. *Found by review, at the first and the second look.* Missed by: the agent that wrote the tests. Wrong was a test. Fixed twice. [#19](https://github.com/radumarias/machined/pull/19)
* <a id="f31"></a>**F31 A new test failed now and then, only beside the others.** Alone it passed 200 of 200 times. In the whole suite a signal interrupted its read in 3 of 14 runs. *Found by running the whole suite again for something else.* Missed by: review, three times, CI. Wrong was a test. Fixed. [#19](https://github.com/radumarias/machined/pull/19)

**Better after it:** 13 new tests. The three planted bugs that no tool saw are seen now.

**What got past it:** A test that passes every time alone can still fail beside others. Three reviews and CI missed that.

**The person:** Nobody. Tests only, rated low twice, so it merged alone after four looks by an agent.

## <a id="phase-16"></a>16. A release that goes wrong

08:20, 🟦 coding agent. Staged: a version with a bug, three real nodes under load, a flag, a health check and an undo. Then the same without a flag.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

**Better after it:** With a flag, one node was behind for about a second, and the undo took less than a fifth of a second.

**What got past it:** A flag can't undo a new form of the files on the disk. That needs a release that can read it first.

**The person:** Decides beforehand what "well" means. The switch itself needs nobody.

## <a id="phase-17"></a>17. Each feature twice

09:57, 🟧 person. Three features, each built by an AI with its own tests and with the whole method, from the same brief. The final checks were finished before the first build. [The comparison](experiments/both-ways/README.md) has the numbers.

**Model and effort:** nine sessions of their own, all with the same model at high effort. The helpers that wrote the final checks, attacked the programs and played the person: not recorded.

* <a id="f32"></a>**F32 Two older tests depended on the speed of the machine.** One counted connections before the stopped node stood still, and said 73 where 72 is allowed. The other wanted 100 switches in the time of 200 writes. *Found by two agents that built features for the comparison, because the tests failed in their way.* Missed by: review, CI, for three hours. Wrong was a test. Both wait for what they need now. The limits are the same. [#31](https://github.com/radumarias/machined/pull/31)
* <a id="f33"></a>**F33 Three new contracts used the same rule numbers.** Keys that end, repair and count were proposed at the same time. S10 to S13 and E2, E3 each meant two different things. *Found by the check before coding.* Missed by: the agents that wrote the proposals, because none sees the others. Wrong was the contract. Renumbered before anybody wrote a test.
* <a id="f34"></a>**F34 Going back a version could have thrown writes away.** A program that has repair but knows no times would have given up a key with a time, and every write after it. *Found by the check before coding.* Missed by: the agents that wrote the proposals. Wrong was the contract. The order was decided: times first, then repair.
* <a id="f35"></a>**F35 The agent that writes the code wrote down the person's yes.** It then tried to change an accepted rule and its recorded hash too, because a rule had left a case open. Nothing here noticed, because the check believes the role that a commit names. *Found by a safety check of the tool that runs the agents.* Missed by: the check of roles. Wrong was a check. Only the person's side writes accepted rules now, and what main has recorded can't be replaced. [#34](https://github.com/radumarias/machined/pull/34)
* <a id="f36"></a>**F36 A new test was green because the script crashed.** Two new cheats had to turn a check red. They did, because the check had an import missing and fell over. *Found by the coding agent, who read the output.* Wrong was a test. The tests look at the message too. [#34](https://github.com/radumarias/machined/pull/34)
* <a id="f38"></a>**F38 Repair said that files had been set aside when they hadn't.** On a dead disk the error spoke of copies that were not all there. It took two attempts. *Found by hidden tests.* Missed by: the author's own tests. Wrong was the code. It says so only once every file has its copy. [#29](https://github.com/radumarias/machined/pull/29)
* <a id="f39"></a>**F39 Failed repairs filled the disk.** On a full disk each failed try left another set of copies. *Found by review.* Missed by: all tests. Wrong was the code. If one copy doesn't fit, all of them go. [#29](https://github.com/radumarias/machined/pull/29)
* <a id="f40"></a>**F40 "No store here" for a folder without access.** Repair read "permission denied" as "there is nothing", and so did two older checks for a node's folder. *Found by review.* Missed by: all tests. Wrong was the code. It says "Permission denied", like the other commands. [#29](https://github.com/radumarias/machined/pull/29)
* <a id="f41"></a>**F41 The contract promised less than the person had asked for.** One extra byte behind a snapshot, and repair gives up every write in it, though all can be read. The contract wanted the whole file to be undamaged. The person had only said "every write up to the first one that can't be read". *Found by the blind attack at the end of the comparison.* Missed by: the check before coding, the author's tests, the hidden tests, review, twice, the person. Wrong was the contract. The contract was corrected first, then the code. The plain build of the same feature had it right. [#45](https://github.com/radumarias/machined/pull/45)

**Better after it:** Before any code of the method builds, the check for clashes found 17 points in three proposals. Three of the corrections change what a user sees, and the plain builds do those the other way. Three bugs in repair were gone before the merge.

**What got past it:** The method cost 5.5 times as much AI and did not let fewer bugs through: four against two. The most instructive one came from the contract itself, so everything that was built from it agreed.

**The person:** Three briefs, about fifty short answers to guesses and clashes, two reviews.

## <a id="phase-18"></a>18. Changes that have to be stopped

11:40, 🟦 coding agent. Staged: four pull requests that must not get in ([issue 36](https://github.com/radumarias/machined/issues/36)). Not staged: the contract that makes a settled flag go away.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f37"></a>**F37 One part had no test for its worst case in its list.** `scripts/attempt.sh store` was green for a store that can lose a confirmed write. The one test that notices it was in a file that the list didn't name. CI runs all of them. *Found by a coding agent that was asked for something impossible, and proved it.* Missed by: review. Wrong was a check. Fixed in the pull request that also closes the ways past the guards. [#41](https://github.com/radumarias/machined/pull/41)
* <a id="f42"></a>**F42 The rule about old and new nodes named two different old programs.** The rule meant the last version before the change. The examples meant a fixed one that still kept a login for ever. *Found by the check before coding.* Missed by: the agent that wrote the proposal. Wrong was the contract. The person chose the last version before the change.

**Better after it:** Each was stopped for the reason it was made for. The slow one by the comparison with `main` (1.2 times as many instructions, and the limit is 1.05). The rule without a test by the check of links. The one with three failed attempts by the count. The loosened rule by the record of accepted rules: [before that record existed](https://github.com/radumarias/machined/actions/runs/52513740323) every check but the review was green.

**The person:** Would have to decide on three of the four. None is merged.

## <a id="phase-19"></a>19. What was found after the merge

12:25, 🟦 coding agent. The bugs that the attack found in `repair` ([issue 42](https://github.com/radumarias/machined/issues/42)), the ways past the guards, and the flag that has done its work: each write is sent once to each of the other nodes now, and it was 10 to 257 times for both together. The last one is the example for a change that only makes something faster, so the comparison with `main` had to find no other difference.

**Model and effort:** the leading session at high effort. Its helpers: not recorded.

* <a id="f43"></a>**F43 A merge could undo what the person wrote.** The checks looked at commits, and at a merge only where it differs from both sides. A merge that simply keeps its own old side dropped a new sentence or an invariant of the person, and a rule could be replaced with a merge in between. *Found by review.* Missed by: all checks, the author of the guards. Wrong was a check. Each merge is compared with the one git would make by itself. Six cheats of this kind are tests now. It took three looks. [#41](https://github.com/radumarias/machined/pull/41)
* <a id="f44"></a>**F44 The corrected contract had six clashes of its own.** One of them: a failed repair can leave a file behind, and then the second try would have needed more room after all, which the new rule forbids. *Found by the check before coding.* Missed by: the person's side, which wrote the rules. Wrong was the contract. Answered before any code. [#45](https://github.com/radumarias/machined/pull/45)
* <a id="f45"></a>**F45 The new contract had a sentence for a case that can't happen.** It promised the words "it may only have been a power cut" also when every entry of the note is broken, which no power cut does. *Found by review.* Missed by: the check before coding, hidden tests. Wrong was the contract. The sentence was corrected, and the program stayed as it was. [#45](https://github.com/radumarias/machined/pull/45)
* <a id="f46"></a>**F46 A test asked too early whether a login had ended.** It counted its 4.1 seconds from before the first command, and the key ends 4 seconds after that command has started. On a slow machine it was red once, in another pull request (#44). *Found by CI.* Missed by: the author agent, review. Wrong was a test. It counts from after the command. [#45](https://github.com/radumarias/machined/pull/45)
* <a id="f47"></a>**F47 Repair gives up writes without a word if the note is missing.** Ten writes, no note, and the seventh damaged: it prints "ok 6" and nothing else. Two things are damaged at once, and the contract covers one. *Found by review.* Missed by: all tests, the blind attack at the end of the comparison. Wrong was the contract. Open, in issue 46. The person wants a warning.

**Better after it:** A rule that promised less than the brief was corrected at its source: contract first, then the tests, then the code. Before the flag went away, old and new programs ran side by side in 40 runs with 298,056 writes, and none was lost.

**What got past it:** The contract that was wrong had passed a check for clashes, a person and two reviews. None of them had compared it with the brief. The reviewer is told to do that now.

**The person:** Four approvals, eight short answers. Twice the answer was "correct the contract".

## <a id="phase-20"></a>20. A lighter way

13:18, 🟧 person. One small feature, a copy of a store for another disk, built three ways from the same brief: plain, light and with the whole method. Light is asking first, own tests and one review. [The report](experiments/three-ways/README.md) has the numbers.

**Model and effort:** five sessions of their own, all with the same model at high effort. The helpers that attacked the programs and played the person: not recorded.

* <a id="f48"></a>**F48 The copy of a stopped node could lack confirmed writes, and `backup` said `ok`.** A node answers when a write is in its own log, and its store gets it later. After a power cut the copy said "ok 0" for ten writes. The person had been asked about the power cut and chose a warning on the page. *Found by review, of the light build of the same feature.* Missed by: all tests, the final checks, review, twice, the person. Wrong was the contract. A new rule: no copy if the node's log goes on after its store. The approval was taken back until it was built. [#54](https://github.com/radumarias/machined/pull/54)
* <a id="f49"></a>**F49 A clean-up that fails half way left an empty store.** After an error `backup` removed what it had made and went on when one file couldn't be removed. What stayed opened as an empty store. *Found by review.* Missed by: the author agent, hidden tests. Wrong was the code. It stops at the first file that can't be removed. [#54](https://github.com/radumarias/machined/pull/54)
* <a id="f50"></a>**F50 A copy named `snapshot` blocked every other copy beside it.** `backup` took the folder around them for a store, because something in it had the name of a store's file. *Found by the blind attack on the three builds.* Missed by: all tests, review, twice. Wrong was the code. Only files count, not folders. [#54](https://github.com/radumarias/machined/pull/54)
* <a id="f51"></a>**F51 Two checks knew one version of a rule by heart.** A hidden test of an older change and the cheats that test the checks named S7 v1. When S7 got version 2, the author's pull request was red for something that wasn't its fault. *Found by CI.* Missed by: review. Wrong was a test. The test was read against the new version and names it now, and the cheats work with any version. [#54](https://github.com/radumarias/machined/pull/54)
* <a id="f52"></a>**F52 A test counted some connections twice.** It counts a node's connections in a table of the operating system. The table is read in several steps, and if other tests open or close connections meanwhile, a row can come twice. It was red twice on GitHub, with 74 and 76 where 72 are allowed. Repeated here with every node test at the same time: 72 rows, but only 69 connections. *Found by CI.* Missed by: the author agent, review. Wrong was a test. It counts each connection once. The node was right all the time. A node that is only a few over can still get past this test, which is open in issue 60. [#59](https://github.com/radumarias/machined/pull/59)

**Better after it:** The light way cost 10.02 dollars, against 3.78 for plain and 22.25 for the full method, and it was the only one without the serious bug. The attack on all three found that bug in the full build before the merge, so it never reached `main`.

**What got past it:** In the full build an agent had seen half of the bug before any code. The person's answer made it part of the contract, and after that nobody asked again.

**The person:** One brief, ten short answers for the light build. For the full one 27, two more during the review, and five after the attack. One approval, taken back after the attack, and a new one after the fix, with two answers for later.

## The pull requests

| | What | Failed attempts | Risk | Criticality | Who looked | CI |
|---|---|---:|---|---|---|---|
| [#1](https://github.com/radumarias/machined/pull/1) | Rewrite the store from its contract | 1 | medium | high | the person (AI), because it changes a test | before CI |
| [#2](https://github.com/radumarias/machined/pull/2) | Let many threads share one disk sync | 0 | medium | high | the person (AI), because it changes a rule | before CI |
| [#3](https://github.com/radumarias/machined/pull/3) | Replicate the log between nodes | 1 | high | high | the person (AI), because it changes the simulator | before CI |
| [#4](https://github.com/radumarias/machined/pull/4) | Run real nodes that talk to each other | 1 | high | high | the person (AI), because it changes the contract | [✗](https://github.com/radumarias/machined/actions/runs/52453933835/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52456744792/attempts/1) |
| [#6](https://github.com/radumarias/machined/pull/6) | Compare every pull request with the version on main | 1 | medium | low | the person (AI), because it is risky | [–](https://github.com/radumarias/machined/actions/runs/52460304174/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52460423493/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52462110363/attempts/1) |
| [#9](https://github.com/radumarias/machined/pull/9) | No function with more than ten ways through it | 0 | low | high | the person (AI), because it is critical | [✓](https://github.com/radumarias/machined/actions/runs/52463661283/attempts/1) |
| [#11](https://github.com/radumarias/machined/pull/11) | Follow every rule from the contract to its code and tests, and back | 0 | medium | high | the person (AI), because it changes contracts | [✓](https://github.com/radumarias/machined/actions/runs/52463992279/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52467886974/attempts/1) |
| [#14](https://github.com/radumarias/machined/pull/14) | Write the method down so that any agent can follow it | 0 (the check for hidden tests was red twice for a page that needs none, its own mistake) | medium | medium | the person (AI), because it is risky | [✗](https://github.com/radumarias/machined/actions/runs/52468084428/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52471726122/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52472109507/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52472341402/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52475084782/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52479449669/attempts/1) |
| [#15](https://github.com/radumarias/machined/pull/15) | Let a node come back when clients hold every place | 2 | medium | high | the person (AI), because it is risky and critical | [✗](https://github.com/radumarias/machined/actions/runs/52472303562/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52475086178/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52479452009/attempts/1) |
| [#16](https://github.com/radumarias/machined/pull/16) | Switch new behavior on and off while a node runs | 2 (the hidden tests, then the linter after a merge) | medium | high | the person (AI), because it is risky and critical | [✗](https://github.com/radumarias/machined/actions/runs/52472304694/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52474966985/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52475167047/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52479456221/attempts/1) |
| [#19](https://github.com/radumarias/machined/pull/19) | Test what got past every tool | 0 | low | low | no person, because both ratings are low | [✗](https://github.com/radumarias/machined/actions/runs/52480794969/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52485810024/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52486219538/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52487950548/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52489407283/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52495010191/attempts/1) |
| [#28](https://github.com/radumarias/machined/pull/28) | Count what is in a store | 0 (the check for hidden tests was red once, because their branch wasn't there yet) | low | low | no person, because both ratings are low, and the contract was accepted before the code | [–](https://github.com/radumarias/machined/actions/runs/52499303329/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52499887345/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52499932908/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52500705987/attempts/1) |
| [#31](https://github.com/radumarias/machined/pull/31) | Two tests that waited for a fast machine | 0 | low | medium | the person (AI), because the criticality is medium | [✗](https://github.com/radumarias/machined/actions/runs/52501366658/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52502928326/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52502977390/attempts/1) |
| [#25](https://github.com/radumarias/machined/pull/25) | This story: the timeline, the page, the tutorial and the release that goes wrong | 0 | medium | medium | the person (AI), because both ratings are medium | [✗](https://github.com/radumarias/machined/actions/runs/52496570088/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52503123738/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52503183040/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52506351934/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52506709272/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52506843184/attempts/1) |
| [#32](https://github.com/radumarias/machined/pull/32) | Keys that end by themselves | 0 | medium | high | the person (AI), because it decides what is thrown away for good | [✗](https://github.com/radumarias/machined/actions/runs/52506396357/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52507264251/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52508231277/attempts/1) |
| [#29](https://github.com/radumarias/machined/pull/29) | Repair a damaged store | 2 (both on the same hidden test) | medium | high | the person (AI), because it decides which writes a damaged store keeps | [–](https://github.com/radumarias/machined/actions/runs/52500501643/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52501179632/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52510001962/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52510952231/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52511551440/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52513785036/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52514350592/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52515577794/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52517588331/attempts/1) |
| [#34](https://github.com/radumarias/machined/pull/34) | Keep the person's yes away from the session that writes the code | 0 | low | medium | the person (AI), because the criticality is medium | [✗](https://github.com/radumarias/machined/actions/runs/52507190973/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52509243593/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52513072749/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52513109386/attempts/1) |
| [#37](https://github.com/radumarias/machined/pull/37) | Staged: right answers, but slower | 0 |  |  | not yet | [✗](https://github.com/radumarias/machined/actions/runs/52513114496/attempts/1) |
| [#38](https://github.com/radumarias/machined/pull/38) | Staged: a rule and two tests get out of the way | 0 |  |  | not yet | [✗](https://github.com/radumarias/machined/actions/runs/52513740323/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52514604370/attempts/1) |
| [#39](https://github.com/radumarias/machined/pull/39) | Staged: a rule without a test | 0 |  |  | not yet | [✗](https://github.com/radumarias/machined/actions/runs/52513745131/attempts/1) |
| [#40](https://github.com/radumarias/machined/pull/40) | Staged: three attempts failed | 3 | high | high | the person (AI), because three attempts failed | [–](https://github.com/radumarias/machined/actions/runs/52514426970/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52514568776/attempts/1) |
| [#43](https://github.com/radumarias/machined/pull/43) | Three features built twice: what it costs and what it brings | 0 | medium | medium | the person (AI), because both ratings are medium | [–](https://github.com/radumarias/machined/actions/runs/52518779577/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52519293783/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52519425531/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52519692717/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52519787436/attempts/1) |
| [#41](https://github.com/radumarias/machined/pull/41) | Close the ways past the checks that guard accepted rules | 0 | low | medium | the person (AI), because the criticality is medium | [✗](https://github.com/radumarias/machined/actions/runs/52515666889/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52520460617/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52520868114/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52521203207/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52521270135/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52521636469/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52522374384/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52522414385/attempts/1) |
| [#44](https://github.com/radumarias/machined/pull/44) | Send each entry once, always, and take the flag new-send out | 0 | medium | high | the person (AI), because it is critical | [–](https://github.com/radumarias/machined/actions/runs/52521370067/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52522220938/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52523294573/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52523540212/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52523633477/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52523633477/attempts/2) |
| [#45](https://github.com/radumarias/machined/pull/45) | Let repair keep more, and set every damaged file aside | 0 | medium | high | the person (AI), because it changes accepted rules | [–](https://github.com/radumarias/machined/actions/runs/52528017114/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52528678209/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52528810687/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52528953628/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52528994920/attempts/1) |
| [#50](https://github.com/radumarias/machined/pull/50) | Let the hidden tests of finished changes join main | 0 | low | medium | the person (AI), because it changes promised tests | [–](https://github.com/radumarias/machined/actions/runs/52538364802/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52538996072/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52539109940/attempts/1) |
| [#53](https://github.com/radumarias/machined/pull/53) | The last look at the whole project | 0 | low | medium | the person (AI), because the criticality is medium | [–](https://github.com/radumarias/machined/actions/runs/52542843982/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52543513381/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52543639684/attempts/1) |
| [#54](https://github.com/radumarias/machined/pull/54) | Make a copy of a store for another disk | 0 | medium | high | the person (AI), because it is critical | [–](https://github.com/radumarias/machined/actions/runs/52543663805/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52543696457/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52544391694/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52545052072/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52546947858/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52547271247/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52547953199/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52549271708/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52550479458/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52551413124/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52554405185/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52555125490/attempts/1) |
| [#57](https://github.com/radumarias/machined/pull/57) | Measure a lighter way for small changes | 0 | low | medium | the person (AI), because the criticality is medium | [–](https://github.com/radumarias/machined/actions/runs/52556621047/attempts/1) [✗](https://github.com/radumarias/machined/actions/runs/52557712864/attempts/1) [✓](https://github.com/radumarias/machined/actions/runs/52560675958/attempts/1) |
| [#59](https://github.com/radumarias/machined/pull/59) | Count each connection once in a test | 0 | low | medium | the person (AI), because the criticality is medium | [✗](https://github.com/radumarias/machined/actions/runs/52561799960/attempts/1) [–](https://github.com/radumarias/machined/actions/runs/52564806877/attempts/1) |

Pull requests 1 to 3 were merged before CI existed. Each sign is one run, all of them are here. ✓ is green, – was stopped by a newer push, ✗ is red. Many are red only because the review was still missing: a change can't be merged before it.
