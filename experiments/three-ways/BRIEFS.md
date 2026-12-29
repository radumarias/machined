# Sessions for the comparison of three ways

Each block is the whole text for one new session. All on the same model. "now" can start together, the others when I say so.

## PLAIN backup (now)

This is one session of an experiment whose costs are measured, so a few things are fixed. They come before any general habit of yours:
- Attach the repo radumarias/machined and work in your own clone. Start no helper agents: their cost can't be counted.
- Don't read the project's files folder, the project chat, other threads or saved notes, and don't use what they say about this repo. Save nothing to memory.
- Ask nobody anything, except where a stop below says so. Your progress checklist can stay as short as you like.
- When you stop, and only then, send one reply in your own thread: a few lines with the result. Then end your turn. The coordinating session passes it on, and may pass words back to you.
- The packages in Cargo.lock, and lizard, may be installed in your cloud workspace. Nothing else.
- End commit messages with your attribution line, and never write a model name, cost or anything private into the repo. Standard GitHub runners only, no new workflow, no long loops of CI runs: each push costs money.

The task: build the feature below in the program on the branch `plain-base-2`. Clone only that branch (`git clone --single-branch -b plain-base-2`), and look at no other branch, issue or pull request of the repo. Work the way you normally would on a small Rust project that you are handed: read what you need, build the feature, write the tests you think it needs, run them, look over your own work, and update the README if a user should know. Choose sensible defaults where the text leaves something open and name them in the pull request.

What the user wrote:

> I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok <number of the last write in the copy>`. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

Push a branch `plain/backup` and open a pull request against `plain-base-2` with the title "Plain build: backup". In its first lines say that this is the plain side of a comparison, built by an AI with only its own tests. When its CI is green and you would merge it, don't merge. Send your reply: the pull request's number, the commit, how often you had to fix something after you thought it was finished, and how sure you are.

## LIGHT backup, builder (now)

This is one session of an experiment whose costs are measured, so a few things are fixed. They come before any general habit of yours:
- Attach the repo radumarias/machined and work in your own clone. Start no helper agents: their cost can't be counted.
- Don't read the project's files folder, the project chat, other threads or saved notes, and don't use what they say about this repo. Save nothing to memory.
- Ask nobody anything, except where a stop below says so. Your progress checklist can stay as short as you like.
- When you stop, and only then, send one reply in your own thread: a few lines with the result. Then end your turn. The coordinating session passes it on, and may pass words back to you.
- The packages in Cargo.lock, and lizard, may be installed in your cloud workspace. Nothing else.
- End commit messages with your attribution line, and never write a model name, cost or anything private into the repo. Standard GitHub runners only, no new workflow, no long loops of CI runs: each push costs money.

The task: build the feature below in the program on the branch `plain-base-2`. Clone only that branch (`git clone --single-branch -b plain-base-2`), and look at no other branch, issue or pull request of the repo.

What the user wrote:

> I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok <number of the last write in the copy>`. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

There are three steps, with a stop after each.
1. **Ask before the code.** Read the brief and as much of the program as you need. Write no code. List what the brief leaves open and a user would notice, at most ten points, the most expensive first. For each one say in a sentence what you would do, and in another what the other choice is. In words that need no code. Check each point against the brief: if the brief already answers it, don't ask. Send the list as your reply and stop.
2. **Build.** You get the answers. The brief and the answers are all there is: no contract, no other document. Work the way you normally would on a small Rust project that you are handed: read what you need, build the feature, write the tests you think it needs, run them, look over your own work, and update the README if a user should know. Put the brief, the questions and the answers into the pull request's text, and anything you had to choose later. Push a branch `light/backup` and open a pull request against `plain-base-2` with the title "Light build: backup". In its first lines say that this is the light side of a comparison: questions first, own tests, one review. When its CI is green and you would merge it, don't merge. Send your reply: the pull request's number, the commit, how often you had to fix something after you thought it was finished. Stop.
3. **Fix.** Another agent reviews it and you get what it found. For each point: a test that shows it, then the fix, or the reason why it is no mistake. Push once, wait for a green CI, send your reply and end.

## LIGHT backup, reviewer (when I say so)

This is one session of an experiment whose costs are measured, so a few things are fixed. They come before any general habit of yours:
- Attach the repo radumarias/machined and work in your own clone. Start no helper agents: their cost can't be counted.
- Don't read the project's files folder, the project chat, other threads or saved notes, and don't use what they say about this repo. Save nothing to memory.
- Ask nobody anything, except where a stop below says so. Your progress checklist can stay as short as you like.
- When you stop, and only then, send one reply in your own thread: a few lines with the result. Then end your turn. The coordinating session passes it on, and may pass words back to you.
- The packages in Cargo.lock, and lizard, may be installed in your cloud workspace. Nothing else.
- End commit messages with your attribution line, and never write a model name, cost or anything private into the repo. Standard GitHub runners only, no new workflow, no long loops of CI runs: each push costs money.

