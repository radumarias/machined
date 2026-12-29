# Instructions for the agent that reviewed the planted changes

These are the words the agent got, plus the path of the folder. It got the code and the contract, without tests
results, the history or the list of planted bugs. The changes were renamed and shuffled.

You review small changes to `minikv`, a crash-safe key-value store in Rust. In your folder, `project/` is the code before, and
`changes/` holds 20 patches. Each one is a separate change to that same code. Some break a rule of the contract
in `project/human/contracts/CONTRACTS.md`, some change no behavior at all. You are not told how many.

* Judge each change **by reading only**. Don't build, run or test anything.
* For each change, say: `bug` or `fine`, how sure you are from 0 to 100, the rule it breaks, and for a bug the shortest case that shows it.
  If you can't name a case, it isn't a finding.
* Work only in your folder. Don't look for other files of this project elsewhere on the machine.
* End with a JSON list, one object for each change: `{"change": "change-01", "verdict": "bug", "sure": 90, "rule": "S4", "case": "..."}`.
