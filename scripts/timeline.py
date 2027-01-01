#!/usr/bin/env python3
"""Makes TIMELINE.md, docs/RESULTS.md, the table in docs/RELEASE.md and docs/data.js from the recorded data.

    scripts/timeline.py write|check
    scripts/timeline.py ci          asks GitHub for the times of all runs, into timeline/ci.json

The data: timeline/data.json (phases, findings, pull requests, agents), timeline/setup.json (model and effort), timeline/ci.json,
experiments/results.json with experiments/bugs/key.json, timeline/release.json, timeline/format.json, experiments/both-ways/results.json, experiments/three-ways/results.json and experiments/four-ways/results.json. The tables come from these alone. Sentences
are written by hand, so a reviewer has to read them, here, in docs/index.html, docs/page.js and docs/RELEASE.md.
"""
import json, subprocess, sys
from collections import Counter
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "https://github.com/radumarias/machined"
load = lambda p: json.loads((ROOT / p).read_text())
PRICE_PER_MINUTE = 0.006  # dollars, GitHub's list price for a standard Linux machine, for each started minute of a job
WHO = {"person": "🟧 person", "agent": "🟦 coding agent", "other": "🟪 independent agent"}
SIGN = {"success": "✓", "cancelled": "–"}
SETUP = load("timeline/setup.json")
KIND = {"code": "the code", "test": "a test", "harness": "a test tool", "contract": "the contract", "check": "a check", "tooling": "a tool"}


def ci():
    api = lambda path: json.loads(subprocess.run(["gh", "api", f"repos/radumarias/machined/{path}"], capture_output=True, text=True, check=True).stdout)
    seconds = lambda a, b: round((datetime.fromisoformat(b) - datetime.fromisoformat(a)).total_seconds())
    runs, page = [], 1
    while found := api(f"actions/runs?per_page=100&page={page}")["workflow_runs"]:
        page += 1
        for r in found:
            if r["status"] != "completed":
                continue
            # GitHub's list has only the last attempt of a run that was started again. The earlier ones count and cost too.
            for n in range(1, r["run_attempt"] + 1):
                one = r if n == r["run_attempt"] else api(f"actions/runs/{r['id']}/attempts/{n}")
                jobs = [j for j in api(f"actions/runs/{r['id']}/attempts/{n}/jobs?per_page=50")["jobs"]
                        if j["conclusion"] != "skipped" and j["started_at"] >= one["run_started_at"]]
                runs.append(dict(id=r["id"], attempt=n, at=one["run_started_at"], branch=r["head_branch"], commit=r["head_sha"][:7], event=r["event"], result=one["conclusion"],
                                 jobs=[dict(name=j["name"], result=j["conclusion"], seconds=seconds(j["started_at"], j["completed_at"])) for j in jobs]))
    runs.sort(key=lambda r: (r["id"], r["attempt"]))
    (ROOT / "timeline/ci.json").write_text(json.dumps(runs, indent=1) + "\n")


