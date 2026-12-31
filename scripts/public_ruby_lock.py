#!/usr/bin/env python3
"""Replay one hash-pinned public Gemfile and Gemfile.lock as inert text.

Only the reviewed snapshot grammar is recognized. Check all direct requirement
identities, transitive constraints, reachability and selected numeric versions
independently of Renovo. Bundler tool edges use the recorded tool version.
This is neither a Ruby parser nor an independent solver for dependency resolution,
artifact checksums, installation or the availability of synthetic releases.
The controlled unlocked patch changes only Gemfile. The same locked proposal
must be held; never publish it or treat it as a lock update.
"""
import argparse
import json
import operator
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from compare import require
from public_corpus import REVIEWED_ARTIFACT_HOLD, expect_refusal, read_files

INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
PROJECT = "sentry-ruby-issue-repro"
NAME = r"[a-zA-Z0-9_.-]+"
NUM = r"(?:0|[1-9][0-9]{0,8})"
TRIPLE = rf"{NUM}\.{NUM}\.{NUM}"
BOUND = rf"(?:~>|>=|<) {NUM}(?:\.{NUM}){{0,2}}"
TRANSITIVE = rf"(?:~>|>=|<=|!=|=|>|<) {NUM}(?:\.{NUM}){{0,2}}"
EDGE = re.compile(rf"      ({NAME})(?: \(({TRANSITIVE}(?:, {TRANSITIVE})?)\))?")
COMPARISONS = {"<": operator.lt, "<=": operator.le, "=": operator.eq,
               "!=": operator.ne, ">=": operator.ge, ">": operator.gt}
OPTIONS = r"(?:require: false|(?:platforms|groups): \[:\w+(?:, :\w+)*\])"
DECL = re.compile(
    rf" *gem '(?P<name>{NAME})'(?:, '(?P<a>{BOUND})')?"
    rf"(?:, '(?P<b>{BOUND})')?(?:, (?P<option>{OPTIONS}))? *"
)


def declarations(text):
    all_deps, literals, restricted = {}, {}, set()
    offset = 0
    for line in text.splitlines(keepends=True):
        code = line.partition("#")[0].rstrip()
        if re.match(r"^\s*gem\b", code):
            match = DECL.fullmatch(code)
            require(match and match["name"] not in all_deps)
            name = match["name"]
            bounds = [match[key] for key in ("a", "b") if match[key]]
            all_deps[name] = bounds
            if not bounds and match["option"] == "platforms: [:mingw, :mswin, :x64_mingw, :jruby]":
                restricted.add(name)
            if (not match["option"] and len(bounds) == 1 and
                    (bounds[0].startswith("~> ") or re.fullmatch(rf">= {TRIPLE}", bounds[0]))):
                literals[name] = (bounds[0], offset + match.start("a"))
        offset += len(line)
    require(all_deps)
    return all_deps, literals, restricted


def satisfied(version, bound):
    operator, raw = bound.split(" ")
    parts = [int(n) for n in raw.split(".")]
    base = tuple(parts + [0] * (3 - len(parts)))
    if operator in COMPARISONS:
        return COMPARISONS[operator](version, base)
    require(operator == "~>")
    count = max(1, len(parts) - 1)
    return version >= base and version[:count] == base[:count]


def evidence(files):
    deps, literals, restricted = declarations(files["Gemfile"])
    gems, platforms, direct, ruby, bundler = files["Gemfile.lock"].rstrip("\n").split("\n\n")
    header = "GEM\n  remote: https://rubygems.org/\n  specs:\n"
    require(gems.startswith(header))
    require(re.fullmatch(r"PLATFORMS\n  [a-zA-Z0-9_.-]+", platforms))
    require(re.fullmatch(rf"RUBY VERSION\n   ruby {TRIPLE}p[0-9]+", ruby))
    require(re.fullmatch(rf"BUNDLED WITH\n   {TRIPLE}", bundler))
    specs, children = {}, {}
    parent = None
    edges = 0
    for line in gems[len(header):].splitlines():
        match = re.fullmatch(rf"    ({NAME}) \(({TRIPLE})(-[a-zA-Z0-9_.-]+)?\)", line)
        if match:
            parent = match[1]
            require(parent != "bundler" and parent not in specs and (not match[3] or parent not in deps))
            specs[parent] = match[2]
            children[parent] = {}
        else:
            edge = EDGE.fullmatch(line)
            require(edge and parent and edge[1] != parent and edge[1] not in children[parent])
            children[parent][edge[1]] = edge[2].split(", ") if edge[2] else []
            edges += 1
    require(direct.startswith("DEPENDENCIES\n"))
    pinned = {}
    for line in direct.splitlines()[1:]:
        match = re.fullmatch(rf"  ({NAME})(?: \(({BOUND}(?:, {BOUND})?)\))?", line)
        require(match and match[1] not in pinned)
        pinned[match[1]] = match[2].split(", ") if match[2] else []
    require(pinned == deps)
    missing = deps.keys() - specs.keys()
    require(missing == restricted)
    if restricted:
        require(platforms == "PLATFORMS\n  x86_64-darwin-19")
    versions = {name: tuple(map(int, text.split("."))) for name, text in specs.items()}
    versions["bundler"] = tuple(map(int, bundler.split()[-1].split(".")))
    active = set(deps) - missing
    require(active)
    for name in active:
        require(all(satisfied(versions[name], bound) for bound in deps[name]))
    pending, seen = active.copy(), set()
    while pending:
        parent = pending.pop()
        seen.add(parent)
        for child, bounds in children[parent].items():
            require(child in versions and all(satisfied(versions[child], bound) for bound in bounds))
            if child != "bundler" and child not in seen:
                pending.add(child)
    require(seen == set(specs))
    counts = dict(direct=len(deps), platform_without_spec=len(missing), specs=len(specs), edges=edges,
                  unversioned=sum(not b for b in deps.values()), literals=len(literals))
    return counts, {name: (bound, offset, specs[name]) for name, (bound, offset) in literals.items()}


