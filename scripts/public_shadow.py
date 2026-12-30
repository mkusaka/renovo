"""Plan a reviewed subset of public npm dependencies without applying it."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, normalize, require
from public_corpus import read_files

ROOT = Path(__file__).resolve().parents[1]
PROJECT = "eslint-plugin-with-tsc-error"
CURRENT = {"tslib": "^2.2.0", "compare-versions": "^3.6.0"}


def request(public=None):
    if public is not None:
        entry = load((ROOT / "fixtures/public-corpus.json").read_bytes())[PROJECT]
        source = load(read_files(public / PROJECT, entry["files"])["package.json"].encode())
        require({key: source["dependencies"][key] for key in CURRENT} == CURRENT)
    snapshot = dict(files={"package.json": json.dumps({"dependencies": CURRENT})},
                    config="{groupName:'runtime',rangeStrategy:'bump'}", releases={})
    permits = [dict(file="package.json", manager="npm", package=name) for name in CURRENT]
    return dict(repository="mkusaka/" + PROJECT, permits=permits, snapshot=snapshot)


def inspect(plan):
    require(plan["dependencies"] == len(CURRENT) and plan["warnings"] == [])
    observed = set()
    for group in plan["groups"]:
        require(group["name"] in ("runtime", "runtime (major)"))
        require(group["checked_files"] == ["package.json"])
        job, = group["jobs"]
        require(job["workspace"] == "." and job["manager"] == "npm" and job["updates"])
        for update in job["updates"]:
            name = update["dep"]["name"]
            require(name in CURRENT and name not in observed)
            require(update["dep"] == dict(name=name, manager="npm", datasource="npm",
                                          file="package.json", current=CURRENT[name]))
            require(update["next"].startswith("^") and update["next"] != CURRENT[name])
            observed.add(name)
    require(observed == set(CURRENT))
    return dict(packages=len(observed), groups=len(plan["groups"]), jobs=len(plan["groups"]))


def converge(snapshot, plan, invoke):
    """Replay only observed targets. No registry access during patch or replan."""
    normalize(plan, reference=False, require_checked_files=True)
    targets = {item["dep"]["name"]: item["next"]
               for group in plan["groups"] for item in group["jobs"][0]["updates"]}
    catalog = {"npm:" + name: [CURRENT[name][1:], target[1:]] for name, target in targets.items()}
    state = dict(snapshot, releases=catalog)
    require(invoke(state, "plan") == plan)
    expected = dict(CURRENT)
    for group in plan["groups"]:
        for update in group["jobs"][0]["updates"]:
            expected[update["dep"]["name"]] = update["next"]
        files = invoke(state, "patch", group["name"])
        require(files == {"package.json": json.dumps({"dependencies": expected})})
        state = dict(state, files=files)
    require(invoke(state, "plan") == dict(schema=1, dependencies=len(CURRENT), warnings=[], groups=[]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--public", type=Path)
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    try:
        data = request(args.public)
        if not args.live:
            data = data["snapshot"]
            data["releases"] = {"npm:tslib": ["2.2.0", "2.8.1"],
                                "npm:compare-versions": ["3.6.0", "6.1.1"]}
        binary = args.binary.resolve(strict=True)
        with tempfile.TemporaryDirectory() as scratch:
            def invoke(payload, *args):
                proc = subprocess.run([binary, *args], cwd=scratch, env={}, capture_output=True,
                                      check=True, input=json.dumps(payload).encode(), timeout=90)
                require(not proc.stderr and not any(Path(scratch).iterdir()))
                return load(proc.stdout)

            plan = invoke(data, "plan-public" if args.live else "plan")
            result = inspect(plan)
            converge(data["snapshot"] if args.live else data, plan, invoke)
            print(json.dumps(dict(result, live=args.live)))
    except (ValueError, TypeError, KeyError, OSError, subprocess.SubprocessError):
        parser.exit(1, "Public shadow observation failed\n")


if __name__ == "__main__":
    main()

