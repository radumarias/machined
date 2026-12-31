# Three features, each built twice

The same three briefs were built once by an AI with its own tests, and once with the whole method of this repo. Then the same final checks and the same blind attack ran on all six.

**The result: on these three features the method cost 5.5 times as much AI and didn't let fewer bugs through.** On `repair` it let more through than the plain build. What it did bring is below.

*Some words. The* log *is the file to which a store adds each write. A* snapshot *is one file with everything in it, made by `compact` so that the log can start again. The* note *says how far the log is safely on the disk. The* paths *of a function are the ways that lead through it: more ways are harder to follow and to test. S16 and names like it are rules of the [contract](../../human/contracts/store.md).*

## Measured

<!-- both-ways:start -->

| | Count the keys, plain | Count the keys, method | Keys that end by themselves, plain | Keys that end by themselves, method | Repair a damaged store, plain | Repair a damaged store, method | All, plain | All, method |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Model and effort | the same, high | the same, high | the same, high | the same, high | the same, high | the same, high | the same, high | **the same, high** |
| AI, at list price | $3.18 | $15.16 | $5.51 | $27.50 | $4.92 | $32.52 | $13.61 | **$75.17** |
| AI time | 1.8 min | 15.0 min | 5.5 min | 30.2 min | 6.4 min | 42.3 min | 13.8 min | **87.5 min** |
| CI | 2 min, $0.01 | 36 min, $0.22 | 4 min, $0.02 | 34 min, $0.20 | 2 min, $0.01 | 94 min, $0.56 | 8 min, $0.05 | **164 min, $0.98** |
| Changed lines, product and tests | 20 and 50 | 31 and 168 | 219 and 232 | 333 and 475 | 279 and 446 | 350 and 1072 | 518 and 728 | **714 and 1715** |
| Most complex function | 10 | 10 | 11 | 10 | 14 | 10 | 14 | **10** |
| Final checks passed | 29 of 29 | 29 of 29 | 38 of 38 | 38 of 38 | 33 of 33 | 31 of 33 | 100 of 100 | **98 of 100** |
| Bugs that the blind attack found | 0 | 0 | 1 | 1 | 1 | 3 | 2 | **4** |
| Pull request | [#24](https://github.com/radumarias/machined/pull/24) | [#28](https://github.com/radumarias/machined/pull/28) | [#26](https://github.com/radumarias/machined/pull/26) | [#32](https://github.com/radumarias/machined/pull/32) | [#27](https://github.com/radumarias/machined/pull/27) | [#29](https://github.com/radumarias/machined/pull/29) | | |

<!-- both-ways:end -->

* **AI cost** is what each session reported (input, output, cache), at the list price of the model: 4 dollars for a million tokens in, 20 out, 0.20 read from the cache and 8 written to it, as listed on 2026-12-10. The same model for all. It is not a bill. The method's cost holds both of its sessions: the builder, and the one that checks the contract, writes the hidden tests and reviews.
* **About 239,000 tokens of fixed instructions** are loaded by each session before it does anything, on both sides. The method pays for them twice.
* **AI time** is the time in which the model worked, without the tests, CI and waiting. From start to end the plain builds took 5, 18 and 12 minutes, and those with the method 40, 80 and 138. On that side it includes waiting for the person's answers, for the change before it, and once for the real owner's yes to a list of packages. So these don't compare.
* **CI** is every run of the branch, in whole minutes for each check, as GitHub counts.
* **Changed lines** leave out the hidden tests of the method, 3,179 more. *Product* also holds the test tools that aren't tests themselves. In the program alone it is 437 against 602.
* **Not in the table:** the agent that played the person, and the one that led the comparison.

## What got through

**The final checks** are a program that was finished before the first build and that uses only the command line and the files. It holds 100 checks, 29, 38 and 33. The plain builds pass all of them. The method's `repair` fails two:

* In an empty folder it says that there is no store, where the check wants `ok` and a number. The person asked for that, so that a mistyped name doesn't look like an empty store.
* If a write is in the log twice, it skips the second one and keeps all ten, where the check wants it to stop. Its rule S16 wants the ten.

Both come from what the contract says and not from a slip. They aren't counted as bugs below. That was the judgement of the AI that led the comparison. Whoever counts them gets six against two.

**The blind attack:** for each feature an agent got both programs, named X and Y, with the comments taken out of the source, and the brief. It had the same time for both.

| Feature | Plain | With the method |
|---|---|---|
| Count | nothing | nothing |
| Keys that end | `load` stops at a line like `put note my ttl setting`, which the old program stored | the same, but here the person knew it and had said yes to it |
| Repair | Rare, but silent and for good: if a write in the log is damaged and so are all entries of the note from there on, it says nothing and keeps no copy, and the next command cuts the damaged part off. With less damage in the note it says so and keeps copies | **Three.** One extra byte behind a snapshot, and every write in it is given up, though it can be read (it says so, and a copy stays). After a full disk the next try needs more room. A damaged note is replaced without a copy |

The first of the three is the one to learn from. The contract said that a snapshot counts only if the whole file is undamaged. The brief didn't say that. **From then on everything agreed with the contract:** the code, the tests, the hidden tests and two reviews. The plain agent had only the brief, and did better. The three are in [issue 42](https://github.com/radumarias/machined/issues/42).

## What the method brought here

* **The questions came before the code.** The person got 51 guesses, clashes and holes to answer. Three of the corrections change what a user sees, and the plain builds do all three the other way. A running node that is told `put session anna ttl 1800` keeps the login for ever and says `ok`. `repair` leaves some damage to the next command, which cuts it off without a copy (that is the plain bug above, seen from the other side). `repair` in an empty folder says `ok 0` (that is one of the two final checks). The plain agent wrote the first two into its pull request, after the code. Not every question came early here either: four rules had to be made clearer after the code was written.
* **Bugs that never got in.** For `repair` a hidden test found one, and the review found two that every test had missed. All three were gone before the merge. The method's own build had made them. Whether the plain build had them too was tried for one of them, and it didn't.
* **Simpler functions.** The most complex one has 10 paths, because of the limit. In the plain builds four functions are over it, up to 14.
* **A record:** which rule each function and each test belongs to, who said yes to what, and why.

## Estimated, not measured

No person did this work, so their time is a guess. The page has a small calculator in which each guess can be changed.

| | Plain | With the method |
|---|---|---|
| A person reads | the changed code, 1,246 lines. At 400 lines an hour: 3.1 hours. Or nobody reads it: 0 | three pages, 5,774 words. At 238 words a minute: 24 minutes. The reviewers' records, about 1,300 words more, aren't in this |
| A person answers | nothing | 51 points. At a minute each: 51 minutes |

SmartBear's advice is to stay [under 500 lines an hour](https://smartbear.com/learn/code-review/best-practices-for-peer-code-review/). 238 words a minute is [the average of 190 studies](https://www.bps.org.uk/research-digest/most-comprehensive-review-date-finds-average-persons-reading-speed-slower).

* **If nobody would read the plain code,** the method is only more expensive here: 62 dollars more for the AI and about 1.3 hours of a person.
* **If a person would read all of it,** the method saves about 1.9 hours of reading. That alone pays for the 62 dollars from about 33 dollars an hour on.
* **If the bugs that got through count too,** the method loses again. At 4 hours for each bug and 60 dollars an hour, which are the page's starting guesses, it is about 430 dollars more expensive, because four got through and not two.

## Why this may not hold elsewhere

* **The start was unusually good.** The plain builds began with a program and tests that came out of the method: simulated crashes, a reference store, every byte damaged once. Such tests catch a careless change by themselves. Without them the plain side would have had less help, and we haven't measured how much less.
* **The features are small,** 20 to 350 lines of product code.
* **The plain side wasn't blind.** All sessions could see notes of the project that describe the method, and the owner's own wishes, such as tests first.
* **One and the same model** built and checked, at high effort. For the attackers and part of the played person neither the model nor the effort is recorded.
* **Three features are examples** and no statistics. A second run could come out the other way.
* **Things went wrong on the way:** an extra paragraph about permissions in every brief, old tests that failed on slow machines (found by two of the builds, since fixed), and hidden tests for `count` and `repair` that were finished a few minutes after the code was pushed. Their author hadn't read it.

## What follows for the method

For a small change with good tests around it, the full method is too much. About half of its price is the second session, and the contract, the pages and the extra tests are most of the rest. What paid off most was asking before the code. So a lighter way for small changes is worth trying: the brief, the guesses and the review, without hidden tests. That is an idea and not measured yet.

And a contract needs one more look, back at the brief: does it promise less than the person asked for?

## Do it again

[BRIEFS.md](BRIEFS.md) has the briefs. [plain-base.sh](plain-base.sh) makes the starting point of the plain side. The final checks are in [checks/](checks/CHECKS.md), with 36 wrong versions that they catch and a second right one that they accept. Their hash was published before the first build:

    find . -type f ! -name Cargo.lock | sort | xargs sha256sum | sha256sum
    70107062c2a1c00f652608001e4494482575e45312ba94d26becf739ef0875e6
