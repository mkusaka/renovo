"""Offline lock and CLI checks for two hash-pinned public Cargo projects.

Only single-package v4 lockfiles and literal three-part dependency versions
equal to the locked value are in scope. Target and optional dependencies count
as declarations regardless of host activation. No Cargo or package code runs.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

from compare import require
from public_corpus import read_files

INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
SECTIONS = ("dependencies", "dev-dependencies", "build-dependencies")
EXPECTED = {
    "lunox": {("cfg(unix)", "dependencies", "signal-hook", "0.4.7", True),
              ("cfg(unix)", "dev-dependencies", "rustix", "1.1.7", False)},
    "remelt": set(),
}


def declarations(doc):
    require(not {"workspace", "patch", "replace"}.intersection(doc))
    pins = {}
    for target, tables in [("", doc), *doc.get("target", {}).items()]:
        for section in SECTIONS:
            for alias, entry in tables.get(section, {}).items():
                spec = {"version": entry} if isinstance(entry, str) else entry
                require(isinstance(spec, dict) and set(spec).issubset(
                    {"version", "package", "optional", "features", "default-features"}))
                name = spec.get("package", alias)
                version = spec["version"]
                optional = spec.get("optional", False)
                require(isinstance(optional, bool) and name not in pins)
                require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version))
                pins[name] = (target, section, name, version, optional)
    return set(pins.values())


def audit(files):
    doc = tomllib.loads(files["Cargo.toml"])
    lock = tomllib.loads(files["Cargo.lock"])
    require(lock["version"] == 4)
    root = (doc["package"]["name"], doc["package"]["version"])
    packages = {}
    by_name = {}
    for entry in lock["package"]:
        key = entry["name"], entry["version"]
        require(key not in packages)
        if key == root:
            require("source" not in entry and "checksum" not in entry)
        else:
            require(entry["source"] == REGISTRY and re.fullmatch("[0-9a-f]{64}", entry["checksum"]))
        packages[key] = entry
        by_name.setdefault(key[0], []).append(key)

    def resolve(edge):
        # A bare name is valid only for a single locked version.
        name, _, version = edge.partition(" ")
        if not version:
            key, = by_name[name]
        else:
            key = name, version
        require(key in packages and key != root)
        return key

    graph = {}
    for key, entry in packages.items():
        deps = entry.get("dependencies", [])
        require(isinstance(deps, list))
        graph[key] = {resolve(edge) for edge in deps}
        require(key not in graph[key] and len(graph[key]) == len(deps))
    pins = declarations(doc)
    require(graph[root] == {(name, version) for _, _, name, version, _ in pins})
    seen = set()
    todo = [root]
    while todo:
        key = todo.pop()
        if key not in seen:
            seen.add(key)
            todo.extend(graph[key])
    require(seen == set(packages))
    return pins, dict(direct=len(pins), target_specific=sum(bool(p[0]) for p in pins),
                      optional=sum(p[4] for p in pins), development=sum(p[1] == SECTIONS[1] for p in pins),
                      transitive=len(seen) - 1 - len(pins))


def locked_plan(binary, files, pins):
    releases = {"crate:" + name: [version] for _, _, name, version, _ in pins}
    request = json.dumps(dict(files=files, config="{}", releases=releases)).encode()

    def run(command):
        proc = subprocess.run([binary, command], input=request, env={}, capture_output=True,
                              timeout=30, check=True)
        return json.loads(proc.stdout)

    deps = run("extract")
    require(isinstance(deps, list) and len(deps) == len(pins))
    for _, _, name, version, _ in pins:
        require(dict(name=name, current=version, file="Cargo.toml",
                     manager="cargo", datasource="crate") in deps)
    plan = run("plan")
    require(plan["dependencies"] == len(pins) and plan["groups"] == [] and plan["warnings"] == [])
    return len(plan["groups"])


def replay(root, binary):
    inventory = json.loads(INVENTORY.read_bytes())
    result = {}
    for project, expected in EXPECTED.items():
        directory = root / project
        names = ("Cargo.toml", "Cargo.lock")
        require(not directory.is_symlink() and all((directory / name).is_file()
                                                   and not (directory / name).is_symlink() for name in names))
        files = read_files(directory, {name: inventory[project]["files"][name] for name in names})
        pins, report = audit(files)
        require(pins == expected and tomllib.loads(files["Cargo.toml"])["package"]["name"] == project)
        report["locked_groups"] = locked_plan(binary, files, pins)
        result[project] = report
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, AttributeError, RuntimeError, subprocess.SubprocessError):
        sys.exit("Cargo lock coverage verification failed")

