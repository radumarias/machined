#!/usr/bin/env bash
# Only a commit whose trailer says `Role: human ...` may change the human parts:
# everything in human/, and the marked block of invariants in the TLA+ model.
# One exception: the agent that writes hidden tests adds them to human/acceptance/.
#
#   scripts/check-boundary.sh [base]     checks the commits since base (default: all)
set -euo pipefail
cd "$(dirname "$0")/.."
range=${1:+$1..}HEAD
bad=0
block() { git show "$1:tla/RaftLite.tla" 2>/dev/null | sed -n '/>>> HUMAN PART/,/<<< END OF THE HUMAN PART/p'; }
# What a merge only takes over from one of its sides was looked at there. `--cc` leaves the files that are new in the merge itself.
# Merges count since main only: three from before this check did what it forbids, and history isn't rewritten here.
changed() { git show --cc --format= --name-only "$1" -- "$2"; }
for commit in $(git rev-list --no-merges "$range"; git rev-list --merges "${1:-origin/main}..HEAD"); do
  role=$(git log -1 --format='%(trailers:key=Role,valueonly)' "$commit" | head -1)
  [[ $role == human* ]] && continue
  touched=$(changed "$commit" human)
  [[ $role == "hidden tester"* ]] && touched=$(grep -v '^human/acceptance/' <<<"$touched" || true)
  if changed "$commit" tla/RaftLite.tla | grep -q . && [[ "$(block "$commit")" != "$(block "$commit^")" ]]; then
    touched+=$'\n'"tla/RaftLite.tla (the invariants)"
  fi
  if [[ -n ${touched//$'\n'/} ]]; then
    echo "$(git log -1 --format='%h %s' "$commit") has the role '${role:-none}' but changes:"
    sed '/^$/d; s/^/    /' <<<"$touched"
    bad=1
  fi
done
[[ $bad == 0 ]] && echo "ok: only the human role changed the human parts"
exit $bad
