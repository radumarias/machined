# Four ways of building, compared

A separate small program, a store for names and values, was built from nothing four times, each time in another way of working, and then changed in the same way ten more times. The numbers are in [results.json](results.json), and the page shows them. The four programs have their own repositories, each with its timeline: [minikv-plain](https://github.com/radumarias/minikv-plain), [minikv-light](https://github.com/radumarias/minikv-light), [minikv-light-lasting-tests](https://github.com/radumarias/minikv-light-lasting-tests), [minikv-full](https://github.com/radumarias/minikv-full).

<!-- four-ways:start -->

| All five steps together | Plain | Light | Light with lasting tests | Full method |
|---|---:|---:|---:|---:|
| Model and effort | the same, high | the same, high | the same, high | the same, high |
| AI, at list price | $31.45 | $62.85 | $103.31 | $183.38 |
| From the requests to the finished versions, without waiting for answers | 1 h 46 min | 3 h 26 min | 8 h 53 min | 17 h 13 min |
| Weak spots found after each step, in points | 44 | 31.5 | 19.5 | 35.5 |
| Clean code, 1 to 5 | 4.05 | 3.62 | 3.75 | 3.53 |

<!-- four-ways:end -->

* **Plain:** one AI builds and tests as it thinks best.
* **Light:** it asks first, tests its own work, and another AI reviews the change with the person's words beside it.
* **Light with lasting tests:** the same, and random tests, fuzzing and simulated power cuts stay in the project and run on each change.
* **Full:** the method of this repository.

**Points:** 10 for data lost without a word, 6 for a wrong answer, 3 for being stuck, 1 for an annoyance, half or less when it needs a rare moment. Final checks, a blind attack and the records of the sessions found the mistakes, and each one was repeated by hand.

**Limits:** each way was built once. One and the same model, at high effort, built, reviewed and played the person in all 40 sessions. For the attacker and the judges neither the model nor the effort is recorded. The one that sorted the mistakes knew which way was which. Each building session was shown the names of the locked files of the other versions, which from the second step on also tell their steps, and one line of a list of notes that names this project. None opened them. Each was also told that its own instructions take the place of the owner's usual way of working, such as tests first. So the plain side had heard of that too. Five rules of the locked checks were wrong and were corrected later, for all four. A few points or tenths say nothing.
