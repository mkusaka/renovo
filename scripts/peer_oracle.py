#!/usr/bin/env python3
"""Compare repeated npm peer widening against the pinned Renovate lookup pipeline."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from npm_ranges_oracle import PROBE

PRESET = {"extends": [":widenPeerDependencies"]}
EXPLICIT = {"packageRules": [{"matchDepTypes": ["peerDependencies"], "rangeStrategy": "widen"}]}

# Resolve both the preset and the ordinary rule before running the same
# release selection pipeline used for the default and automatic modes.
PEER_PROBE = """
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
const {config:preset} = await resolveConfigPresets(""" + json.dumps(PRESET) + """);
delete preset.description;
const explicit = """ + json.dumps(EXPLICIT) + """;
""" + PROBE.replace(
    "['default','auto','replace','bump']", "['default','auto','preset','explicit']"
).replace(
    "if(mode!=='default') config.rangeStrategy=mode;",
    """
    if (mode === 'auto') config.rangeStrategy = mode;
    if (mode === 'preset' || mode === 'explicit') {
      const rules = mode === 'preset' ? preset : explicit;
      const policy = await applyPackageRules({...config,...rules});
      if (policy.rangeStrategy !== 'widen') throw Error('Unresolved peer rule');
      config.rangeStrategy = policy.rangeStrategy;
    }
    """
).replace("JSON.stringify({results})", "JSON.stringify({preset,results})")

# Each row supplies a sorted release history and the new arm(s) or exact pins
# in independent updates. Include a release from the final current arm so that
# the upstream resolver does not need to infer a missing registry history.
ONE = "^1.2.3"
TWO = ONE + " || ^2.0.0"
THREE = TWO + " || ^3.0.0"
CASES = (
    (ONE, "1.2.3 1.9.9", ()),
    (ONE, "1.2.3 1.9.9 2.3.7", ("^2.0.0",)),
    (ONE, "1.2.3 2.3.7 3.4.5", ("^3.0.0",)),
    (TWO, "1.2.3 2.3.7 2.7.0", ()),
    (TWO, "1.2.3 2.3.7 3.4.5", ("^3.0.0",)),
    (TWO, "1.2.3 2.3.7 3.4.5 4.1.2", ("^4.0.0",)),
    (THREE, "1.2.3 2.3.7 3.4.5 4.1.2", ("^4.0.0",)),
    (ONE + " || ^3.0.0", "1.2.3 2.7.7 3.1.0", ()),
    (ONE + " || ^3.0.0", "1.2.3 2.7.7 3.4.5 4.1.2", ("^4.0.0",)),
    (TWO, "1.2.3 2.7.7 3.1.0-alpha.1", ()),
    ("^0.4.1", "0.4.1 0.4.9", ()),
    ("^0.4.1", "0.4.1 0.5.5", ("^0.5.0",)),
    ("^0.4.1", "0.4.1 1.2.3", ("^1.0.0",)),
    ("^0.4.1", "0.4.1 0.5.5 1.2.3", ("^0.5.0", "^1.0.0")),
    ("^0.4.1 || ^0.5.0", "0.4.1 0.5.5 0.5.6", ()),
    ("^0.4.1 || ^0.5.0", "0.4.1 0.5.5 0.6.1", ("^0.6.0",)),
    ("^0.0.0", "0.0.0 0.0.1", ("^0.0.1",)),
    ("^0.0.1", "0.0.1 0.0.2", ("^0.0.2",)),
    ("^0.0.1 || ^0.0.2", "0.0.1 0.0.2 0.0.3", ("^0.0.3",)),
    ("^0.0.1 || ^0.0.2", "0.0.1 0.0.2 0.2.9", ("^0.2.0",)),
    ("~1.2.3", "1.2.3 1.2.9", ()),
    ("~1.2.3", "1.2.3 1.3.3", ("~1.3.0",)),
    ("~1.2.3", "1.2.3 2.5.6", ("~2.5.0",)),
    ("~1.2.3", "1.2.3 1.3.3 2.5.6", ("~1.3.0", "~2.5.0")),
    ("~1.2.3 || ~1.3.0", "1.2.3 1.3.3 2.5.6", ("~2.5.0",)),
    ("~0.0.1", "0.0.1 0.0.4", ()),
    ("~0.1.0", "0.1.0 0.2.4", ("~0.2.0",)),
    ("^1.2.3 || ^2.4.5", "1.2.3 2.4.5 2.5.6", ()),
    ("^1.2.3 || ^2.4.5", "1.2.3 2.4.5 3.4.5", ("^3.0.0",)),
    ("^0.1.1 || ^0.2.3", "0.1.1 0.2.3 0.2.6", ()),
    ("^0.1.1 || ^0.2.3", "0.1.1 0.2.3 0.3.4", ("^0.3.0",)),
    ("~1.2.3 || ~2.4.5", "1.2.3 2.4.5 2.4.8", ()),
    ("~1.2.3 || ~2.4.5", "1.2.3 2.4.5 2.5.6", ("~2.5.0",)),
    ("1.2.3 || ^1.4.5", "1.2.3 1.3.4 1.4.5", ()),
    ("1.2.3 || ^1.4.5", "1.2.3 1.4.5 2.5.6", ("^2.0.0",)),
    ("1.2.3 || ~1.2.5", "1.2.3 1.2.4 1.2.5", ()),
    ("1.2.3 || ~1.2.5", "1.2.3 1.2.5 1.3.4", ("~1.3.0",)),
    ("~1.2.3 || ^1.3.0", "1.2.3 1.3.0 2.5.6", ("^2.0.0",)),
    ("1.2.3 || ^2.0.0", "1.2.3 2.0.0 2.5.6", ()),
    ("1.2.3 || ^2.0.0", "1.2.3 2.0.0 3.4.5", ("^3.0.0",)),
    ("^1.2.3 || ~2.4.5", "1.2.3 2.4.5 2.5.6", ("~2.5.0",)),
    ("^1.2.3 || ~2.4.5", "1.2.3 2.4.5 3.4.5", ("~3.4.0",)),
    ("~1.2.3 || ^2.4.5", "1.2.3 2.4.5 2.5.6", ()),
    ("~1.2.3 || ^2.4.5", "1.2.3 2.4.5 3.4.5", ("^3.0.0",)),
    ("1.2.3", "1.2.3 1.2.4", ("1.2.4",)),
    ("1.2.3", "1.2.3 1.3.3", ("1.3.3",)),
    ("1.2.3", "1.2.3 2.5.6", ("2.5.6",)),
)


# Both members have an independent major and non-major candidate. Keep the
# release histories intact on replay so a missing lower line stays missing.
MEMBERS = (("api", 13), ("web", 23))


def requirements(i):
    current, _, (minor, major) = CASES[i]
    return {"peer": current, "minor": f"{current} || {minor}", "major": f"{current} || {major}",
            "both": f"{current} || {minor} || {major}"}


def cases():
    rows = []
    expected = Counter()
    for i, (current, history, arms) in enumerate(CASES):
        name = f"peer-{i}"
        rows.append(dict(section="peerDependencies", name=name, requirement=current,
                         releases=history.split(), locked=None))
        for arm in arms:
            target = f"{current} || {arm}" if arm.startswith(("^", "~")) else arm
            expected[name, current, target] += 1
            # Replay every proposed edit with its own eligible release line.
            # Two independent branches may still have a pending sibling.
            if len(arms) == 1:
                rows.append(dict(rows[-1], name=f"replay-{i}", requirement=target))

    for _, i in MEMBERS:
        values = requirements(i)
        for state in ("minor", "major", "both"):
            rows.append(dict(section="peerDependencies", name=f"{state}-{i}",
                             requirement=values[state], releases=CASES[i][1].split(), locked=None))
        expected[f"minor-{i}", values["minor"], values["both"]] += 1
    return rows, expected


def invoke(binary, args, payload):
    proc = subprocess.run([binary, *args], input=json.dumps(payload).encode(),
                          env={}, capture_output=True, check=True, timeout=30)
    require(not proc.stderr)
    return load(proc.stdout)


def declarations(state):
    files = {}
    for member, i in MEMBERS:
        value = requirements(i)[state]
        peers = {f"peer-{i}": value} if member == "api" else {"bridge": f"npm:peer-{i}@{value}"}
        files[f"{member}/package.json"] = json.dumps(dict(name=member, peerDependencies=peers))
    return files


def workspace(binary, config, reference):
    # The upstream lookup selects requirements. The group threshold, member
    # partitions and alias-preserving edits are Renovo integration checks.
    root = {"package.json": json.dumps(dict(private=True, workspaces=["api", "web"]))}
    catalog = {f"npm:peer-{i}": CASES[i][1].split() for _, i in MEMBERS}
    labels = {"minor": "shared", "major": "shared (major)", "both": "shared (major)"}

    def check(state, targets, minimum=2, partial=False):
        releases = catalog.copy()
        if partial:
            releases["npm:peer-23"] = releases["npm:peer-23"][:-1]
        payload = dict(files=root | declarations(state), releases=releases,
                       config=json.dumps(dict(config, groupName="shared", minimumGroupSize=minimum)))
        plan = invoke(binary, ["plan"], payload)
        groups, warnings = normalize(plan, reference=False, require_checked_files=True)
        require(plan["dependencies"] == len(MEMBERS) and not warnings)
        expected = Counter()
        for target in targets:
            updates = []
            for member, i in MEMBERS:
                name = f"peer-{i}"
                values = requirements(i)
                current, after = values[state], values[target]
                require(reference[f"{state}-{i}", current, after] == 1)
                updates.append(("npm", "npm", name, current, f"{member}/package.json", after))
            expected[labels[target], tuple(sorted(updates))] += 1
        require(groups == expected)
        for target in targets:
            require(invoke(binary, ["patch", labels[target]], payload) == declarations(target))

    check("peer", ("minor", "major"))
    check("minor", ("both",))
    check("major", ())
    check("both", ())
    check("peer", (), minimum=3)
    check("peer", ("minor",), partial=True)


def compare(root, binary):
    verify(root)
    rows, expected = cases()
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PEER_PROBE],
        cwd=root, input=json.dumps({"cases": rows}).encode(), capture_output=True,
        check=True, timeout=300, env={"PATH": os.environ["PATH"],
                                    "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    observed = load(proc.stdout)
    require(observed["preset"] == EXPLICIT)
    results = observed["results"]
    require(set(results) == {row["name"] for row in rows})
    reference = Counter()
    for row in rows:
        choices = results[row["name"]]
        auto = choices["auto"]
        require(choices["default"] == choices["preset"] == choices["explicit"] == auto
                and auto["strategy"] == "widen")
        require(auto["current"] in row["releases"])
        for update in auto["updates"]:
            require(update["lockOnly"] is False and update["candidate"] in row["releases"])
            reference[row["name"], row["requirement"], update["requirement"]] += 1
    require(expected == reference)

    converted = subprocess.run([binary, "migrate", "--npm-auto"], input=b"{}", env={},
                               capture_output=True, timeout=15, check=True)
    migrated = load(converted.stdout)
    require(not converted.stderr and migrated == {"npm": {"rangeStrategy": "auto"}})
    configs = ({"rangeStrategy": "auto"}, migrated, PRESET, EXPLICIT)
    for config in configs:
        manifest = {"peerDependencies": {row["name"]: row["requirement"] for row in rows}}
        payload = {"files": {"package.json": json.dumps(manifest)}, "config": json.dumps(config),
                   "releases": {"npm:" + row["name"]: row["releases"] for row in rows}}
        plan = invoke(binary, ["plan"], payload)
        groups, warnings = normalize(plan, reference=False)
        require(not warnings and plan["dependencies"] == len(rows))
        actual = Counter()
        for (_, updates), count in groups.items():
            require(count == 1)
            for manager, datasource, name, current, file, target in updates:
                require((manager, datasource, file) == ("npm", "npm", "package.json"))
                actual[name, current, target] += 1
        require(reference == actual)
        workspace(binary, config, reference)
    return dict(revision=REVISION, cases=len(CASES), replays=len(rows) - len(CASES),
                updates=reference.total(), configurations=len(configs),
                workspace_plans=6 * len(configs), workspace_patches=4 * len(configs), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError):
        sys.exit("npm peer comparison unavailable or mismatched")