def control(text, literals):
    releases, expected, bumps = {}, {}, []
    for name, (value, start, locked) in literals.items():
        operator, raw = value.split()
        numbers = list(map(int, raw.split(".")))
        versions = [locked]
        if operator == ">=":
            bumps.append(name)
            replacement = f">= {locked}"
        else:
            # Advance beyond the entire permitted minor or major line.
            index = 1 if len(numbers) == 3 else 0
            numbers[index] += 1
            numbers[index + 1:] = [0] * (len(numbers) - index - 1)
            replacement = "~> " + ".".join(map(str, numbers))
            versions.append(".".join(map(str, numbers + [0] * (3 - len(numbers)))))
        releases["rubygems:" + name] = versions
        if replacement != value:
            expected[name] = replacement
    for name, (old, offset, _) in sorted(literals.items(), key=lambda row: -row[1][1]):
        require(text[offset:offset + len(old)] == old)
        text = text[:offset] + expected.get(name, old) + text[offset + len(old):]
    config = {"groupName": "ruby-trial", "separateMajorMinor": False}
    if bumps:
        config["packageRules"] = [{"matchPackageNames": bumps, "rangeStrategy": "bump"}]
    return config, releases, expected, text


def trial(binary, files, literals):
    snapshot = {
        "files": files, "config": "{}",
        "releases": {"rubygems:" + name: [item[2]] for name, item in literals.items()},
    }
    with tempfile.TemporaryDirectory() as work:
        def invoke(*args):
            return subprocess.run([binary, *args], input=json.dumps(snapshot).encode(),
                                  cwd=work, env={}, timeout=30, capture_output=True)

        def run(*args):
            proc = invoke(*args)
            require(proc.returncode == 0 and not proc.stderr)
            return json.loads(proc.stdout)

        extracted = run("extract")
        require(len(extracted) == len(literals))
        for dep in extracted:
            require(dep == dict(manager="bundler", datasource="rubygems", file="Gemfile",
                                name=dep["name"], current=literals[dep["name"]][0]))
        require({dep["name"] for dep in extracted} == literals.keys())
        locked = run("plan")
        require(locked["dependencies"] == len(literals) and not locked["warnings"] and not locked["groups"])

        config, releases, expected, text = control(files["Gemfile"], literals)
        snapshot.update(config=json.dumps(config), releases=releases)
        report = run("plan")
        require(report["dependencies"] == len(literals) and not report["warnings"])
        group, = report["groups"]
        job, = group["jobs"]
        require(group["name"] == "ruby-trial" and job["workspace"] == "." and job["manager"] == "bundler")
        require(len(job["updates"]) == len(expected) and all(u["dep"] in extracted for u in job["updates"]))
        require({u["dep"]["name"]: u["next"] for u in job["updates"]} == expected)
        # The actual reviewed snapshot contains Gemfile.lock. The synthetic
        # release catalog is not an independently regenerated lock, so the
        # ordinary patch must be denied without output. Keep the exact
        # original plan and independently computed expected Gemfile bytes.
        expect_refusal(invoke("patch", group["name"]), REVIEWED_ARTIFACT_HOLD)
        # A separate in-memory *unlocked* manifest control exercises the
        # editor and its bytes, never a paired publication path. Requiring
        # the same plan prevents changing the selected release or grouping.
        snapshot["files"] = {"Gemfile": files["Gemfile"]}
        require(run("plan") == report)
        require(run("patch", group["name"]) == {"Gemfile": text})
        # Replanning the synthetic changed manifest is read-only. The
        # original lock must still be rejected by independent graph evidence.
        snapshot["files"] = {**files, "Gemfile": text}
        try:
            evidence(snapshot["files"])
        except ValueError:
            pass
        else:
            raise ValueError("synthetic Gemfile unexpectedly matches original lock")
        again = run("plan")
        require(again["dependencies"] == len(literals) and not again["warnings"] and not again["groups"])
        return dict(locked_groups=0, controlled_groups=1, locked_patch_held=1,
                    unlocked_control_groups=1, edits=len(expected), followup_groups=0)


