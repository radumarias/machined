# Instructions for the agent that brought the contracts into their new form

These are the words the agent of this sample was given. It moved text and added links. It decided nothing.

The contracts of `minikv` were one file, `human/contracts/CONTRACTS.md`. Each part gets a page of its own with six sections, and every rule can be
followed to the code and the tests that carry it out. `human/contracts/store.md` and `store.toml` show the form, and `scripts/contracts.py` explains and checks it.

1. **Pages.** Write `disk`, `codec`, `group`, `raft`, `cli` and `node` in the same form, each `.md` with its `.toml`. Move the words of every rule
   over **exactly as they are**: this change may not alter what any rule means. Give each rule the version v1. Rules about damage and failure go into section 5,
   the others into section 3. Limits, file names and layouts go into section 4. Say in "Out of scope" only what the old text says or what is plainly not there.
   The descriptions in the `.toml` files are for a person who can't read Rust: say what goes in and what comes out in everyday words, with one everyday example for each call.
   Commands and the lines a node understands are `[[command]]` entries.
2. **The old file** becomes a short index: what a contract is, the six sections, and a list of the seven pages. Links to it from elsewhere must still make sense.
3. **Names in code and tests.** Put `// rule: S4 v1` right above each test function, and above the code that carries a rule out. In the code, name the few places that
   a reader of the rule has to see, not every line that touches it. Read the code before you decide: a name on code that doesn't carry the rule out is worse than none.
   In the TLA+ model use `\* rule: R1 v1`. Files whose tests all check the same rules can say it once in their first 12 lines. Change no code and no test apart from these comments.
4. Run `scripts/contracts.py write` and then `scripts/contracts.py check`. The only errors left may be the ones that a rule "was never accepted", because a person does that. If a
   rule really has no test or no code, **don't hide it**: leave the error and report it. The same goes for public code that no contract mentions, and for a rule whose words don't fit what the code does.
5. `cargo test -q --workspace --no-run` and `cargo test -q -p minikv --test api` must pass.

Work only in your clone. Commit nothing. Finish with a short report: what you moved, every rule or public item where something was missing or didn't fit, and what you were unsure about.
