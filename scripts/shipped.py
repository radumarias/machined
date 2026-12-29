#!/usr/bin/env python3
"""What we ship is the package `minikv` with one program in it. `minikv-test-node`, which can make up
flags, belongs to the test tools (human/contracts/flags.md). Red if it, or anything else that is only
for tests, gets into the package.
"""
import json, subprocess, sys

out = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], capture_output=True, text=True, check=True).stdout
package = next(p for p in json.loads(out)["packages"] if p["name"] == "minikv")
problems = [f"it has the program {t['name']}" for t in package["targets"] if "bin" in t["kind"] and t["name"] != "minikv"]
listed = subprocess.run(["cargo", "package", "--list", "--allow-dirty", "-p", "minikv"], capture_output=True, text=True, check=True).stdout.split()
problems += [f"it has the file {f}" for f in listed if "test-node" in f or "test_node" in f]
problems += [f"it needs {d['name']}" for d in package["dependencies"] if d["kind"] is None and d["name"] != "loom"]
for p in problems:
    print(f"The package of minikv is not what we ship: {p}")
if not problems:
    print("ok: the package of minikv has one program, and nothing of the test tools")
sys.exit(bool(problems))
