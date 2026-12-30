#!/usr/bin/env python3
"""Compare npm patch and major partitions for group resets, type templates and preset exclusions with pinned Renovate.

Only the synthetic cases below reach Node. The comparison checks assignments,
not branch names or presentation labels. A literal space is a positive control
because Renovate tests groupName before slug generation or template rendering.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify

NAMES = ("a", "b", "c", "d")
MANIFEST = {"dependencies": dict.fromkeys(NAMES, "1.0.0")}
MIXED = {"dependencies": dict.fromkeys(NAMES[:2], "1.0.0"),
         "devDependencies": dict.fromkeys(NAMES[2:], "1.0.0")}

PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';

const {configs}=JSON.parse(readFileSync(0,'utf8'));
const partitions=[];
for (const {policy,manifest,target} of configs) {
  const options=(await resolveConfigPresets(policy)).config;
  // The omission cases supply no clock. Neither scope can retain a schedule.
  if (options.schedule?.length || options.packageRules?.some(rule=>rule.schedule?.length)) {
    throw Error('Unexpected inherited schedule');
  }
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},options);
  const packageFile='package.json';
  const extracted=extractPackageJson(manifest,packageFile);
  const isMajor=target==='2.0.0';
  for (const dep of extracted.deps) {
    normalizeDepNames(dep);
    if(dep.currentValue!=='1.0.0' || dep.datasource!=='npm') throw Error();
    dep.updates=[{newValue:target,newVersion:target,newMajor:isMajor?2:1,updateType:isMajor?'major':'patch'}];
  }
  const result=await branchifyUpgrades(config,{npm:[{...extracted,packageFile}]});
  if(result.errors.length || result.warnings.length) throw Error();
  partitions.push(result.branches.map(branch=>branch.upgrades.map(u=>{
    if(u.manager!=='npm'||u.packageFile!==packageFile||u.newValue!==target) throw Error();
    return u.depName;
  })));
}
console.log(JSON.stringify({partitions}));
"""


class ComparisonError(ValueError):
    """Phase 1 checks pinned Renovate. Phase 2 checks the native planner."""

    def __init__(self, phase, case, reason):
        self.phase = phase
        self.case = case
        super().__init__(f"case {case}: {reason}")


def cases():
    for value in (None, "", " "):
        rule = {"matchPackageNames": ["a", "b"], "groupName": value}
        inherited = {"groupName": "weekly", "packageRules": [rule]}
        patch = {"groupName": "weekly", "patch": {"groupName": value}}
        entire = ["abcd"] if value else ["a", "b", "c", "d"]
        partial = ["ab", "cd"] if value else ["a", "b", "cd"]
        yield {"groupName": value}, entire
        yield patch, entire
        yield {**patch, "groupSlug": "slug"}, entire
        yield inherited, partial
        yield {**inherited, "groupSlug": "slug"}, partial
        yield {"extends": ["group:allNonMajor"], "packageRules": [rule]}, partial
        restore = {"matchPackageNames": ["b"], "groupName": "other"}
        yield {**inherited, "packageRules": [rule, restore]}, ["a", "b", "cd"]


def type_cases():
    for slot in ("{{depType}}", "{{{depType}}}", "{{lowercase depType}}", "{{uppercase depType}}"):
        yield {"groupName": "Type " + slot}, ["ab", "cd"]
    yield {"groupName": "all", "groupSlug": "type-{{lowercase depType}}"}, ["ab", "cd"]
    rule = {"matchPackageNames": ["a", "b", "c"], "groupName": "Type {{depType}}"}
    yield {"groupName": "all", "packageRules": [rule]}, ["ab", "c", "d"]
    yield {"patch": {"groupName": "Type {{depType}}"}}, ["ab", "cd"]


def exclusion_cases():
    separate = ["a", "b", "c", "d"]
    yield {"extends": ["group:all"], "ignorePresets": ["group:all"]}, separate
    yield {"extends": ["group:all"], "ignorePresets": ["group:ALL"]}, ["abcd"]
    yield {"extends": ["group:allNonMajor"], "ignorePresets": ["group:allNonMajor"]}, separate
    yield {"extends": ["group:allNonMajor", "schedule:weekly"],
           "ignorePresets": ["schedule:earlyMondays"]}, ["abcd"]
    rule = {"extends": ["schedule:weekly"], "matchPackageNames": ["a", "b"], "groupName": "tools"}
    yield {"packageRules": [rule], "ignorePresets": ["schedule:weekly"]}, ["ab", "c", "d"]
    yield {"packageRules": [{**rule, "ignorePresets": ["schedule:earlyMondays"]}]}, ["ab", "c", "d"]


