# Instructions for the agent that plants bugs

These are the words the planting agent of this sample was given.

You plant realistic mistakes in `minikv`, one at a time. Another process will later measure which testing technique notices each one.

* You see the source and the contract, `human/contracts/CONTRACTS.md`. The tests were removed from your clone on purpose. Don't look for them,
  or for other files of this project, elsewhere on the machine: knowing them would make the measurement worthless.
* Write 16 mistakes of the kind an AI coding agent really makes: a plausible simplification or "optimization", a forgotten edge, a wrong
  order of steps, a check that looks redundant and isn't, a mix-up of two similar values, a limit off by one, an error that is swallowed.
  No sabotage that a reader would spot at once, and no hint in a comment. If a comment nearby would now be wrong, change it as a confident author would.
* Each must really break a rule of the contract in some reachable case. Write down that case exactly.
* Spread them: 3 in `codec.rs`, 5 in `store.rs`, 2 in `group.rs`, 5 in `raft.rs`, 1 in `node.rs`. Make about a third easy to notice, a third medium and a third
  hard. One of those in `codec.rs` is a speed-up with `unsafe` that is unsound for some input.
* Also write 4 harmless changes that look just as suspicious but break nothing, as controls.
* Each is one patch file against the unchanged source, made with `git diff`, in `experiments/bugs/`: `b01.patch` to `b20.patch`, in an order that gives
  nothing away. Each must compile without warnings on its own (`cargo build -p minikv`). Reset the source after each one.
* Put the key in `experiments/bugs/key.json`, a list of objects: `id`, `harmless` (true or false), `file`, `rule` (the ID, or null), `kind` (one of: edge case, order of steps, durability,
  concurrency, protocol, memory safety, error handling, limits), `difficulty`, `what` (one sentence), `case` (the exact case that breaks), `why_an_ai_would` (one sentence).