def stale_edges(lock):
    # Change one edge in place, even when identical requirements occur
    # under different parents. Preserve every selected version and count.
    selected = dict(re.findall(rf"^    ({NAME}) \(({TRIPLE})(?:-[a-zA-Z0-9_.-]+)?\)$", lock, re.M))
    selected["bundler"] = lock.rsplit("BUNDLED WITH\n   ", 1)[1].strip()
    offset = 0
    for line in lock.splitlines(keepends=True):
        edge = EDGE.fullmatch(line.removesuffix("\n"))
        if edge:
            child, bound = edge.groups()
            if child == "actionpack" and bound == "= 5.2.6":
                stale = "= 5.2.7"
            elif child == "bundler" and bound == ">= 1.3.0":
                stale = ">= 3.0.0"
            else:
                stale = "!= " + selected[child]
            yield lock[:offset] + f"      {child} ({stale})\n" + lock[offset + len(line):]
        offset += len(line)


def reject_stale_edges(binary, work, envelope):
    deadline = time.monotonic() + 30
    rejected = 0
    for changed in stale_edges(envelope["lock"]):
        try:
            evidence({"Gemfile": envelope["manifest"], "Gemfile.lock": changed})
        except ValueError:
            pass
        else:
            raise ValueError("independent inspection accepted stale Ruby constraint")
        remaining = deadline - time.monotonic()
        require(remaining > 0)
        proc = subprocess.run([binary, "verify-bundler-graph"], cwd=work, env={}, timeout=remaining,
                              input=json.dumps(dict(envelope, lock=changed)).encode(), capture_output=True)
        require(proc.returncode == 1 and not proc.stdout
                and proc.stderr == b"renovo: invalid or unsupported Bundler graph\n")
        rejected += 1
    return rejected


def shadow_pair(root, files, literals):
    """Capture declaration values, with a fixed catalog and a single explicit group."""
    from compare import REVISION
    from ruby_oracle import reference
    import hashlib

    config, releases, expected, _ = control(files["Gemfile"], literals)
    samples = {}
    for name, (value, start, locked) in literals.items():
        text = files["Gemfile"]
        line = text[text.rfind("\n", 0, start) + 1:].splitlines()[0]
        require(line.strip() == f"gem '{name}', '{value}'")
        bump = value.startswith(">=")
        samples[name] = dict(source=line + "\n", currentVersion=value[3:] if bump else locked,
                             newVersion=releases["rubygems:" + name][-1],
                             rangeStrategy="bump" if bump else "replace")
    answers = reference(root, samples)
    require(answers.keys() == literals.keys())
    updates = []
    for name, row in answers.items():
        value = literals[name][0]
        require(row["depName"] == name and row["datasource"] == "rubygems"
                and row["currentValue"] == f"'{value}'")
        target = row["next"]
        require(isinstance(target, str) and target == f"'{expected[name]}'")
        dep = dict(file="Gemfile", manager="bundler", datasource="rubygems", name=name, current=value)
        updates.append(dict(dep=dep, next=target[1:-1]))
    data = json.dumps(dict(files=files, config=json.dumps(config), releases=releases),
                      sort_keys=True, separators=(",", ":")).encode()
    return data, dict(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest(),
                      warnings=[], groups=[dict(name=config["groupName"], updates=updates)])


def replay(root, binary, reference_root=None):
    directory = root / PROJECT
    names = ("Gemfile", "Gemfile.lock")
    require(not directory.is_symlink() and all((directory / name).is_file()
            and not (directory / name).is_symlink() for name in names))
    inventory = json.loads(INVENTORY.read_bytes())[PROJECT]["files"]
    files = read_files(directory, {name: inventory[name] for name in names})
    counts, literals = evidence(files)
    require(counts == dict(direct=21, platform_without_spec=1, specs=89, edges=122, unversioned=9, literals=9))
    binary = binary.resolve(strict=True)
    with tempfile.TemporaryDirectory() as work:
        envelope = dict(schema=1, manifest=files["Gemfile"], lock=files["Gemfile.lock"])
        proc = subprocess.run([binary, "verify-bundler-graph"], cwd=work, env={}, timeout=30,
                              input=json.dumps(envelope).encode(), capture_output=True, check=True)
        require(not proc.stderr and json.loads(proc.stdout) == {
            "schema": 1, **{key: value for key, value in counts.items() if key != "literals"}
        })
        require(reject_stale_edges(binary, work, envelope) == counts["edges"])
    results = trial(binary, files, literals)
    require(results["edits"] == 9)
    if reference_root is not None:
        from shadow import audit
        data, expected = shadow_pair(reference_root, files, literals)
        observation = audit(data, expected, binary, 3, 65536, 2000)
        require(not observation["differences"] and not observation["warnings"] and not observation["over_budget"])
        results["shadow"] = observation
    return {**counts, **results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--reference", type=Path, help="Prepared pinned Renovate source directory")
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary, args.reference), sort_keys=True))
    except (KeyError, OSError, TypeError, ValueError, RuntimeError, subprocess.SubprocessError):
        sys.exit("Ruby lock evidence verification failed")


if __name__ == "__main__":
    main()

