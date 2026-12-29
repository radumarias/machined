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
since=${1:-origin/main}
git rev-parse -q --verify "$since^{commit}" >/dev/null || { echo "can't read $since, so nobody knows which commits are new"; exit 1; }
# What a commit is compared with. For a merge it is the one that git makes by itself. So a merge that drops a change
# of the person counts, and so does a conflict in the human parts, whoever's side was taken. The person's side solves those.
before() {
  local parents; read -ra parents < <(git show -s --format=%P "$1")
  case ${#parents[@]} in
    0) git hash-object -t tree /dev/null ;;
    1) echo "${parents[0]}" ;;
    2) git merge-tree --write-tree "${parents[@]}" 2>/dev/null | head -1 ;;
  esac
}
# Merges count since main only: some from before this check did what it forbids, and history isn't rewritten here.
for commit in $(git rev-list --no-merges "$range"; git rev-list --merges "$since..HEAD"); do
  role=$(git log -1 --format='%(trailers:key=Role,valueonly)' "$commit" | head -1)
  [[ $role == human || $role == "human ("* ]] && continue
  old=$(before "$commit" || true)
  if [[ -z $old ]]; then
    echo "$(git log -1 --format='%h %s' "$commit") joins more than two branches, or git can't repeat it. Merge them one after the other"
    bad=1; continue
  fi
  touched=$(git diff --no-renames --name-only -z "$old" "$commit" -- human | tr '\0' '\n')
  [[ $role == "hidden tester"* ]] && touched=$(grep -v '^human/acceptance/' <<<"$touched" || true)
  if [[ "$(block "$commit")" != "$(block "$old")" ]]; then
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
