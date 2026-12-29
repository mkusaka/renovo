"""Check real historical Go toolchain updates against both pinned Git revisions."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from public_corpus import read_files

CASES = {
    "trending": ("3005ffda82593e5b8fdf1085b6ff8b1b82445d4d",
                 "f71adcd8cd07a98ee84e48861abdd9ac4f96f66bb11dd886f9b066bb07bc74c4",
                 "662c0e747a98178cdbd70447465b38cdf17e8d5f9ba87784df298cf284519e33"),
    "tftidy": ("ce52e6699e9d89109a2c9436b5e6f92bb3a20436",
               "2e07171a8a5330f46e6ac154f29fc52ae378be1f139fc7965da1dc4402f73852",
               "f3d2a53a24b7e37723dbe1bc8b1dbc301d8ff50842287f84da30aeb9bc23699a"),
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
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