def slug_cases():
    # A fresh title resets the inherited slug even if the title is unchanged.
    for preset, title, slug in [
        ("group:all", "all dependencies", "all"),
        ("group:allNonMajor", "all non-major dependencies", "all-minor-patch"),
    ]:
        for change, expected in [
            ({"groupSlug": slug}, ["abcd"]),
            ({"groupName": title}, ["ab", "cd"]),
            ({"groupSlug": slug, "groupName": title}, ["abcd"]),
            ({"groupSlug": "other"}, ["ab", "cd"]),
        ]:
            rule = {"matchPackageNames": ["a", "b"], **change}
            yield {"extends": [preset], "packageRules": [rule]}, expected


def major_slug_cases():
    # A slug alone has no effect where the preset supplies no group name.
    for preset, slug, same_slug, other_slug in (
        ("group:all", "all", ["abcd"], ["ab", "cd"]),
        ("group:allNonMajor", "all-minor-patch", ["a", "b", "c", "d"], ["a", "b", "c", "d"]),
    ):
        for override, expected in ((slug, same_slug), ("other", other_slug)):
            rule = {"matchPackageNames": ["a", "b"], "groupSlug": override}
            yield {"extends": [preset], "packageRules": [rule]}, expected


def partition(groups):
    require(all(isinstance(group, list) and group for group in groups))
    require(sorted(name for group in groups for name in group) == list(NAMES))
    return sorted("".join(sorted(group)) for group in groups)


def native(binary, config, manifest, target):
    payload = {"config": json.dumps(config), "files": {"package.json": json.dumps(manifest)},
               "releases": {"npm:" + name: [target] for name in NAMES}}
    result = subprocess.run([binary, "plan"], input=json.dumps(payload).encode(),
                            env={}, capture_output=True, timeout=30, check=True)
    report = load(result.stdout)
    groups, warnings = normalize(report, reference=False)
    require(not result.stderr and not warnings and report["dependencies"] == len(NAMES))
    rows = []
    for label, updates in groups.elements():
        require(label)
        names = []
        for manager, datasource, name, current, file, next_version in updates:
            require((manager, datasource, current, file, next_version) ==
                    ("npm", "npm", "1.0.0", "package.json", target))
            names.append(name)
        rows.append(names)
    return partition(rows)


def compare(root, binary):
    verify(root)
    matrix = [(policy, expected, MANIFEST) for policy, expected in cases()]
    require(len(matrix) == 21)
    matrix.extend((policy, expected, MIXED) for policy, expected in type_cases())
    require(len(matrix) == 28)
    matrix.extend((policy, expected, MANIFEST) for policy, expected in exclusion_cases())
    require(len(matrix) == 34)
    matrix.extend((policy, expected, MANIFEST) for policy, expected in slug_cases())
    require(len(matrix) == 42)
    matrix = [(policy, expected, manifest, "1.0.1") for policy, expected, manifest in matrix]
    matrix.extend((policy, expected, MANIFEST, "2.0.0") for policy, expected in major_slug_cases())
    require(len(matrix) == 46)
    configs = [dict(policy={"groupSingleUpdates": True, **policy}, manifest=manifest, target=target)
               for policy, _, manifest, target in matrix]
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
                       "LOG_LEVEL": "fatal"},
        input=json.dumps(dict(configs=configs)).encode(),
        capture_output=True, timeout=300, check=True,
    )
    observed = load(result.stdout)["partitions"]
    for case, (config, (_, expected, manifest, target), groups) in enumerate(
        zip(configs, matrix, observed, strict=True), start=1
    ):
        try:
            reference = partition(groups)
        except (TypeError, ValueError):
            raise ComparisonError(1, case, "invalid pinned Renovate partition") from None
        if reference != expected:
            raise ComparisonError(1, case, "pinned Renovate partition differs from fixture")
        try:
            actual = native(binary, config["policy"], manifest, target)
        except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError):
            raise ComparisonError(2, case, "native plan failed or returned invalid output") from None
        if actual != expected:
            raise ComparisonError(2, case, "native partition differs from pinned Renovate")
    return dict(revision=REVISION, cases=len(matrix), updates=len(matrix)*len(NAMES), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root.resolve(strict=True), args.binary.resolve(strict=True))))
    except ComparisonError as error:
        print(f"empty_groups_oracle.py: phase {error.phase} case {error.case}")
        sys.exit(f"Empty group comparison failed ({error})")
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError):
        sys.exit("Empty group comparison failed")
