# How to work this way

For people. You need no Rust and no testing knowledge. You need a wish, a few minutes to read what an agent proposes, and the courage to say "no, that's not what I meant".

**Your part is three things:** say what you want, correct the proposal, and answer when a change is risky. The agents do the rest.

## 1. Set up, once

**You can't copy the method into your own project yet.** The checks still know this project. A template for new projects comes later. Until then, try it here: get a copy of this project and open it in your coding agent. The agent reads `AGENTS.md` by itself.

| Tool | State |
|---|---|
| Agents that work in a copy of this project and follow `AGENTS.md` | Used for the changes from [#15](https://github.com/radumarias/machined/pull/15) on. Everything before that is how the method came to be |
| Claude Code on the command line | It should find `CLAUDE.md` and the skills by itself. Not tried yet |
| One chat that starts other sessions | Used for the builds with the method in [the comparison](../experiments/both-ways/README.md), with a text for each session. The shorter text [below](#text-for-a-coordinator) and the desktop app are **not tested yet** |
| Codex and others that read `AGENTS.md` | **Not tested yet** |

## 2. Say what you want

Write it, or just say it. A few sentences are enough:

* What do you want, and for whom?
* One or two examples with real values.
* What must never happen, if you know.

Don't say how to build it. You don't need the right words.

> *An example from this project, shortened. An AI wrote it in the person's place:* "New behavior should be something I can switch on for one node while it runs. I look at how it does, and I can switch it off again without restarting anything. Everything new starts switched off. When I switch something off, it has to be off right
> away. And I want to see what is on."

An empty form is in the repo under **Issues, New issue, A change**. You only have to fill in the first field.

## 3. Correct the proposal

The agent comes back with a contract: numbered rules in plain sentences, a table of what goes in and out with an everyday example for each, and what happens when things fail. You don't have to read all of it at once. **Read in this order:**

1. **The guesses.** Everything you didn't say and the agent filled in, the most expensive one first. Most mistakes sit here.
2. **The clashes.** Another agent looked for contradictions with what the project already promises. Each one is a choice for you.
3. **The examples.** *Given* this, *when* that, *then* so. If an example surprises you, the rule behind it is wrong.

Then say yes, or say what is different. "Hm" or silence is no yes.

From [the change that added flags](../human/changes/0007-flags.md). An AI played the person:

> **The agent's guess:** There is no record of who switched what.
>
> **The person:** No. When something goes wrong, the first question is what changed.
>
> **What came of it:** a new rule, F8. The node writes a line each time a flag really changes.

No test can find that kind of mistake, because the code would have done exactly what the contract said.

By talking it sounds like this. *This one is made up:*

> **You:** I want to know how many things are in the store.
>
> **Agent:** So `count` prints a number, and `count milk` counts what starts with milk. I guessed three things: an empty store prints 0, it counts names and not sizes, and it works while nobody else uses the store. Is that what you want?
>
> **You:** Yes, but it should also work while a node runs there.
>
> **Agent:** Then it counts what the node had saved at that moment. That is the only change. Accepted like this?
>
> **You:** Yes.

## 4. Let it run

You can leave now. Another agent writes hidden tests from your examples. The coding agent writes its tests, then the code, and tries until every automatic check passes. A third agent reviews it and rates the risk. If the risk is low, the change goes in by itself, and you find a short report on GitHub, called a pull request.

## 5. When it asks you

Only in these cases:

| It asks because | What you decide |
|---|---|
| The change is risky or touches something critical | Whether to take the risk. The reviewer says in a few sentences what changes, what could go wrong and what it would do |
| It failed three times | Usually whether the rule is right. Many failures on one rule mean that the rule is unclear |
| A rule would have to change, or a test would have to become weaker | Whether you still want what you said before |
| It would become slower or bigger | Whether it is worth that |

**Your answer counts for the version you saw.** If the code changes afterwards, it asks again.

A good question from an agent needs no code to understand. If it does, say "explain it without code".

## 6. When something goes wrong

* **It's not what you meant.** Say so. That is a change of the contract, with a new version, and not a bug.
* **It's a bug.** Say what you did, what you expected and what happened. The agent first writes a test that fails.
* **It's out already.** New behavior has an on/off switch, called a flag, unless its contract says why not. If there is one, switch it off, then look for the cause. If not, ask the agent for the way back. [How that looks](RELEASE.md).
* **An agent wants to change a test so that it passes.** That is what the rules are there for. Ask what the rule says, and who is wrong: the test or the code.

## Text for a coordinator

If you use one chat that starts other sessions, paste this into it. *Not tested yet.*

```text
We build in <repository> by the method in its AGENTS.md. Read it first.

You talk to me, and other sessions do the work. One session has one role: one proposes the contract and writes the code.
Others, which never write code for the change, do the clash check, the hidden tests and the review.
Give each session the issue, the branch and the name of its skill, and nothing about hidden tests to the one that writes the code.

When I tell you a wish, ask me at most one question at a time, and only if you can't guess safely.
Bring me the proposal as a few sentences, then the guesses, then the clashes. It counts as accepted only when I clearly say yes.
After that, go on alone until it is merged. Come back only for what AGENTS.md lists under "When to come back to the person",
in one short list, in words that need no code.
```

## Is it worth it?

It costs more tokens and more time than letting an agent just build. [The results](RESULTS.md) show what was caught for that price, and what wasn't. For a throwaway script, skip it. For something that keeps people's data, the first three
sections alone, the brief, the guesses and the clashes, already catch what tests can't.
