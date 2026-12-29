# Proposal for change 21: let a key end by itself

An AI agent proposes this for [issue 21](https://github.com/radumarias/machined/issues/21), where its guesses are listed. **Nobody has accepted it.**

`human/` belongs to people, and only words that a person accepted go in there. So the proposal waits here as a patch: the changed pages of the contracts, and the page of the change with the brief, the guesses and the acceptance criteria.

To read the pages as they would be, run `git apply proposals/0021-expiry.patch` without a commit. Whoever writes down the acceptance does the same, then

1. corrects the pages, fills in the answers and the clashes, and adds the heading `## Accepted`;
2. adds the source `sim-change-21` to `human/sources/simulated.json`, and runs `scripts/contracts.py accept sim-change-21` and `scripts/contracts.py write`;
3. removes the folder `proposals/` and commits all of it with the role `human`.
