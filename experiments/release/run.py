#!/usr/bin/env python3
"""A release that goes wrong, and its undo, with real nodes on this machine.

    python3 experiments/release/run.py

**Staged.** bug.patch puts a bug into the new way of sending entries. The tests catch it, so it could
not have been merged. It is let through on purpose, to see what happens when a bad change gets out.

1. good:     the flag goes on for the leader, a follower restarts, all is well, the flag goes on everywhere.
2. bad:      the same with the bug. A health check sees it, and the flag goes off by itself.
3. no flag:  the bug again, but the new way is always on. Undoing it means the old program on every node.

Three nodes, four clients that write all the time. Results: timeline/release.json.

The flag was `new-send`. Change 18 took it out, so all three programs are built from the last commit that has it,
which the page of that change names.
"""
import json, os, re, shutil, signal, socket, statistics, subprocess, threading, time, traceback
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
WORK = ROOT / ".work/release"
LOOK_EVERY = 0.1
# Sick: a node's store stands still for a second while the others move on by 100 writes or more.
STANDS_STILL = 1.0
BEHIND = 100
CHANGE = (ROOT / "human/changes/0018-settle-new-send.md").read_text()
COMMIT = re.search(r'^"The older program" is .*`([0-9a-f]{40})`', CHANGE, re.M)[1]


def build(name, bug=False, always=False):
    """The program, with or without the bug, and with the flag on from the start."""
    copy = WORK / "src" / name
    shutil.rmtree(copy, ignore_errors=True)
    copy.mkdir(parents=True)
    tar = subprocess.run(["git", "archive", COMMIT, "crates", "Cargo.toml", "Cargo.lock", "human/acceptance"], cwd=ROOT, capture_output=True, check=True).stdout
    subprocess.run(["tar", "-x", "-C", copy], input=tar, check=True)
    if bug:
        subprocess.run(["patch", "-p1", "-s", "-i", ROOT / "experiments/release/bug.patch"], cwd=copy, check=True)
    if always:
        file = copy / "crates/minikv/src/node.rs"
        text = file.read_text()
        assert "send_new_only(self.flags.is_on(Flag::NewSend))" in text
        file.write_text(text.replace("Flags::new()", '{ let mut f = Flags::new(); f.switch("new-send", true).unwrap(); f }'))
        raft = copy / "crates/minikv/src/raft.rs"
        assert "new_only: false" in raft.read_text()
        raft.write_text(raft.read_text().replace("new_only: false", "new_only: true"))
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "minikv"], cwd=copy, check=True, env=dict(os.environ, CARGO_TARGET_DIR=str(WORK / "target" / name)))
    return WORK / "target" / name / "release/minikv"


class Cluster:
    def __init__(self, name, program):
        self.dir = WORK / "data" / name
        shutil.rmtree(self.dir, ignore_errors=True)
        socks = [socket.create_server(("127.0.0.1", 0)) for _ in range(3)]
        self.addrs = [f"127.0.0.1:{s.getsockname()[1]}" for s in socks]
        [s.close() for s in socks]
        self.nodes = [None] * 3
        self.start = time.time()
        self.events, self.series, self.writes = [], [], []
        self.running = True
        for i in range(3):
            self.up(i, program)

    def now(self):
        return round(time.time() - self.start, 3)

    def say(self, what):
        self.events.append(dict(at=self.now(), what=what))
        print(f"{self.now():7.2f}  {what}", flush=True)

    def up(self, i, program):
        self.nodes[i] = subprocess.Popen([program, self.dir / str(i), "node", str(i), ",".join(self.addrs)], stderr=subprocess.DEVNULL)

    def down(self, i):
        self.nodes[i].send_signal(signal.SIGKILL)
        self.nodes[i].wait()

    def ask(self, i, line):
        try:
            host, port = self.addrs[i].split(":")
            with socket.create_connection((host, int(port)), 1) as s:
                s.settimeout(2)
                s.sendall(line.encode() + b"\n")
                return s.makefile().readline().strip()
        except OSError:
            return ""

    def status(self):
        out = []
        for i in range(3):
            parts = self.ask(i, "status").split()
            out.append((parts[0], int(parts[3])) if len(parts) == 4 else ("down", None))
        return out

    def leader(self):
        while True:
            for i, (role, _) in enumerate(self.status()):
                if role == "leader":
                    return i
            time.sleep(0.05)

    def client(self, n):
        """Writes all the time. A `retry` or a broken connection is tried again somewhere else."""
        i, k = n % 3, 0
        while self.running:
            begun = time.time()
            while self.running and not self.ask(i, f"put c{n}-{k % 50} {'x' * 200}").startswith("ok"):
                i = (i + 1) % 3
                time.sleep(0.01)
            self.writes.append((self.now(), time.time() - begun))
            k += 1

    def watch(self):
        """The health check. It knows nothing about the bug."""
        moved = {}
        while self.running:
            at, state = self.now(), self.status()
            applied = [a for _, a in state]
            newest = max((a for a in applied if a is not None), default=0)
            self.series.append([at, *[newest - a if a is not None else None for a in applied]])
            sick = []
            for i, a in enumerate(applied):
                if a is None or a != moved.get(i, (None,))[0]:
                    moved[i] = (a, at)
                if a is not None and at - moved[i][1] >= STANDS_STILL and newest - a >= BEHIND:
                    sick.append(i)
            self.sick = sick
            self.behind = max((newest - a for a in applied if a is not None), default=0)
            self.all_up = None not in applied
            time.sleep(LOOK_EVERY)

    def begin(self):
        self.leader()
        self.sick, self.behind, self.all_up = [], 0, True
        self.threads = [threading.Thread(target=self.client, args=(n,)) for n in range(4)] + [threading.Thread(target=self.watch)]
        [t.start() for t in self.threads]

    def until(self, what, limit):
        end = time.time() + limit
        while time.time() < end:
            if what():
                return True
            time.sleep(0.01)
        return False

    def well(self):
        return self.all_up and not self.sick and self.behind < BEHIND

    def stay_well(self, seconds):
        """Well for so long without a break."""
        since = time.time()
        while time.time() - since < seconds:
            if self.sick:
                return False
            time.sleep(0.02)
        return True

    def end(self):
        self.running = False
        [t.join() for t in self.threads]
        [n.kill() or n.wait() for n in self.nodes]
        slow = sorted(s for _, s in self.writes)
        return dict(events=self.events, behind=self.series, writes=len(slow), slowest_write_ms=round(slow[-1] * 1000), middle_write_ms=round(statistics.median(slow) * 1000, 1))


