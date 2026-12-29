"""Check the npm group and age subset of two fixed Renovate policies.

The upstream oracle checks four synthetic patch candidates under the original
policies, including maintenance branches and automerge intents. Only membership
and the strict release-age boundary are compared here. The projection cannot
be loaded from arbitrary configuration or used to publish a branch.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from compare import load, require
import policy_oracle as upstream

NOW = 1_700_000_000


def projection(policy, section):
    # The first rule in security:minimumReleaseAgeNpm overrides the root.
    # Its exceptions for replacements/maintenance do not apply to patches.
    rules = [{"matchDatasources": ["npm"], "minimumReleaseAge": "3 days"}]
    config = {
        "minimumReleaseAge": policy["minimumReleaseAge"],
        "minimumReleaseAgeBuffer": "30 minutes",
        "minimumReleaseAgeBehaviour": "timestamp-required",
        "packageRules": rules,
    }
    if section == "devDependencies":
        require(policy["extends"] == ["config:best-practices"])
        for rule in policy["packageRules"]:
            if rule.get("matchManagers") == ["npm"] or rule.get("matchDatasources") == ["npm"]:
                # Explicitly exclude publication intents from the offline check.
                rules.append({k: v for k, v in rule.items()
                              if k not in ("automerge", "automergeType")})
        groups = [rule["groupName"] for rule in rules if rule.get("matchDepTypes") == [section]]
        require(len(groups) == 1)
        label = groups[0]
    else:
        require(section == "dependencies" and policy["rangeStrategy"] == "bump")
        require(policy["extends"] == [
            "config:best-practices", "group:allNonMajor", "group:definitelyTyped"])
        # Neither selected name is a DefinitelyTyped package.
        config.update(extends=["group:allNonMajor"], rangeStrategy="bump")
        label = "all non-major dependencies"
    return config, label


def exercise(binary, case, section, age):
    config, label = projection(case["policy"], section)
    dependencies = case["manifest"][section]
    updates = case["updates"]
    require(len(dependencies) == len(updates) == 2)
    require(all(not name.startswith("@types/") for name in dependencies))
    snapshot = {
        "files": {"package.json": json.dumps(case["manifest"])},
        "config": json.dumps(config),
        "releases": {"npm:" + u["name"]: [u["next"]] for u in updates},
        "time": {"now": NOW},
    }
    # Compare candidate membership, current values and exact projected floors.
    for delta in (-1, 0, 1, None):
        snapshot["time"]["published"] = {
            "npm:" + u["name"]: {u["next"]: NOW - age - (delta or 0)}
            for i, u in enumerate(updates) if delta is not None or i == 0
        }
        proc = subprocess.run(
            [binary, "plan"], input=json.dumps(snapshot).encode(),
            env={}, capture_output=True, check=True, timeout=15,
        )
        plan = load(proc.stdout)
        require(not proc.stderr and plan["dependencies"] == 2)
        if delta is None:
            # A missing timestamp blocks the whole group in Renovo. This is
            # an extra local gate, outside the pinned oracle's age comparison.
            require(plan["warnings"] == [
                "npm:" + updates[1]["name"] + ": missing release timestamp"])
            require(not plan["groups"])
            continue
        require(not plan["warnings"])
        if delta < 0:
            require(not plan["groups"])
            continue
        require(len(plan["groups"]) == 1)
        group = plan["groups"][0]
        require(group["name"] == label and len(group["jobs"]) == 1)
        job = group["jobs"][0]
        require(job["manager"] == "npm" and job["workspace"] == ".")
        expected = [{
            "dep": {"manager": "npm", "datasource": "npm", "file": "package.json",
                    "name": u["name"], "current": dependencies[u["name"]]},
            "next": u["value"],
        } for u in updates]
        require(sorted(job["updates"], key=lambda u: u["dep"]["name"]) ==
                sorted(expected, key=lambda u: u["dep"]["name"]))


def run(root, binary, public):
    reference = upstream.run(root, binary, public)
    require(reference["groups"] == 2 and reference["npm_probes"] == 4)
    corpus = load((upstream.ROOT / "fixtures/public-corpus.json").read_bytes())
    for (project, (section, names)), age in zip(
        upstream.CASES.items(), reference["age_seconds"], strict=True
    ):
        files = (upstream.read_files(public / project, corpus[project]["files"]) if public
                 else upstream.sample(section, names))
        case = upstream.prepare(binary, files, section, names)
        exercise(binary, case, section, age)
    return {
        "revision": reference["revision"], "source": reference["source"],
        "projected_groups": 2, "projected_patch_candidates": 4,
        "age_seconds": reference["age_seconds"], "buffer_seconds": 1800,
        "boundary_plans": 6, "local_incomplete_group_holds": 2,
        "excluded_maintenance_groups": reference["maintenance_groups"],
        "excluded_automerge_intents": reference["automerge_intents"],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--public", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(), args.public), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("npm policy projection unavailable or mismatched")
