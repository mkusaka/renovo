"""Replay SHA-bound CircleCI monthly image tags in memory."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

from public_corpus import read_files

FILE = ".circleci/config.yml"
RULE = {"matchManagers": ["circleci"], "matchDatasources": ["docker"],
        "matchPackageNames": ["cimg/base"]}


def require(condition):
    if not condition:
        raise ValueError("unexpected calendar result")


def check(binary, before, after, mode):
    old, new = [re.findall(r"(?m)^ *- image: cimg/base:([0-9]{4}\.[0-9]{2})\s*$", text)
                for text in (before, after)]
    require(len(old) == len(new) == 1 and old < new)
    snapshot = {"config": json.dumps({"packageRules": [{**RULE, "versioning": mode}]}),
                "releases": {"docker:cimg/base": old + new}}
    with tempfile.TemporaryDirectory() as work:
        def run(*args):
            result = subprocess.run([binary, *args], cwd=work, env={}, timeout=30, check=True,
                                    input=json.dumps(snapshot).encode(), capture_output=True)
            require(not result.stderr)
            return json.loads(result.stdout)

        for text, version in ((before, old[0]), (after, new[0])):
            snapshot["files"] = {FILE: text}
            require(run("extract") == [dict(manager="circleci", datasource="docker",
                                            name="cimg/base", file=FILE, current=version)])
            plan = run("plan")
            require(plan["dependencies"] == 1 and not plan["warnings"])
            if text == before:
                group, = plan["groups"]
                require(run("patch", group["name"]) == {FILE: after})
                job, = group["jobs"]
                update, = job["updates"]
                require(update["dep"]["name"] == "cimg/base" and update["next"] == new[0])
            else:
                require(not plan["groups"])
            edits = int(text == before)
            require(run("check-provider", binary) == dict(schema=1, manifests=1, dependencies=1,
                                                          custom_dependencies=0, groups=edits, edits=edits))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        inventory = Path(__file__).resolve().parents[1] / "fixtures/public-docker-history.json"
        cases = json.loads(inventory.read_bytes())
        require(set(cases) == {"circli-pr75", "circli-pr77", "circli-pr212"})
        for key, case in cases.items():
            require(case["path"] == FILE and re.fullmatch("[a-f0-9]{40}", case["merge"]))
            old, new = [read_files(args.root / f"{key}-{side}", {FILE: case[side]})[FILE]
                        for side in ("before", "after")]
            for mode in ("docker", "docker-calendar"):
                check(binary, old, new, mode)
                print(key, case["merge"], mode, "identical")
    except (KeyError, IndexError, TypeError, ValueError, OSError, subprocess.SubprocessError):
        print("image history mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

