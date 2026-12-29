# Three features, each built twice

**Started, no results yet.** The same three briefs are built once by an AI with its own tests, and once with the whole method of this repo. Then the same final checks run on all six. The briefs are in [BRIEFS.md](BRIEFS.md). An AI wrote them in the person's place.

**What both sides share:** the brief, the model, the program they start from with its tests, and the final checks, which neither side saw.

**The plain side** gets the program and its tests without any trace of the method: no contracts, no rule names, no instructions, no skills, no gates. [plain-base.sh](plain-base.sh) makes that starting point, which is the branch `plain-base`. Its CI runs the linter and all tests. The tests that exist came out of the method, so the plain side starts better off than a usual project.

**The method side** follows [AGENTS.md](../../AGENTS.md): a contract with rules, a check for clashes, hidden tests by another session, the gates in CI, and an independent review.

**The final checks** were fixed before the first build. They use the program only from outside. What they look for is said here after the last build. SHA-256 of all their files, sorted by name (`sha256sum` of the list that `sha256sum` prints):

    70107062c2a1c00f652608001e4494482575e45312ba94d26becf739ef0875e6

They join the repo after the last build.

**Limits, known before the start.** Three features are examples and no statistics. The sessions run in a project whose notes mention this method, so the plain sessions may know that it exists, though they are told to work as usual. The final checks were written by the same kind of AI that builds. Production is simulated: a bug counts as "would have reached production" when the merged version fails a final check.
