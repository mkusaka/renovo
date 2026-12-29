"""Verify pinned, locally staged npm v3 graphs without running npm or repository code."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from public_corpus import read_files

MANIFEST = "package.json"
LOCK = "package-lock.json"


def require(test):
    if not test:
        raise ValueError("replay mismatch")


def check(binary, files, case):
    def run(command, data, *args, held=False):
        with tempfile.TemporaryDirectory() as work:
            proc = subprocess.run([binary, command, *args], input=json.dumps(data).encode(),
                                  capture_output=True, env={}, cwd=work, timeout=30)
        if held:
            require(proc.returncode == 1 and not proc.stdout
                    and proc.stderr == b"renovo: invalid or unsupported npm graph\n")
            return None
        require(not proc.returncode and not proc.stderr)
        return json.loads(proc.stdout)

    manifest = json.loads(files[MANIFEST])
    lock = json.loads(files[LOCK])
    nodes = lock["packages"]
    held = case["graph"] is None
    require((manifest["name"] != nodes[""]["name"]) == held)
    declarations = {}
    for section in ("dependencies", "devDependencies"):
        require(manifest[section] == nodes[""][section])
        require(declarations.keys().isdisjoint(manifest[section]))
        declarations.update(manifest[section])
    require(len(declarations) == case["direct"])
    report = run("verify-npm-graph", dict(schema=1, manifest=files[MANIFEST], lock=files[LOCK]), held=held)
    require(report == case["graph"])
    if report:
        require(report["records"] == len(nodes) - 1)
        require(report["nested"] == sum(path.count("node_modules/") > 1 for path in nodes))
    releases = {"npm:" + name: [nodes["node_modules/" + name]["version"]] for name in declarations}
    snapshot = dict(files={MANIFEST: files[MANIFEST]}, config="{}", releases=releases)
    deps = run("extract", snapshot)
    require(len(deps) == len(declarations) and {d["name"]: d["current"] for d in deps} == declarations)
    require(all(d["manager"] == d["datasource"] == "npm" for d in deps))
    for mode, count in [("auto", 0), ("bump", case["bump_groups"])]:
        snapshot["config"] = json.dumps({"rangeStrategy": mode})
        plan = run("plan", snapshot)
        require(not plan["warnings"] and len(plan["groups"]) == count)
    if held:
        require("locked_only" not in case)
        return
    updates = [update for group in plan["groups"] for job in group["jobs"] for update in job["updates"]]
    require(len(updates) == case["bump_groups"])
    req = dict(revision=case["commit"], files=files, group=dict(name="locked", updates=updates),
               trusted=[], locked_only=dict(before=case["files"], after=case["locked_only"]))
    output = run("verify-npm-update", req, "locked", case["commit"])
    require({key: hashlib.sha256(text.encode()).hexdigest() for key, text in output.items()} == case["locked_only"])
    expected_lock = json.loads(files[LOCK])
    for update in updates:
        name = update["dep"]["name"]
        section, = [key for key in ("dependencies", "devDependencies") if name in manifest[key]]
        target = "^" + nodes["node_modules/" + name]["version"]
        require(update["next"] == target)
        manifest[section][name] = target
        expected_lock["packages"][""][section][name] = target
    require(json.loads(output[MANIFEST]) == manifest and json.loads(output[LOCK]) == expected_lock)
    snapshot["files"] = {MANIFEST: output[MANIFEST]}
    plan = run("plan", snapshot)
    require(not plan["warnings"] and not plan["groups"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        inventory = Path(__file__).resolve().parents[1] / "fixtures/public-npm-graph.json"
        cases = json.loads(inventory.read_bytes())
        require(len(cases) == 4)
        for name, case in cases.items():
            require(name.isascii() and name.replace("-", "").isalnum())
            require(set(case["files"]) == {MANIFEST, LOCK})
            check(binary, read_files(args.root / name, case["files"]), case)
            status = "audited" if case["graph"] else "held"
            print(name, case["commit"], case["direct"], status)
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        print("npm graph replay failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
