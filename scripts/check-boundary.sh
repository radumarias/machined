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
# For a merge: what differs from the one that git makes by itself. So a merge that drops a change of the person counts,
# and so does a conflict in the human parts, whoever's side was taken. The person's side solves those.
# Git can compare only merges of two. For bigger ones it is every file that differs from all sides.
# Merges count since main only: some from before this check did what it forbids, and history isn't rewritten here.
since=${1:-origin/main}
git rev-parse -q --verify "$since^{commit}" >/dev/null || { echo "can't read $since, so nobody knows which commits are new"; exit 1; }
changed() {
  local how=--cc
  [[ $(git rev-list --parents -1 "$1" | wc -w) == 3 ]] && how=--remerge-diff
  git show $how --format= --name-only "$1" -- "$2"
}
for commit in $(git rev-list --no-merges "$range"; git rev-list --merges "$since..HEAD"); do
  role=$(git log -1 --format='%(trailers:key=Role,valueonly)' "$commit" | head -1)
  [[ $role == human || $role == "human ("* ]] && continue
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