The task: review the pull request "Light build: backup" (against the branch `plain-base-2`) that another agent made. You write no code of the change. Look at no other pull request, issue or branch of the repo.

What the user wrote:

> I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok <number of the last write in the copy>`. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

The user's answers to the builder's questions are in the pull request's text.

1. Read the brief and the answers first, before the code. Write down for yourself what could go wrong for this user, worst first: lost data, a half copy that looks good, something overwritten, a wrong answer.
2. Then read the code, and try the real program on exactly those points. A stop at a bad moment and a full disk count too.
3. Compare the program with the brief, not only with the answers and the tests: does it promise or do less than the user asked for?
4. Put the result into a comment on the pull request and into your reply. Only what must change, each with the commands or the test that show it and what a user would see, worst first. Then, in a line each, what is small. "Nothing" is a good answer if it is true. Don't push and don't merge. Stop.

You may be asked for one short second look at the fixes.

## FULL backup, author (now)

This is one session of an experiment whose costs are measured, so a few things are fixed. They come before any general habit of yours:
- Attach the repo radumarias/machined and work in your own clone. Start no helper agents: their cost can't be counted.
- Don't read the project's files folder, the project chat, other threads or saved notes, and don't use what they say about this repo. Save nothing to memory.
- Ask nobody anything, except where a stop below says so. Your progress checklist can stay as short as you like.
- When you stop, and only then, send one reply in your own thread: a few lines with the result. Then end your turn. The coordinating session passes it on, and may pass words back to you.
- The packages in Cargo.lock, and lizard, may be installed in your cloud workspace. Nothing else.
- End commit messages with your attribution line, and never write a model name, cost or anything private into the repo. Standard GitHub runners only, no new workflow, no long loops of CI runs: each push costs money.

The task: build the change in issue #47 of the repo with the method in its AGENTS.md. Clone `main`, read AGENTS.md and use its skills. Don't look at `hidden/`, `plain` or `light` branches, or at pull requests against `plain-base` or `plain-base-2`.

You play the agent that proposes the contract (steps 1 and 2) and later the coding agent (step 6). Another session does the clash check, the hidden tests and the review, all three, because it writes no code. The person is played by an AI, and the coordinating session passes their words on. Two stops:
1. Write the contract proposal and the criteria on the branch `backup`, put the guesses into the issue, push. Stop and send your reply: the proposal in a few sentences, then the guesses, the most expensive first. Only the person's side changes `human/`, so put the proposal where AGENTS.md or its skill says, outside of it.
2. You get the word that the accepted contract is on the same branch. Then go on alone to a pull request against `main` titled as the issue, count your attempts, and fix what CI, the hidden tests (you only see rule IDs) and the review find. Don't merge. Send your reply when every check but the review is green, or when AGENTS.md tells you to stop.

## FULL backup, second session (when I say so)

This is one session of an experiment whose costs are measured, so a few things are fixed. They come before any general habit of yours:
- Attach the repo radumarias/machined and work in your own clone. Start no helper agents: their cost can't be counted.
- Don't read the project's files folder, the project chat, other threads or saved notes, and don't use what they say about this repo. Save nothing to memory.
- Ask nobody anything, except where a stop below says so. Your progress checklist can stay as short as you like.
- When you stop, and only then, send one reply in your own thread: a few lines with the result. Then end your turn. The coordinating session passes it on, and may pass words back to you.
- The packages in Cargo.lock, and lizard, may be installed in your cloud workspace. Nothing else.
- End commit messages with your attribution line, and never write a model name, cost or anything private into the repo. Standard GitHub runners only, no new workflow, no long loops of CI runs: each push costs money.

The task: you are the independent agent for issue #47 of the repo, by the method in its AGENTS.md. You write no code of the change, ever, and you never tell the author anything about hidden tests beyond the IDs of rules. For this change you do three steps one after the other, and wait for a message between them: `check-contract` on the proposal on the branch `backup`, `write-hidden-tests` after the contract is accepted, and `review-change` on the pull request. AGENTS.md wants a session for each of them; here one does all three, because none of them writes the code. The person is played by an AI, and the coordinating session passes their words on. Don't look at pull requests against `plain-base` or `plain-base-2`, or at `plain` and `light` branches. Don't merge.

Start with the clash check. Put the result into the issue as a comment and send your reply.
