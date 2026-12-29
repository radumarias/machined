#!/usr/bin/env python3
"""Red until the right people have looked at this change. The rules are in human/REVIEW-RULES.md.

    scripts/review-gate.py [base] [branch]       default: origin/main and the present branch

It reads timeline/reviews/<branch>.json, which the reviewing agent writes, and
human/reviews/<branch>.md, which only the human role can write. A person has to look when
* the agent rates risk or criticality as medium or high;
* a file from human/always-risky.json changed;
* three attempts failed;
* a contract, decision, invariant or limit changed, or a test got weaker.
"""
import fnmatch, json, re, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOT_PRODUCT = ("timeline/", "human/reviews/")
# A test loses something when one of these goes away, or when one of those comes in.
CHECKING = re.compile(r"assert|ensure!|#\[test\]|panic!|prop_assert|\.expect\(|matches!")
SKIPPING = re.compile(r"#\[ignore|\bif false\b|should_panic")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout


def failed_attempts(base):
    """Lines this change added to the records of attempts that say `"ok": false`."""
    added = git("diff", f"{base}...HEAD", "--", "timeline/attempts")
    return sum(l.startswith("+{") and '"ok": false' in l for l in added.splitlines())


def weaker_tests(base):
    paths = ["crates/minikv/tests", "crates/testkit", "human/acceptance", "fuzz/fuzz_targets"]
    lost, name = [], ""
    for line in git("diff", "-U0", "-M", f"{base}...HEAD", "--", *paths).splitlines():
        if line.startswith("--- "):
            name = line[6:]
        elif line.startswith("-") and CHECKING.search(line) or line.startswith("+") and SKIPPING.search(line):
            lost.append(f"{name}: {line.strip()[:90]}")
    return lost


def reasons(base, record):
    changed = git("diff", "--name-only", f"{base}...HEAD").split()
    for what in ("risk", "criticality"):
        if record[what] != "low":
            yield f"the {what} is {record[what]}: {record['why_' + what]}"
    for rule in json.loads((ROOT / "human/always-risky.json").read_text())["paths"]:
        for file in fnmatch.filter(changed, rule["glob"]):
            yield f"{file} changed: {rule['why']}"
    for file in changed:
        if file.startswith("human/") and not file.startswith("human/reviews/"):
            yield f"{file} changed, and that is a person's"
    if (n := failed_attempts(base)) >= 3:
        yield f"{n} attempts failed"
    for loss in weaker_tests(base):
        yield f"a test may have got weaker in {loss}"


def main():
    base = sys.argv[1] if len(sys.argv) > 1 else "origin/main"
    branch = sys.argv[2] if len(sys.argv) > 2 else git("branch", "--show-current").strip()
    name = branch.replace("/", "-")
    path = ROOT / f"timeline/reviews/{name}.json"
    if not path.exists():
        sys.exit(f"Not reviewed yet: there is no timeline/reviews/{name}.json")
    record = json.loads(path.read_text())
    for what in ("risk", "criticality"):
        if record.get(what) not in ("low", "medium", "high") or not record.get(f"why_{what}"):
            sys.exit(f"The review gives no {what} with a reason")
    later = [f for f in git("diff", "--name-only", record["commit"], "HEAD").split() if not f.startswith(NOT_PRODUCT)]
    if later:
        sys.exit(f"Changed after the review of {record['commit'][:7]}: {', '.join(later[:6])}. It has to be looked at again.")
    print(f"Risk {record['risk']}, criticality {record['criticality']}, reviewed at {record['commit'][:7]}")
    why = list(reasons(base, record))
    if not why:
        return print("No person has to look. Merge it when the other checks are green.")
    print("A person has to look, because")
    for w in why[:12]:
        print(f"  * {w}")
    if not (ROOT / f"human/reviews/{name}.md").exists():
        sys.exit(f"No person has looked yet: there is no human/reviews/{name}.md")
    print(f"and one did: human/reviews/{name}.md")


main()
