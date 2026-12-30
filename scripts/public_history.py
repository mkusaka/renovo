"""Check historical Go module and toolchain updates against pinned Git revisions."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

from compare import load, normalize, require
from public_corpus import read_files
from public_go_sums import INVENTORY, requirements

CASES = {
    "trending": ("3005ffda82593e5b8fdf1085b6ff8b1b82445d4d",
                 "f71adcd8cd07a98ee84e48861abdd9ac4f96f66bb11dd886f9b066bb07bc74c4",
                 "662c0e747a98178cdbd70447465b38cdf17e8d5f9ba87784df298cf284519e33"),
    "tftidy": ("ce52e6699e9d89109a2c9436b5e6f92bb3a20436",
               "2e07171a8a5330f46e6ac154f29fc52ae378be1f139fc7965da1dc4402f73852",
               "f3d2a53a24b7e37723dbe1bc8b1dbc301d8ff50842287f84da30aeb9bc23699a"),
}

MODI_HISTORY = {
    "modi-pr97-before": ("245140b49705041f06774a44f0426952adbddfa8",
                         "36c160adc382c87aee97887a4b40974b90e2e04ec64197cd2dd5c0dec1af5adf"),
    # The merge of #97 and base of #102 have identical go.mod bytes.
    "modi-pr97-after": ("4c4598c164234e7dae12629866f53d02e25a5bb4",
                        "7d11f6e2b92cf322db08f5cd00a28357006edfd43ceb6aa835a63c05a9678ebd"),
}


def check(binary, before, after):
    with tempfile.TemporaryDirectory() as work:
        snapshot = {"files": before, "config": "{}", "releases": {}}

        def run(*args):
            proc = subprocess.run([binary, *args], capture_output=True, check=True, env={},
                                  cwd=work, timeout=30, input=json.dumps(snapshot).encode())
            return json.loads(proc.stdout)

        for dep in run("extract"):
            key = dep["datasource"] + ":" + dep["name"]
            snapshot["releases"].setdefault(key, []).append(dep["current"])
        if snapshot["releases"].get("golang-version:go") != ["1.27.2"]:
            raise ValueError("incorrect original toolchain")
        snapshot["releases"]["golang-version:go"].append("1.27.3")
        first = run("plan")
        group, = first["groups"]
        if first["warnings"] or before == after or run("patch", group["name"]) != after:
            raise ValueError("different result")
        snapshot["files"] = after
        again = run("plan")
        if again["warnings"] or again["groups"]:
            raise ValueError("non-idempotent update")


def check_modi(binary, before, intermediate, after):
    path = "go.mod"
    module = "github.com/go-git/go-git/v5"
    targets = {
        module: ("v5.19.4", "v5.19.5"),
        "golang.org/x/crypto": ("v0.59.0", "v0.60.0"),
        "golang.org/x/net": ("v0.62.0", "v0.64.0"),
    }
    indirect = [name for name in targets if name != module]
    pins = requirements(before[path])
    toolchain, = re.findall(r"^toolchain go(\d+\.\d+\.\d+)$", before[path], re.MULTILINE)
    require(toolchain == "1.27.4" and all(pins[name] == old for name, (old, _) in targets.items()))
    releases = {f"go:{name}": [version] for name, version in pins.items()}
    for name, (_, target) in targets.items():
        releases[f"go:{name}"].append(target)
    # A newer unrelated indirect release must stay outside the replay.
    require(pins["github.com/skeema/knownhosts"] == "v1.3.1")
    releases["go:github.com/skeema/knownhosts"].append("v1.3.2")
    releases["golang-version:go"] = [toolchain, "1.27.5"]
    # The historical resolver changed two indirect declarations. Replaying
    # their observed values does not run a resolver or update go.sum.
    config = dict(packageRules=[
        dict(matchManagers=["gomod"], matchDepTypes=["require"], matchPackageNames=[module], groupName="module"),
        dict(matchManagers=["gomod"], matchDepTypes=["indirect"], enabled=False),
        dict(matchManagers=["gomod"], matchDepTypes=["indirect"], matchPackageNames=indirect,
             groupName="module", enabled=True),
        dict(matchManagers=["gomod"], matchDepTypes=["toolchain"], groupName="toolchain"),
    ])
    snapshot = dict(files=before, config=json.dumps(config), releases=releases)
    expected = {
        "module": tuple(sorted(("gomod", "go", name, old, path, target)
                               for name, (old, target) in targets.items())),
        "toolchain": (("gomod", "golang-version", "go", toolchain, path, "1.27.5"),),
    }
    with tempfile.TemporaryDirectory() as work:
        def invoke(*args):
            result = subprocess.run([binary, *args], capture_output=True, check=True, env={},
                                    cwd=work, timeout=30, input=json.dumps(snapshot).encode())
            require(not result.stderr)
            return load(result.stdout)

        for stage, files in (("toolchain", intermediate), ("module", after)):
            groups, warnings = normalize(invoke("plan"), reference=False, require_checked_files=True)
            require(not warnings and groups == {(name, updates): 1 for name, updates in expected.items()})
            require(invoke("patch", stage) == files)
            snapshot["files"] = files
            del expected[stage]
        groups, warnings = normalize(invoke("plan"), reference=False, require_checked_files=True)
        require(not groups and not warnings)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    for name, (commit, old, new) in CASES.items():
        try:
            before = read_files(args.root / (name + "-before"), {"go.mod": old})
            after = read_files(args.root / (name + "-after"), {"go.mod": new})
            check(binary, before, after)
        except (KeyError, OSError, ValueError, subprocess.SubprocessError):
            print(name, "history mismatch")
            return 1
        print(name, commit, "identical")
    try:
        before, intermediate = [read_files(args.root / label, {"go.mod": digest})
                                for label, (_, digest) in MODI_HISTORY.items()]
        after = read_files(args.root / "modi", {"go.mod": load(INVENTORY.read_bytes())["modi"]["files"]["go.mod"]})
        check_modi(binary, before, intermediate, after)
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        print("modi history mismatch")
        return 1
    print("modi PR 97 and PR 102 identical go.mod patches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
