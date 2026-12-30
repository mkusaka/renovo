"""Check reviewed direct declarations in three staged npm projects without installing.

This is a narrow, hash-bound audit for Yarn Classic and single- or two-document pnpm v9
files. It checks SHA-512 field shape and locked versions. It never downloads
packages or verifies archive contents. Wildcard peers remain declarations.
"""
import argparse
import base64
import json
from pathlib import Path
import re
import subprocess
import sys

from compare import load, require
from public_corpus import read_files

INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
EXPECTED = {
    "mcp-shell-server": ("pnpm-lock.yaml", 12, 0, 0),
    "pi-speed-mode": ("pnpm-lock.yaml", 5, 1, 1),
    "eslint-plugin-with-tsc-error": ("yarn.lock", 14, 0, 3),
}


def numeric(pin):
    require(re.fullmatch(r"(?:0|[1-9][0-9]{0,7})(?:\.(?:0|[1-9][0-9]{0,7})){2}", pin))
    return tuple(map(int, pin.split(".")))


def check(pin, version, integrity):
    current, resolved = numeric(pin[1:] if pin.startswith(("^", "~")) else pin), numeric(version)
    if pin.startswith("^"):
        index = next((i for i, n in enumerate(current) if n), 2)
        require(resolved >= current and resolved[:index+1] == current[:index+1])
    elif pin.startswith("~"):
        require(resolved >= current and resolved[:2] == current[:2])
    else:
        require(current == resolved)
    require(integrity.startswith("sha512-"))
    raw = base64.b64decode(integrity[7:], validate=True)
    require(len(raw) == 64 and base64.b64encode(raw).decode() == integrity[7:])


def yarn(text, declarations):
    require("# yarn lockfile v1" in text.splitlines()[:3])
    blocks = {}
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        if not line.startswith(" "):
            require(line.endswith(":"))
            fields = []
            for raw in line[:-1].split(", "):
                descriptor = json.loads(raw) if raw.startswith('"') else raw
                require(descriptor not in blocks)
                blocks[descriptor] = fields
        else:
            require(blocks)
            fields.append(line)
    selected = set()
    locked = {}
    for name, pin in declarations.items():
        fields = blocks[f"{name}@{pin}"]
        selected.add(id(fields))
        version, = [json.loads(s[10:]) for s in fields if s.startswith("  version ")]
        integrity, = [s[12:] for s in fields if s.startswith("  integrity ")]
        check(pin, version, integrity)
        locked[name] = version
    # Multiple selectors can point to one Yarn entry.
    return locked, len({id(fields) for fields in blocks.values()} - selected)


def unquote(key):
    if key.startswith('"'):
        return json.loads(key)
    if key.startswith("'") and key.endswith("'"):
        return key[1:-1]
    return key


def rows(section):
    blocks = {}
    for line in section.splitlines():
        if not line.strip():
            continue
        if line.startswith("  ") and not line.startswith("   "):
            require(line.endswith((":", ": {}")))
            key = unquote(line.removesuffix(" {}")[2:-1])
            require(key not in blocks)
            blocks[key] = []
        else:
            require(blocks and line.startswith("    "))
            blocks[key].append(line)
    return blocks


def pnpm_integrity(fields):
    index, = [i for i, line in enumerate(fields) if line.startswith("    resolution:")]
    if fields[index] == "    resolution:":
        start, item, end = fields[index+1:index+4]
        require(start == "      {" and end == "      }")
        match = re.fullmatch(r"        integrity: (sha512-\S+),", item)
    else:
        match = re.fullmatch(r"    resolution: \{integrity: (sha512-\S+)\}", fields[index])
    require(match)
    return match[1]


def pnpm_document(text, sections):
    require(text.splitlines()[0] in ("lockfileVersion: '9.0'", 'lockfileVersion: "9.0"'))
    _, rest = text.split("\nimporters:\n")
    importers, rest = rest.split("\npackages:\n")
    packages, snapshots = rest.split("\nsnapshots:\n")
    packages, snapshots = rows(packages), rows(snapshots)
    lines = iter(s for s in importers.splitlines() if s)
    require(next(lines, None) == "  .:")
    if "packageManagerDependencies" in sections:
        require(next(lines, None) == "    configDependencies: {}")
    locked = {}
    for kind, declarations in sections.items():
        require(next(lines, None) == f"    {kind}:")
        for _ in declarations:
            key, specifier, target = [next(lines, "") for _ in range(3)]
            require(key.startswith("      ") and key.endswith(":"))
            name = unquote(key[6:-1])
            require(name not in locked and specifier == "        specifier: " + declarations[name])
            require(target.startswith("        version: "))
            value = target.split(": ", 1)[1]
            require(f"{name}@{value}" in snapshots)
            version = value.partition("(")[0]
            check(declarations[name], version, pnpm_integrity(packages[f"{name}@{version}"]))
            locked[name] = version
    require(next(lines, None) is None)
    return locked, len(packages) - len(locked)


