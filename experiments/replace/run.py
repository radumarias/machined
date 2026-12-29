#!/usr/bin/env python3
"""Nodes with the program from before and nodes with this one, together: rule N7 of human/contracts/node.md.

    python3 experiments/replace/run.py

Run once, before change 18 is merged. The older program is the commit that its page names. After that
no older version is kept, so this is no part of the checks.

1. simulated:   clusters with both versions of the replication, lost messages, crashes and replacements (src/main.rs).
2. real nodes:  three of them and eight clients that write all the time. They are killed one after the other, in a
                random order, and each is started again on its folder with the other program. In the last two cases
                the versions stay mixed, and whichever node leads is killed and comes back with the program it had.

Checked: every write that got `ok` is on every node within 5 seconds after the last one (N1, N2), no write takes
longer than 5 seconds (N3), a line with a time gets `error` on every node (N6). Results: timeline/replace.json.
"""
import json, os, random, re, shutil, signal, socket, subprocess, sys, threading, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
WORK = ROOT / ".work/replace"
RUNS = 5
LIMIT = 5.0


def sh(*command, **more):
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True, **more).stdout.strip()


class Cluster:
    def __init__(self, programs):
        shutil.rmtree(WORK / "data", ignore_errors=True)
        socks = [socket.create_server(("127.0.0.1", 0)) for _ in range(3)]
        self.addrs = [f"127.0.0.1:{s.getsockname()[1]}" for s in socks]
        [s.close() for s in socks]
        self.nodes, self.programs = [None] * 3, list(programs)
        [self.up(i) for i in range(3)]
        self.running, self.took, self.written = True, [], []
        self.leader()
        self.clients = [threading.Thread(target=self.client, args=(n,)) for n in range(8)]
        [c.start() for c in self.clients]

    def up(self, i):
        self.nodes[i] = subprocess.Popen([self.programs[i], WORK / "data" / str(i), "node", str(i), ",".join(self.addrs)], stderr=subprocess.DEVNULL)

    def again(self, i, program):
        self.nodes[i].send_signal(signal.SIGKILL)
        self.nodes[i].wait()
        time.sleep(random.uniform(0, 0.5))
        self.programs[i] = program
        self.up(i)
        self.until(lambda: self.ask(i, "status"), f"node {i} doesn't answer")

    def ask(self, i, line):
        try:
            host, port = self.addrs[i].split(":")
            with socket.create_connection((host, int(port)), 1) as s:
                s.settimeout(2)
                s.sendall(line.encode() + b"\n")
                return s.makefile().readline().strip()
        except OSError:
            return ""

    def until(self, what, why):
        end = time.time() + LIMIT
        while not (answer := what()):
            assert time.time() < end, why
            time.sleep(0.01)
        return answer

    def leader(self):
        return self.until(lambda: [i for i in range(3) if self.ask(i, "status").startswith("leader")], "N3: nobody leads")[0]

    def client(self, n):
        """Never the same key twice. After `retry` or a broken connection it tries the next node."""
        i, k = n % 3, 0
        while self.running:
            key, begun = f"c{n}-{k}", time.time()
            while not self.ask(i, f"put {key} {k}").startswith("ok") and time.time() - begun < 4 * LIMIT:
                i = (i + 1) % 3
                time.sleep(0.01)
            self.took.append(time.time() - begun)
            self.written.append((key, k))
            k += 1

    def no_times(self):
        """N6, on every node."""
        for i in range(3):
            self.until(lambda: self.ask(i, "put session anna ttl 1800") == "error", f"N6: node {i} took a line with a time")

    def end(self):
        self.running = False
        [c.join() for c in self.clients]
        end = time.time() + LIMIT
        # The last write of each client shows that a node has all before it: every node applies the same order (N2).
        for i in range(3):
            for key, value in reversed(self.written):
                while (got := self.ask(i, f"get {key}")) != f"value {value}":
                    assert time.time() < end, f"N1: node {i} says {got!r} for {key}, which got ok"
                    time.sleep(0.01)
            assert self.ask(i, "get session") == "none", "N6: the key session is there"
        self.no_times()

    def close(self):
        self.running = False
        [n.kill() or n.wait() for n in self.nodes]


def flag(c, state):
    """For every node that has the flag."""
    for i in range(3):
        c.until(lambda: c.ask(i, f"flag new-send {state}") == ("error" if c.programs[i] == NEWER else "ok"), f"node {i} doesn't switch new-send {state}")


def replace(before, after, new_send):
    c = Cluster([before] * 3)
    try:
        c.no_times()
        flag(c, new_send)
        for i in random.sample(range(3), 3):
            time.sleep(0.5)
            c.again(i, after)
            assert c.ask(i, "flags") == ("none" if after == NEWER else "new-send=off")
            if after == OLDER:
                flag(c, new_send)
        time.sleep(0.5)
        c.end()
        return c
    finally:
        c.close()


def halfway(programs, new_send):
    c = Cluster(random.sample(programs, 3))
    try:
        for _ in range(5):
            flag(c, new_send)
            time.sleep(0.5)
            leader = c.leader()
            c.again(leader, c.programs[leader])
        c.end()
        return c
    finally:
        c.close()


def real():
    cases = {
        "from the older to the newer": lambda s: replace(OLDER, NEWER, s),
        "from the newer to the older": lambda s: replace(NEWER, OLDER, s),
        "one older node, two newer ones, the leader is killed five times": lambda s: halfway([OLDER, NEWER, NEWER], s),
        "two older nodes, one newer one, the leader is killed five times": lambda s: halfway([OLDER, OLDER, NEWER], s),
    }
    out = []
    for name, case in cases.items():
        for state in ("off", "on"):
            runs = [case(state) for _ in range(RUNS)]
            slowest = max(max(c.took) for c in runs)
            assert slowest < LIMIT, f"N3: a write took {slowest:.1f} s"
            out.append(dict(case=name, new_send_on_the_older_nodes=state, runs=RUNS, writes=sum(len(c.took) for c in runs), lost=0, slowest_write_ms=round(slowest * 1000)))
            print(out[-1], flush=True)
    return out


assert not sh("git", "status", "--porcelain", "crates"), "commit the code first, so that the result says what was tried"
page = (ROOT / "human/changes/0018-settle-new-send.md").read_text()
commit = re.search(r'^"The older program" is .*`([0-9a-f]{40})`', page, re.M)[1]
OLDER = sh("scripts/older.sh", commit)
sh("cargo", "build", "-q", "--release", "-p", "minikv")
NEWER = str(ROOT / "target/release/minikv")
sh("scripts/prev.sh", commit)
sh("cargo", "build", "-q", "--release", "--manifest-path", "experiments/replace/Cargo.toml", env=dict(os.environ, CARGO_TARGET_DIR=str(WORK / "target")))
simulated = json.loads(sh(WORK / "target/release/replace", sys.argv[1] if len(sys.argv) > 1 else "20000").splitlines()[-1])
print(simulated, flush=True)
result = dict(rule="N7 v1", at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), older=commit,
              newer=sh("git", "log", "-1", "--format=%H", "--", "crates/minikv/src"), simulated=simulated, real_nodes=real())
(ROOT / "timeline/replace.json").write_text(json.dumps(result, indent=1) + "\n")