def follower(c, leader):
    return next(i for i in range(3) if i != leader)


def with_flag(name, program):
    print(f"\n{name}")
    c = Cluster(name, program)
    c.begin()
    time.sleep(2)
    leader = c.leader()
    assert c.ask(leader, "flag new-send on") == "ok"
    c.say(f"the flag goes on for node {leader}, the leader")
    on = c.now()
    time.sleep(1)
    other = follower(c, leader)
    c.down(other)
    c.up(other, program)
    c.say(f"node {other} restarts, as in any week")
    restarted = c.now()
    if c.stay_well(6):
        c.say("well for 6 seconds, so the flag goes on for all nodes")
        [c.ask(i, "flag new-send on") for i in range(3)]
        assert c.stay_well(4)
        c.say("well for 4 more seconds: released")
        return c.end() | dict(outcome="released")
    c.say(f"the health check: node {c.sick[0]} stands still, {c.behind} writes behind")
    seen = c.now()
    assert c.ask(leader, "flag new-send off") == "ok"
    c.say("the flag goes off")
    off = c.now()
    assert c.until(c.well, 60)
    c.say("all nodes are well again")
    return c.end() | dict(outcome="undone", on_to_seen_s=round(seen - on, 2), restart_to_seen_s=round(seen - restarted, 2), switch_ms=round((off - seen) * 1000), seen_to_well_s=round(c.events[-1]["at"] - seen, 2))


def without_flag(bad, good):
    print("\nno flag")
    c = Cluster("no-flag", bad)
    c.begin()
    time.sleep(3)
    leader = c.leader()
    other = follower(c, leader)
    c.down(other)
    c.up(other, bad)
    c.say(f"the new program runs on all nodes, and node {other} restarts")
    restarted = c.now()
    assert c.until(lambda: c.sick, 30)
    c.say(f"the health check: node {c.sick[0]} stands still, {c.behind} writes behind")
    seen = c.now()
    # One node at a time, so that the cluster keeps working. The leader first, because it is what sends.
    for i in [leader, *[i for i in range(3) if i != leader]]:
        c.down(i)
        c.up(i, good)
        c.say(f"node {i} gets the old program")
        # Waiting for "well" here would be in vain: it takes until the last bad node is gone.
        assert c.until(lambda: c.ask(i, "status"), 60)
        c.leader()
    assert c.until(c.well, 60)
    c.say("all nodes are well again")
    return c.end() | dict(outcome="undone", restart_to_seen_s=round(seen - restarted, 2), seen_to_well_s=round(c.events[-1]["at"] - seen, 2))


def main():
    good = build("good")
    bad = build("bad", bug=True)
    always = build("always", bug=True, always=True)
    out = dict(staged=True, nodes=3, clients=4, health=f"a node stands still for {STANDS_STILL:g} second while the others move on by {BEHIND} writes or more",
               good=with_flag("good", good), bad=with_flag("bad", bad), no_flag=without_flag(always, good))
    # The same again, to see how much the times move.
    keep = ("restart_to_seen_s", "seen_to_well_s", "slowest_write_ms", "writes_behind")
    behind = lambda r: max(b for t, *nodes in r["behind"] for b in nodes if b)
    for name, again in (("bad", lambda: with_flag("bad", bad)), ("no_flag", lambda: without_flag(always, good))):
        runs = [out[name], *[again() for _ in range(4)]]
        out[name]["five_runs"] = [{k: (r | {"writes_behind": behind(r)})[k] for k in keep} for r in runs]
    (ROOT / "timeline/release.json").write_text(json.dumps(out) + "\n")



try:
    main()
except BaseException:
    traceback.print_exc()
    subprocess.run(["pkill", "-f", str(WORK / "target")])
    os._exit(1)
