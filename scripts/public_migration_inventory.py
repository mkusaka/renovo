"""Inventory migration decisions for all digest-pinned public staging inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from best_practices_oracle import check_migration
from compare import load, require
from groups_oracle import verify
from public_corpus import read_files
from stage_public import inventory, plan


POLICIES = {"renovate.json", "renovate.json5", "renovate.jsonc", ".renovaterc",
            ".renovaterc.json", ".renovaterc.json5", ".renovaterc.jsonc"}
EXPECTED = {
    "eslint-plugin-with-tsc-error": ((5, 0, 1, 0),
                                   ["best_practices", "commit_body", "dashboard", "post_update", "pr_limits"]),
    "pi-speed-mode": ((2, 8, 1, 0), ["automerge", "best_practices"]),
}
COUNTERS = ("unsupported_root_keys", "unsupported_rule_keys", "unresolved_extends", "malformed_config")
PROBE = """
import {readFileSync} from 'node:fs';
import json5 from 'json5';
const sources=JSON.parse(readFileSync(0,'utf8'));
console.log(JSON.stringify(Object.fromEntries(Object.entries(sources).map(
  ([name,source])=>[name,json5.parse(source)]))));
"""


def staged_inputs(stage):
    groups = {}
    for relative, (_, digest) in plan(inventory("refs")).items():
        folder, project, *path = relative.parts
        groups.setdefault((folder, project), {})["/".join(path)] = digest
    return {key: read_files(stage.joinpath(*key), files) for key, files in groups.items()}


def invoke(binary, config, *args):
    process = subprocess.run([binary, *args], input=config.encode(), env={},
                             capture_output=True, check=True, timeout=15)
    require(not process.stderr)
    return load(process.stdout)


def validate_reports(name, inspection, best):
    counts, holds = EXPECTED[name]
    require(set(inspection) == set(COUNTERS))
    require(all(type(inspection[key]) is int for key in COUNTERS))
    require(tuple(inspection[key] for key in COUNTERS) == counts)
    require(type(best["schema"]) is int and best["schema"] == 1)
    require(best["full_config_supported"] is False and best["holds"] == holds)


def run(stage, root, binary):
    snapshots = staged_inputs(stage)
    policy_sources = {}
    for (corpus, name), files in snapshots.items():
        policies = [body for path, body in files.items() if Path(path).name in POLICIES]
        require(len(policies) <= 1)
        if policies:
            require(corpus == "corpus" and name not in policy_sources)
            policy_sources[name] = policies[0]
    require(policy_sources.keys() == EXPECTED.keys())
    verify(root)
    process = subprocess.run(["node", "--permission", "--allow-fs-read=.", "--input-type=module",
                              "-e", PROBE], cwd=root, input=json.dumps(policy_sources).encode(),
                             env={"PATH": os.environ["PATH"]}, capture_output=True, check=True, timeout=15)
    originals = load(process.stdout)
    require(originals.keys() == policy_sources.keys())
    reports = []
    for (corpus, name), files in sorted(snapshots.items()):
        record = dict(corpus=corpus, snapshot=name, checked_files=len(files))
        if corpus != "corpus" or name not in policy_sources:
            record["status"] = "policy_not_staged"
        else:
            raw = policy_sources[name]
            check_migration(binary, dict(project=name, raw=raw), originals[name])
            inspection = invoke(binary, raw, "inspect-config")
            best = invoke(binary, raw, "inspect-best-practices")
            validate_reports(name, inspection, best)
            record.update(status="held", migration="semantically_unchanged", inspection=inspection,
                          holds=best["holds"], full_config_supported=False,
                          read_only=["inspect-config", "inspect-best-practices", "migrate"])
        reports.append(record)
    return dict(checked_snapshots=len(reports), checked_files=sum(row["checked_files"] for row in reports),
                policies_staged=len(policy_sources), supported_unchanged=0,
                unchanged_held=len(policy_sources), inventory=reports)


class ArgumentParser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, "invalid public migration inventory arguments\n")


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path, help="parent of corpus and npm")
    parser.add_argument("--root", type=Path, required=True, help="prepared pinned Renovate checkout")
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        report = run(args.stage, args.root, args.binary.resolve(strict=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "public migration inventory failed\n")
    print(json.dumps(report))


if __name__ == "__main__":
    main()
