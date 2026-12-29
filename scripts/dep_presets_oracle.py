"""Replay development and peer exclusions using the pinned npm section fixture."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, normalize, require
from dep_types_oracle import DIGEST, PROBE, SNAPSHOT
from groups_oracle import verify

DEV = ":disableDevDependencies"
PEER = ":disablePeerDependencies"
RULES = {
    DEV: dict(matchDepTypes=["devDependencies", "dev-dependencies", "dev"], enabled=False),
    PEER: dict(matchDepTypes=["peerDependencies"], enabled=False),
}
LABELS = {
    "{{depName}} {{packageName}}": "test-alias test-kit",
    "{{uppercase depName}} {{depNameSanitized}} {{packageName}}": "TEST-ALIAS test-alias test-kit",
    "{{replace 'test-' '' depName}} {{replace '-' ' ' depNameSanitized}} {{packageName}}":
        "alias test alias test-kit",
}


def variants():
    development = {"test-kit", "api-tools"}
    peer = {"web-peer", "api-peer"}
    yield dict(extends=[DEV], groupName="selected"), development
    yield dict(extends=[PEER], groupName="selected"), peer
    yield dict(extends=[DEV, PEER], groupName="selected"), development | peer
    for selector, enabled in [
        (dict(matchPackageNames=["test-kit"]), True),
        (dict(matchDepNames=["test-alias"]), True),
        (dict(matchDepNames=["test-kit"]), False),
        (dict(matchPackageNames=["test-alias"]), False),
        (dict(matchDepNames=["test-alias"], matchPackageNames=["test-kit"],
              matchDepTypes=["devDependencies"]), True),
    ]:
        disabled = development | peer
        if enabled:
            disabled.remove("test-kit")
        yield dict(extends=[PEER, DEV], groupName="selected",
                   packageRules=[dict(enabled=True, **selector)]), disabled
    for template in LABELS:
        rule = dict(enabled=True, matchDepNames=["test-alias"], matchPackageNames=["test-kit"],
                    matchDepTypes=["devDependencies"], groupName=template)
        yield dict(extends=[DEV, PEER], groupName="selected", groupSingleUpdates=True,
                   packageRules=[rule]), (development | peer) - {"test-kit"}


def compare(root, binary):
    verify(root)
    data = SNAPSHOT.read_bytes()
    require(hashlib.sha256(data).hexdigest() == DIGEST)
    cases = list(variants())
    # Share the exact extraction, alias normalization and branch grouping path.
    common, marker, _ = PROBE.partition("const primary=")
    require(marker)
    probe = common + """
import { resolveConfigPresets } from './lib/config/presets/index.ts';
for (const options of """ + json.dumps([options for options, _ in cases]) + """) {
  const {config} = await resolveConfigPresets(options);
  console.log(JSON.stringify({rules:config.packageRules,...await observe(config)}));
}
"""
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", probe],
        cwd=root, input=data, capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
    updates = 0
    for (options, disabled), line in zip(cases, proc.stdout.splitlines(), strict=True):
        report = load(line)
        expected_rules = [RULES[name] for name in options["extends"]] + options.get("packageRules", [])
        require(report["rules"] == expected_rules)
        snapshot = load(data)
        rows = report["types"]
        require(len(rows) == len(snapshot["releases"]) == 10)
        require({"npm:" + row["packageName"] for row in rows} == set(snapshot["releases"]))
        require([(r["depName"], r["depType"]) for r in rows if r["packageName"] == "test-kit"]
                == [("test-alias", "devDependencies")])
        require(all(row["enabled"] is (row["packageName"] not in disabled) for row in rows))
        groups, warnings = normalize(dict(schema=1, **report), reference=True)
        selected = {row["packageName"] for row in rows} - disabled
        expected = {"selected": selected.copy()}
        if options.get("groupSingleUpdates"):
            expected["selected"].remove("test-kit")
            expected[LABELS[options["packageRules"][0]["groupName"]]] = {"test-kit"}
        require(not warnings and groups.total() == len(expected))
        require({label: {row[2] for row in members} for label, members in groups} == expected)
        require(sum(len(members) for _, members in groups) == len(selected))
        # Missing release metadata for a disabled package must never block
        # enabled members of the same group.
        for package in disabled:
            del snapshot["releases"]["npm:" + package]
        snapshot["config"] = json.dumps(options)
        local = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(), env={},
                               capture_output=True, check=True, timeout=30)
        planned = load(local.stdout)
        require(not local.stderr and planned["dependencies"] == len(rows))
        require(normalize(planned, reference=False) == (groups, warnings))
        if options.get("groupSingleUpdates"):
            require(all(g["display_group_name"] == g["name"] for g in planned["groups"]))
        updates += len(selected)
    return dict(revision=REVISION, cases=len(cases), updates=updates, differences=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Dependency preset comparison failed\n")
