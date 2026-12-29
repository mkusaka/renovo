"""Exercise the shipped planner against this checkout's two Cargo projects offline."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tomllib

from compare import require


def inventory(manifest, lock):
    package = manifest["package"]["name"]
    root, = [p for p in lock["package"] if p["name"] == package and "source" not in p]
    selected = {}
    for alias, spec in manifest["dependencies"].items():
        fields = {"version": spec} if isinstance(spec, str) else spec
        if "path" in fields:
            continue
        name = fields.get("package", alias)
        entry, = [row for row in root["dependencies"] if row.split()[0] == name]
        match, = [p for p in lock["package"] if p["name"] == name and
                  (" " not in entry or entry.split()[1] == p["version"])]
        require(match["source"] == "registry+https://github.com/rust-lang/crates.io-index")
        require(name not in selected)
        selected[name] = fields["version"], match["version"]
    require(selected)
    return selected


def check(binary, prefix):
    path = prefix + "Cargo.toml"
    raw = Path(path).read_text()
    manifest = tomllib.loads(raw)
    locked = inventory(manifest, tomllib.loads(Path(prefix + "Cargo.lock").read_text()))
    snapshot = {"files": {path: raw}, "config": "{groupName:'self'}",
                "releases": {"crate:" + name: [version] for name, (_, version) in locked.items()}}

    def run(*args):
        proc = subprocess.run([binary, *args], env={}, capture_output=True,
                              input=json.dumps(snapshot).encode(), timeout=30, check=True)
        return json.loads(proc.stdout)

    deps = run("extract")
    require(len(deps) == len(locked))
    for dep in deps:
        require(dep["manager"] == "cargo" and dep["datasource"] == "crate" and dep["file"] == path)
    require({row["name"]: row["current"] for row in deps} ==
            {name: current for name, (current, _) in locked.items()})
    plan = run("plan")
    require(plan["dependencies"] == len(locked) and not plan["warnings"] and not plan["groups"])
    return len(locked)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        counts = [check(args.binary, root) for root in ("", "fuzz/")]
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Self-hosted dependency check failed\n")
    print(json.dumps({"projects": len(counts), "dependencies": sum(counts), "updates": 0}))


if __name__ == "__main__":
    main()