def resolve(manifest, lock_name, lock):
    data = load(manifest)
    direct = {}
    sections = {}
    # pnpm writes optionalDependencies after devDependencies, independent
    # of the order of the source manifest.
    for key in ("dependencies", "devDependencies", "optionalDependencies"):
        section = data.get(key, {})
        require(isinstance(section, dict) and direct.keys().isdisjoint(section))
        if section:
            sections[key] = section
            direct.update(section)
    peers = data.get("peerDependencies", {})
    require(isinstance(peers, dict))
    backing = set(data.get("devDependencies", {}))
    if lock_name == "pnpm-lock.yaml":
        backing.update(data.get("dependencies", {}))
    require(all(pin == "*" and name in backing for name, pin in peers.items()))
    if lock_name == "yarn.lock":
        require("packageManager" not in data)
        locked, other = yarn(lock, direct)
    else:
        require(lock_name == "pnpm-lock.yaml")
        if "packageManager" in data:
            manager, version = data["packageManager"].split("@")
            require(manager == "pnpm" and manager not in direct)
            start, tools, lock = lock.split("---\n")
            require(not start)
            direct[manager] = version
            locked, other = pnpm_document(tools, {"packageManagerDependencies": {manager: version}})
        else:
            locked, other = {}, 0
        project, remaining = pnpm_document(lock, sections)
        locked.update(project)
        other += remaining
    require(locked.keys() == direct.keys())
    return direct, locked, len(peers), other


def coverage(manifest, lock_name, lock, binary=None):
    declared, locked, peers, other = resolve(manifest, lock_name, lock)
    tools = int("packageManager" in load(manifest))
    result = dict(direct=len(declared) - tools, package_managers=tools, wildcard_peers=peers)
    if binary:
        # Remaining records can include optional, platform-specific or stale entries.
        result["other_lock_entries"] = other
        result["plans"] = plans(binary, manifest, lock_name, lock, declared, locked)
    return result


def plans(binary, manifest, lock_name, lock, declared, locked):
    # The API accepts a release catalog. Restrict it to direct selectors,
    # including the separately verified package manager. No registry fetches.
    body = dict(files={"package.json": manifest, lock_name: lock}, config="{}",
                releases={"npm:" + name: [version] for name, version in locked.items()})

    def run(*args):
        proc = subprocess.run([binary, *args], input=json.dumps(body).encode(),
                              capture_output=True, timeout=30, env={}, check=True)
        return json.loads(proc.stdout)

    deps = run("extract")
    require(len(deps) == len(declared) and {d["name"]: d["current"] for d in deps} == declared)
    require(all(d["manager"] == d["datasource"] == "npm" and d["file"] == "package.json"
                for d in deps))
    report = {}
    for strategy in ("default", "replace", "auto"):
        body["config"] = "{}" if strategy == "default" else json.dumps({"rangeStrategy": strategy})
        plan = run("plan")
        require(not plan["warnings"] and plan["dependencies"] == len(declared))
        if strategy != "default":
            # Each verified lock already satisfies its manifest. Refuse even
            # an empty update group. No lock regeneration is authorized here.
            require(plan["groups"] == [])
        changes = set()
        for group in plan["groups"]:
            expected = load(manifest)
            for job in group["jobs"]:
                require(job["manager"] == "npm")
                for update in job["updates"]:
                    dep = update["dep"]
                    name = dep["name"]
                    require(dep in deps and name not in changes and declared[name].startswith(("^", "~")))
                    operator = declared[name][0]
                    require(update["next"].removeprefix(operator) == locked[name])
                    require(declared[name][1:] != locked[name])
                    changes.add(name)
                    section, = [s for s in ("dependencies", "devDependencies", "optionalDependencies")
                                if name in expected.get(s, {})]
                    expected[section][name] = operator + locked[name]
            patch = run("patch", group["name"])
            require(set(patch) == {"package.json"} and load(patch["package.json"]) == expected)
        report[strategy] = len(changes)
    require(report["auto"] == report["replace"] == 0)
    return report


def replay(root, binary=None):
    inventory = json.loads(INVENTORY.read_bytes())
    results = {}
    for project, (lock, count, tools, peers) in EXPECTED.items():
        folder = root / project
        names = ("package.json", lock)
        require(not folder.is_symlink() and all((folder / name).is_file()
                                                and not (folder / name).is_symlink() for name in names))
        files = read_files(folder, {name: inventory[project]["files"][name] for name in names})
        observed = coverage(files["package.json"], lock, files[lock], binary)
        require((observed["direct"], observed["package_managers"], observed["wildcard_peers"])
                == (count, tools, peers))
        if binary:
            require(observed["plans"]["default"] == (3 if project == "pi-speed-mode" else 0))
        results[project] = observed
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, help="Run offline extraction, planning and patch checks")
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, IndexError, RuntimeError, subprocess.SubprocessError):
        sys.exit("npm lock coverage verification failed")
