"""Replay two public merge commits using only pinned package.json declarations."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

from public_corpus import read_files

MANIFEST = "package.json"


def require(condition):
    if not condition:
        raise ValueError("unexpected historical result")


def versions(files):
    # Derive candidates independently from the recorded declarations.
    manifest = json.loads(files[MANIFEST])
    require(list(manifest["peerDependencies"].values()) == ["*"] * 3)
    pins = {}
    for section, size in (("dependencies", 2), ("devDependencies", 12)):
        require(len(manifest[section]) == size)
        for name, value in manifest[section].items():
            require(name not in pins and re.fullmatch(r"\^[0-9]+\.[0-9]+\.[0-9]+", value))
            pins[name] = value
    return pins


def check(binary, before, after, count):
    old, new = versions(before), versions(after)
    require(old.keys() == new.keys())
    edits = {name: new[name] for name in old if old[name] != new[name]}
    require(len(edits) == count)
    releases = {"npm:" + name: sorted({old[name][1:], new[name][1:]}) for name in old}
    policy = {"rangeStrategy": "bump", "packageRules": [
        {"groupName": "nonmajor", "matchManagers": ["npm"], "matchUpdateTypes": ["minor", "patch"]}
    ]}
    snapshot = {"files": before, "config": json.dumps(policy), "releases": releases}
    with tempfile.TemporaryDirectory() as work:
        def run(*args):
            result = subprocess.run([binary, *args], cwd=work, env={}, timeout=30, check=True,
                                    capture_output=True, input=json.dumps(snapshot).encode())
            return json.loads(result.stdout)

        for files, pins in ((before, old), (after, new)):
            snapshot["files"] = files
            deps = run("extract")
            require(len(deps) == len(pins) and {d["name"]: d["current"] for d in deps} == pins)
            require(all(d["manager"] == d["datasource"] == "npm" and d["file"] == MANIFEST
                        for d in deps))
            plan = run("plan")
            require(not plan["warnings"])
            if files == after:
                require(not plan["groups"])
                continue
            group, = plan["groups"]
            job, = group["jobs"]
            require(group["name"] == "nonmajor" and job["manager"] == "npm")
            require(len(job["updates"]) == count)
            require({u["dep"]["name"]: u["next"] for u in job["updates"]} == edits)
            require(run("patch", group["name"]) == after)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        path = Path(__file__).resolve().parents[1] / "fixtures/public-history-npm.json"
        cases = json.loads(path.read_bytes())["cases"]
        require(set(cases) == {"eslint-pr4", "eslint-pr5"})
        require(cases["eslint-pr4"]["after"] == cases["eslint-pr5"]["before"])
        for name, case in sorted(cases.items()):
            require(re.fullmatch("[a-f0-9]{40}", case["merge"]))
            before, after = [read_files(args.root / f"{name}-{side}", {MANIFEST: case[side]})
                             for side in ("before", "after")]
            check(binary, before, after, case["edits"])
            print(name, case["merge"], case["edits"], "identical")
    except (OSError, KeyError, IndexError, TypeError, ValueError, subprocess.SubprocessError):
        print("npm history mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