def billed(jobs):
    """GitHub counts each job in whole minutes, rounded up."""
    return sum(-(-max(j["seconds"], 1) // 60) for j in jobs)


def link(n):
    return f"[#{n}]({REPO}/pull/{n})"


def run_link(r):
    return f"{REPO}/actions/runs/{r['id']}/attempts/{r['attempt']}"


def finding(f):
    missed = f" Missed by: {', '.join(f['missed_by'])}." if f["missed_by"] else ""
    where = f" {link(f['pr'])}" if f["pr"] else ""
    return f"* <a id=\"{f['id'].lower()}\"></a>**{f['id']} {f['title']}.** {f['case']}. *Found by {f['found_by']}.*{missed} Wrong was {KIND[f['mistake_in']]}. {f['outcome']}.{where}"


def both_ways(both, runs):
    """The measured numbers of the comparison: the cost from the tokens, the CI minutes from the recorded runs."""
    for case in both["cases"]:
        for side in (case["plain"], case["method"]):
            measured(side, both["prices"], runs)
    return both


def three_ways(three, runs):
    for build in three["builds"]:
        measured(build, three["prices"], runs)
    return three


def four_ways_table(four):
    steps, ways = four["steps"], range(len(four["ways"]))
    total = lambda key: [sum(s[key][i] for s in steps) for i in ways]
    hours = lambda m: f"{round(m) // 60} h {round(m) % 60} min"
    row = lambda name, cells: f"| {name} | " + " | ".join(cells) + " |"
    return "\n".join(["", row("All five steps together", [w["title"] for w in four["ways"]]), "|---|" + "---:|" * len(ways),
                      row("Model and effort", [SETUP["build"] for _ in ways]),
                      row("AI, at list price", [f"${x:.2f}" for x in total("dollars")]),
                      row("From the requests to the finished versions", [hours(x) for x in total("whole_minutes")]),
                      row("Weak spots found after each step, in points", [f"{x:g}" for x in total("weighted")]),
                      row("Clean code, 1 to 5", [f"{x / len(steps):.2f}" for x in total("clean")]), ""]) + "\n"


def measured(build, price, runs):
    build["dollars"] = sum(s[what] * price[what] for s in build["sessions"] for what in ("input", "output", "cache_read", "cache_write")) / 1e6
    build["ai_seconds"] = sum(s["ai_seconds"] for s in build["sessions"])
    its = [r for r in runs if r["branch"] == build["branch"] and r["at"] <= build.get("ci_until", r["at"])]
    assert its, f"no CI run recorded for {build['branch']}"
    build["ci_minutes"], build["ci_runs"] = sum(billed(r["jobs"]) for r in its), len(its)


def rows_of_builds():
    """What the tables of both comparisons show: the name, the value of one build, and the value of several together."""
    return [("Model and effort", lambda s: SETUP["build"], lambda all: SETUP["build"]),
            ("AI, at list price", lambda s: f"${s['dollars']:.2f}", lambda all: f"${sum(s['dollars'] for s in all):.2f}"),
            ("AI time", lambda s: f"{s['ai_seconds'] / 60:.1f} min", lambda all: f"{sum(s['ai_seconds'] for s in all) / 60:.1f} min"),
            ("CI", lambda s: f"{s['ci_minutes']} min, ${s['ci_minutes'] * PRICE_PER_MINUTE:.2f}", lambda all: f"{sum(s['ci_minutes'] for s in all)} min, ${sum(s['ci_minutes'] for s in all) * PRICE_PER_MINUTE:.2f}"),
            ("Changed lines, product and tests", lambda s: f"{s['changed_lines']['product']} and {s['changed_lines']['tests']}", lambda all: f"{sum(s['changed_lines']['product'] for s in all)} and {sum(s['changed_lines']['tests'] for s in all)}"),
            ("Most complex function", lambda s: str(s["highest_complexity"]), lambda all: str(max(s["highest_complexity"] for s in all))),
            ("Final checks passed", lambda s: "{} of {}".format(*s["final_checks"]), lambda all: f"{sum(s['final_checks'][0] for s in all)} of {sum(s['final_checks'][1] for s in all)}"),
            ("Bugs that the blind attack found", lambda s: str(len(s["blind"])), lambda all: str(sum(len(s["blind"]) for s in all)))]


def both_ways_table(both):
    rows, cases = rows_of_builds(), both["cases"]
    out = ["", "| | " + " | ".join(f"{c['title']}, plain | {c['title']}, method" for c in cases) + " | All, plain | All, method |", "|---|" + "---:|" * (2 * len(cases) + 2)]
    out += [f"| {name} | " + " | ".join(f"{one(c['plain'])} | {one(c['method'])}" for c in cases) + f" | {total([c['plain'] for c in cases])} | **{total([c['method'] for c in cases])}** |" for name, one, total in rows]
    out += ["| Pull request | " + " | ".join(f"{link(c['plain']['pr'])} | {link(c['method']['pr'])}" for c in cases) + " | | |", ""]
    return "\n".join(out) + "\n"


def three_ways_table(three):
    builds = three["builds"]
    out = ["", "| | " + " | ".join(b["title"] for b in builds) + " |", "|---|" + "---:|" * len(builds)]
    out += [f"| {name} | " + " | ".join(one(b) for b in builds) + " |" for name, one, _ in rows_of_builds()]
    out += ["| Of these with data loss | " + " | ".join(str(sum(x["severity"] == "data loss" for x in b["blind"])) for b in builds) + " |",
            "| Questions answered before the code | " + " | ".join(str(b["asked_before"]) for b in builds) + " |",
            "| Changed because of its review | " + " | ".join(str(b["fixed_after_review"]) for b in builds) + " |",
            "| Pull request | " + " | ".join(link(b["pr"]) for b in builds) + " |", ""]
    return "\n".join(out) + "\n"


def setup_table():
    row = lambda cells: "| " + " | ".join(cells) + " |"
    return [row(SETUP["head"]), "|---|---|---|---|---|"] + [row(r) for r in SETUP["rows"]] + ["", SETUP["basis"], "", f"{SETUP['helpers']} {SETUP['not_recorded']}"]


def timeline(d, runs):
    fs = {f["id"]: f for f in d["findings"]}
    out = ["# Timeline", "", "Made by `scripts/timeline.py write` from the recorded data. Times are UTC on December 29, 2026.", "",
           "How the project grew, phase by phase: what each step caught, what it missed, how the code got better and where the person came in. "
           f"**The person is played by an AI in this sample.** None of the {len(fs)} findings was planted. Bugs that were planted or staged are named so in phases 9 and 16, and their results are [on a page of their own](docs/RESULTS.md).", "",
           "| | Phase | Who does it | Caught | The person |", "|---:|---|---|---:|---|"]
    for p in d["phases"]:
        out.append(f"| {p['at']} | [{p['title']}](#phase-{p['id']}) | {WHO[p['who']]} | {len(p['findings']) or ''} | {'yes' if p['person'] else ''} |")
    known = {i for p in d["phases"] for i in p["findings"]}
    assert known == set(fs), f"findings in no phase, or phases with unknown findings: {known ^ set(fs)}"
    code = [f for f in d["findings"] if f["mistake_in"] == "code"]
    out += ["", f"**{len(d['findings'])} real findings:** " + ", ".join(f"{n} in {KIND[k]}" for k, n in Counter(f["mistake_in"] for f in d["findings"]).most_common()) + ".",
            "", f"Of the {len(code)} bugs in the code, who found them first: " + ", ".join(f"{k} {n}" for k, n in Counter(f["found_by"].split(",")[0] for f in code).most_common()) + "."]
    out += ["", "## Which model and effort", ""] + setup_table()
    for p in d["phases"]:
        out += ["", f'## <a id="phase-{p["id"]}"></a>{p["id"]}. {p["title"]}', "", f"{p['at']}, {WHO[p['who']]}. {p['what']}", ""]
        out += [f"**Model and effort:** {SETUP['phases'].get(str(p['id']), SETUP['phase'])}.", ""]
        out += [finding(fs[i]) for i in p["findings"]]
        if p["findings"]:
            out.append("")
        for key, label in (("better", "Better after it"), ("missed", "What got past it"), ("person", "The person")):
            if p[key]:
                out += [f"**{label}:** {p[key]}", ""]
        out.pop()
    out += ["", "## The pull requests", "", "| | What | Failed attempts | Risk | Criticality | Who looked | CI |", "|---|---|---:|---|---|---|---|"]
    for p in d["pull_requests"]:
        its = [r for r in runs if p["branch"] and r["branch"] == p["branch"]]
        assert its or p["n"] <= 3 or p["state"] == "open", f"no CI run recorded for #{p['n']}"
        ci_cell = " ".join(f"[{SIGN.get(r['result'], '✗')}]({run_link(r)})" for r in its) or ("before CI" if p["n"] <= 3 else "")
        who = {"one person": "the person (AI)", "no person": "no person"}.get(p["path"], "not yet")
        note = f" ({p['failed_note']})" if p.get("failed_note") else ""
        out.append(f"| {link(p['n'])} | {p['title']} | {p['failed']}{note} | {p['risk'] or ''} | {p['criticality'] or ''} | {who}{', because ' + p['because'] if p['because'] else ''} | {ci_cell} |")
    out += ["", "Pull requests 1 to 3 were merged before CI existed. Each sign is one run, all of them are here. ✓ is green, – was stopped by a newer push, ✗ is red. Many are red only because the review was still missing: a change can't be merged before it.", ""]
    return "\n".join(out)


def results(d, runs, planted, key):
    real = [k for k in key if not k["harmless"]]
    harmless = [k for k in key if k["harmless"]]
    names = list(planted["clean"])
    missing = [f"{k['id']}/{t}" for k in key for t in names if t not in planted[k["id"]]]
    assert not missing, f"no result for {missing}"
    by = lambda who, fields: [f["id"] for f in d["findings"] if any(x.split(",")[0] == who for x in fields(f))]
    first, missed = by("review", lambda f: [f["found_by"]]), by("review", lambda f: f["missed_by"])
    enumerate_ = lambda ids: ", ".join(ids[:-1]) + " and " + ids[-1]
    caught = {t: [k["id"] for k in real if planted[k["id"]].get(t, {}).get("caught")] for t in names}
    alarms = {t: [k["id"] for k in harmless if planted[k["id"]].get(t, {}).get("caught")] for t in names}
    tests = [t for t in names if t not in ("blind review", "hidden tests", "attack tests")]
    alone = {t: [b for b in caught[t] if not any(b in caught[o] for o in names if o not in (t, "blind review"))] for t in names}
    seconds = {t: sorted(r[t]["seconds"] for r in planted.values() if t in r and r[t]["seconds"]) for t in names}
    middle = lambda s: f"{s[len(s) // 2]:.1f} s" if s else ""
    out = ["# What caught what", "", "Made by `scripts/timeline.py write`. Only measured numbers.", "", "## Planted bugs", "",
           f"One agent made 20 small changes to the finished code, at commit `8954b17`. {len(real)} break a rule, {len(harmless)} are harmless and test for false alarms. It saw the code and the contracts, but no tests. "
           "Then every technique ran on each change alone. **These bugs are staged.** The real ones are in [the timeline](../TIMELINE.md).", "",
           f"| Technique | Caught, of {len(real)} | Only it, among the tools | False alarms, of {len(harmless)} | Time for one run |", "|---|---:|---|---:|---:|"]
    for t in sorted(names, key=lambda t: -len(caught[t])):
        out.append(f"| {t} | {len(caught[t])} | {', '.join(alone[t]) if t != 'blind review' else ''} | {len(alarms[t])} | {middle(seconds[t])} |")
    by_tools = {b for t in names if t != "blind review" for b in caught[t]}
    out += ["", f"**All tools together: {len(by_tools)} of {len(real)}.** No tool alone found more than {max(len(caught[t]) for t in names if t != 'blind review')}. What got past all of them: "
            + "; ".join(f"{k['id']} ({k['what'].rstrip('.')})" for k in real if k["id"] not in by_tools) + ".", "",
            f"**The blind review found {len(caught['blind review'])} of {len(real)}, and cleared the harmless ones, in {planted['clean']['blind review']['seconds']:.0f} seconds.** Don't read too much into it. Each change was a few lines in a file of its own, the agent knew that some were bugs, "
            f"and an agent from the same leading session planted them. In real work, reviews were the first to find {enumerate_(first)}, and missed {enumerate_(missed)}.", "",
            "**Miri** looks for undefined behavior. Its two are in the table only because it runs the example tests, and those failed. It found nothing of its own, not even b14, which reads past the end of a buffer: no example gets there.", "",
            "**Kani** proves a small function for every input up to a size. Of its three proofs one went through, and only that one is in the table. One ran out of memory, and one gave no answer in the time it was given.", "",
            "### Each bug", "", "| | Rule | What was wrong | How hard to see, says the planter | Caught by |", "|---|---|---|---|---|"]
    for k in key:
        who = [t for t in names if planted[k["id"]].get(t, {}).get("caught")]
        out.append(f"| {k['id']} | {k['rule'] or 'harmless'} | {k['what']} | {k['difficulty']} | {', '.join(who) or 'nothing, rightly'} |")
    out += ["", "## Mutation testing", "", d["mutation"]["note"], "", "| Part | Changes tried | Caught | Missed | Ran too long | Didn't build | Time |", "|---|---:|---:|---:|---:|---:|---:|"]
    out += [f"| {m['part']} | {m['mutants']} | {m['caught']} | {m['missed']} | {m['timeout']} | {m['unviable']} | {m['seconds'] // 60} min {m['seconds'] % 60} s |" for m in d["mutation"]["parts"]]
    minutes = sum(billed(r["jobs"]) for r in runs)
    took = {}
    for r in runs:
        for j in r["jobs"]:
            if j["result"] == "success":
                took.setdefault(j["name"], []).append(j["seconds"])
    out += ["", "## What it costs", "", "### CI", "", "| Check | Good runs | Middle time |", "|---|---:|---:|"]
    out += [f"| {n} | {len(s)} | {sorted(s)[len(s) // 2]} s |" for n, s in took.items()]
    out += ["", f"{len(runs)} runs so far, {minutes} minutes as GitHub counts them, about ${minutes * PRICE_PER_MINUTE:.2f} at list price.", "", "### Agents", "",
            d["note"], "", "These are the helpers of the leading session. " + SETUP["not_recorded"] + " The sessions of the comparisons are in [the timeline](../TIMELINE.md#which-model-and-effort).", "", "| Role | What | Tokens | Time |", "|---|---|---:|---:|"]
    out += [f"| {a['role']} | {a['what']} | {a['total_tokens']:,} | {a['seconds'] / 60:.1f} min |" for a in d["agent_runs"]]
    out += [f"| **all** | | **{sum(a['total_tokens'] for a in d['agent_runs']):,}** | |", "",
            "A large part of each run is the same every time: the instructions of the tool that runs the agents. The agent that led the project isn't in this table.", ""]
    return "\n".join(out)


def span(numbers, unit="s"):
    low, high = min(numbers), max(numbers)
    return f"{low:.2f} {unit}" if low == high else f"{low:.2f} to {high:.2f} {unit}"


def release(r, form):
    """What the page shows about the simulated release."""
    good, bad, none = r["good"], r["bad"], r["no_flag"]
    five = lambda v, k: span([x[k] for x in v["five_runs"]])
    whole = lambda v, k, unit: "{:,} to {:,} {}".format(min(x[k] for x in v["five_runs"]), max(x[k] for x in v["five_runs"]), unit)
    return dict(
        flag="new-send",
        note="Three real nodes and four clients that write all the time, on one machine. The bug is staged: with the flag on, the leader forgets a node that restarts. "
             f"Without the bug the same release went through: {good['writes']:,} writes, the slowest took {good['slowest_write_ms']} ms",
        steps=dict(health=f"One node restarted, as in any week, and stood still. The check saw it after {five(bad, 'restart_to_seen_s')}", off=f"All nodes were well again after {five(bad, 'seen_to_well_s')}"),
        numbers=[["With the flag: from the restart to the bad health check", five(bad, "restart_to_seen_s")],
                 ["With the flag: from there until all nodes are well", five(bad, "seen_to_well_s")],
                 ["With the flag: slowest write", whole(bad, "slowest_write_ms", "ms")],
                 ["With the flag: how far the one node fell behind", whole(bad, "writes_behind", "writes")],
                 ["Without a flag: from the bad health check until all are well, with the old program at hand", five(none, "seen_to_well_s")],
                 ["Without a flag: slowest write", whole(none, "slowest_write_ms", "ms")],
                 ["A new form on the disk in one step: stores the old program can't open", f"{form['at_once']['failed_lives']:,} of {form['at_once']['lives']:,}"],
                 ["The same in two releases, first reading it, then writing it", f"{form['write_second']['failed_lives']} of {form['write_second']['lives']:,}"]])


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else "check"
    if what == "ci":
        return ci()
    d, runs, planted, key = load("timeline/data.json"), load("timeline/ci.json"), load("experiments/results.json"), load("experiments/bugs/key.json")
    files = {"TIMELINE.md": timeline(d, runs), "docs/RESULTS.md": results(d, runs, planted, key)}
    everything = dict(d, setup=SETUP, ci=runs, planted=planted, key=key, release=release(load("timeline/release.json"), load("timeline/format.json")), price_per_minute=PRICE_PER_MINUTE)
    page = (ROOT / "docs/RELEASE.md").read_text()
    start, end = "<!-- release:start -->\n", "<!-- release:end -->"
    rows = "".join(f"| {a} | {b} |\n" for a, b in everything["release"]["numbers"][:6])
    page = page.split(start)[0] + start + "\n| What | Measured |\n|---|---:|\n" + rows + "\n" + end + page.split(end)[1]
    start, end = "<!-- format:start -->\n", "<!-- format:end -->"
    says = lambda works, v: "yes" if works else f"**no, in {v['failed_lives']:,} of {v['lives']:,} simulated lives**"
    rows = "".join(f"| {v['what'][0].upper() + v['what'][1:]} | {says(v['forward'], v)} | {says(v['back'] and not v['failed_lives'], v)} |\n" for v in load("timeline/format.json").values())
    files["docs/RELEASE.md"] = page.split(start)[0] + start + "\n| Release | Can the new program open old stores? | Can the old program open new stores? |\n|---|---|---|\n" + rows + "\n" + end + page.split(end)[1]
    both = both_ways(load("experiments/both-ways/results.json"), runs)
    three = three_ways(load("experiments/three-ways/results.json"), runs)
    four = load("experiments/four-ways/results.json")
    for name, table in (("both-ways", both_ways_table(both)), ("three-ways", three_ways_table(three)), ("four-ways", four_ways_table(four))):
        page = (ROOT / f"experiments/{name}/README.md").read_text()
        start, end = f"<!-- {name}:start -->\n", f"<!-- {name}:end -->"
        files[f"experiments/{name}/README.md"] = page.split(start)[0] + start + table + end + page.split(end)[1]
    everything.update(four_ways=four)
    files["docs/data.js"] = "// Made by scripts/timeline.py write.\nwindow.MACHINED = " + json.dumps(everything, ensure_ascii=False, separators=(",", ":")) + ";\n"
    old = []
    for name, text in files.items():
        path = ROOT / name
        if what == "write":
            path.write_text(text)
        elif not path.exists() or path.read_text() != text:
            old.append(name)
    if old:
        sys.exit(f"{', '.join(old)}: not what the data says. Run scripts/timeline.py write")
    print(f"{len(d['findings'])} findings, {len(runs)} CI runs")


main()
