"""Replay two merges and four major proposals using pinned public npm declarations."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

from compare import load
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


PROJECT = "eslint-plugin-with-tsc-error"
# PR number, head revision, direct package, declared range, proposed range,
# and SHA-256 of the complete package.json at that head.
MAJORS = (
    (34, "c114d54e2fed6542f4db836d54856942dfc8d325", "prettier", "^2.3.0", "^3.1.0",
     "4303aa4fe208eb6c43621733f9b80908d1ba0419cb28381b7ea86288ac1879a0"),
    (35, "872ff2814c8c1d70db14a2f7c504ff85752485ae", "compare-versions", "^3.6.0", "^6.1.0",
     "042326c05902f7bd5883a3468d5a330bb79b8be729dd34c64be596f134fa7a55"),
    (38, "939daafeb163bded6a0f901ac21e4c65150a5725", "lint-staged", "^11.0.0", "^14.0.1",
     "f7a1b7e548c7bbc0e12664034236ce5f965ef18aa55283623402f5ea51c30fa3"),
    (40, "a889540e53f390f95b76426b2d0acaa6241f36c6", "lint-staged", "^11.0.0", "^15.1.0",
     "f102c9b041c6dbbb79e90775ffe224a01b413f9b2b9c6678fb705312d0161c72"),
)


def check_major(binary, manifest, case):
    _, _, name, current, target, expected = case
    package = load(manifest)
    require([package[section][name] for section in ("dependencies", "devDependencies")
             if name in package[section]] == [current])
    declarations = {**package["dependencies"], **package["devDependencies"]}
    require(len(declarations) == 14 and all(v.startswith("^") for v in declarations.values()))
    releases = {"npm:" + key: [value[1:]] for key, value in declarations.items()}
    releases["npm:" + name].append(target[1:])
    snapshot = dict(files={MANIFEST: manifest}, config="{rangeStrategy:'bump'}", releases=releases)
    with tempfile.TemporaryDirectory() as work:
        def run(*args):
            result = subprocess.run([binary, *args], cwd=work, env={}, timeout=30, check=True,
                                    capture_output=True, input=json.dumps(snapshot).encode())
            require(not result.stderr)
            return load(result.stdout)

        plan = run("plan")
        require(plan["dependencies"] == 14 and plan["warnings"] == [])
        group, = plan["groups"]
        job, = group["jobs"]
        dep = dict(name=name, current=current, file=MANIFEST, manager="npm", datasource="npm")
        require(group["name"] == f"npm:{name} (major)" and job["manager"] == "npm")
        require(job["updates"] == [dict(dep=dep, next=target)])
        patched = run("patch", group["name"])
        require(set(patched) == {MANIFEST} and hashlib.sha256(patched[MANIFEST].encode()).hexdigest() == expected)
        snapshot["files"] = patched
        require(run("plan") == dict(schema=1, dependencies=14, warnings=[], groups=[]))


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
        inventory = load(path.with_name("public-corpus.json").read_bytes())[PROJECT]["files"]
        manifest = read_files(args.root / PROJECT, {MANIFEST: inventory[MANIFEST]})[MANIFEST]
        for case in MAJORS:
            check_major(binary, manifest, case)
        print("major PR manifests matched", len(MAJORS))
    except (OSError, KeyError, IndexError, TypeError, ValueError, subprocess.SubprocessError):
        print("npm history mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
