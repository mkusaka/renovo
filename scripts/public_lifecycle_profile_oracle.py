"""Compare raw pinned public policies as read-only lifecycle merge profiles."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import ESLINT, PI, ROOT, equal
from compare import REVISION, load, require
from group_merge_oracle import BASE, HEAD, invoke
from groups_oracle import verify
from public_corpus import read_files

# Exact declarations from immutable manifests; proposed releases are
# synthetic. No availability, lock resolution or actual SCM operation.
FIXTURES = {
    ESLINT: dict(group="all non-major dependencies",
                 proposals={"compare-versions": ["^3.6.0", "3.6.1"], "tslib": ["^2.2.0", "2.2.1"]},
                 expected=(False, True)),
    PI: dict(group="npm non-major development dependencies",
             proposals={"oxfmt": ["0.81.0", "0.81.1"], "oxlint": ["1.96.0", "1.96.1"]},
             expected=(True, False)),
}

PROBE = r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import npmVersioning from './lib/modules/versioning/npm/index.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const rows=[];
for (const item of JSON.parse(readFileSync(0,'utf8'))) {
  const original=json5.parse(item.raw);
  const {config:resolved}=await resolveConfigPresets(original);
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
  const file=extractPackageJson(JSON.parse(item.manifest),'package.json');
  let selected=0;
  for(const dep of file.deps) {
    normalizeDepNames(dep);
    dep.updates=[];
    if (dep.datasource!=='npm' || !Object.hasOwn(item.proposals,dep.packageName)) continue;
    const [current,target]=item.proposals[dep.packageName];
    if(dep.currentValue!==current || dep.skipReason || !['dependencies','devDependencies'].includes(dep.depType))
      throw Error('ineligible declaration');
    const prefix=current.match(/^[~^]/)?.[0]||'';
    dep.currentVersion=current.slice(prefix.length);
    const kind=classifyRelease(npmVersioning,dep.currentVersion,target);
    if(kind!=='patch') throw Error('unexpected candidate classification');
    const [newMajor,newMinor]=target.split('.').map(Number);
    dep.updates.push({newValue:prefix+target,newVersion:target,newMajor,newMinor,updateType:kind});
    selected++;
  }
  if(selected!==Object.keys(item.proposals).length) throw Error('ambiguous declaration');
  const outcome=await branchifyUpgrades(config,{npm:[{...file,packageFile:"package.json"}]});
  if(outcome.errors.length || outcome.warnings.length) throw Error('reference diagnostic');
  const ordinary=outcome.branches.filter(b=>b.groupName===item.group);
  const others=outcome.branches.filter(b=>b.groupName!==item.group);
  if(ordinary.length!==1 || others.length!==1 || others[0].upgrades.length!==1 ||
     !others[0].upgrades.every(u=>u.updateType==='lockFileMaintenance')) throw Error('unexpected grouping');
  const [branch]=ordinary;
  rows.push({original,group:branch.groupName,automerge:branch.automerge,
    platform_automerge:branch.platformAutomerge,automerge_type:branch.automergeType,
    members:branch.upgrades.map(u=>({name:u.packageName,current:u.currentValue,next:u.newValue,
      automerge:u.automerge,platform_automerge:u.platformAutomerge,automerge_type:u.automergeType}))
  });
}
console.log(JSON.stringify({rows}));
"""


def source_rows(root, cases):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(cases).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    return load(proc.stdout)["rows"]


def read_cases(public):
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    cases = []
    for project, fixture in FIXTURES.items():
        files = read_files(public / project, inventory[project]["files"])
        cases.append(dict(project=project, group=fixture["group"], proposals=fixture["proposals"],
                          raw=files["renovate.json5"], manifest=files["package.json"]))
    return cases


def validate(case, row):
    fixture = FIXTURES[case["project"]]
    expected_auto, expected_platform = fixture["expected"]
    equal(row["group"], fixture["group"])
    equal(len(row["members"]), len(fixture["proposals"]))
    equal([row["automerge"], row["platform_automerge"], row["automerge_type"]],
          [expected_auto, expected_platform, "pr"])
    names = set()
    updates = []
    for member in row["members"]:
        name = member["name"]
        require(name not in names and name in fixture["proposals"])
        names.add(name)
        current, target = fixture["proposals"][name]
        prefix = current[0] if current.startswith(("^", "~")) else ""
        equal([member["current"], member["next"]], [current, prefix + target])
        equal([member["automerge"], member["platform_automerge"], member["automerge_type"]],
              [expected_auto, expected_platform, "pr"])
        dep = dict(file="package.json", manager="npm", datasource="npm", name=name, current=current)
        updates.append(dict(dep=dep, next=member["next"]))
    require(names == set(fixture["proposals"]))
    return dict(name=fixture["group"], updates=updates)


def digest(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def build_snapshot(case, group, config, trusted):
    return dict(
        base=BASE, complete=True, desired=[group],
        open=[dict(number=8, group=group, head=HEAD, bot_owned=True, manually_edited=False)],
        policy=dict(automerge=trusted),
        checks=[dict(number=8, head=HEAD, base=BASE, behind=False, required_checks_passed=True,
                     reviews_satisfied=True, mergeable=True, draft=False)],
        repository_merge_profile=dict(base=BASE, config=config, manifest=case["manifest"],
                                      config_sha256=digest(config), manifest_sha256=digest(case["manifest"])),
    )


def expected_report(case, group, trusted):
    automerge, platform = FIXTURES[case["project"]]["expected"]
    if not automerge:
        status, mode = "member_opt_out", None
    else:
        status = "requested" if trusted else "disabled_by_trusted_policy"
        mode = "platform_native_pr" if platform else "renovo_managed_pr"
    action = "automerge" if status == "requested" else "unchanged"
    return dict(expected_base=BASE, dashboard_update=None, decisions=[
        dict(group=group["name"], number=8, expected_head=HEAD, action=action,
             merge_intent=dict(status=status, mode=mode))])


def compare_one(binary, case, row):
    group = validate(case, row)
    proc = subprocess.run([binary, "migrate"], input=case["raw"].encode(), env={}, capture_output=True,
                          timeout=15, check=True)
    require(not proc.stderr)
    equal(load(proc.stdout), row["original"])
    canonical = proc.stdout.decode()
    for config in (case["raw"], canonical):
        for trusted in (True, False):
            snapshot = build_snapshot(case, group, config, trusted)
            equal(invoke(binary, "lifecycle", snapshot), expected_report(case, group, trusted))
    return len(row["members"])


def compare(root, binary, public):
    cases = read_cases(public)
    rows = source_rows(root, cases)
    members = sum(compare_one(binary, case, row) for case, row in zip(cases, rows, strict=True))
    return dict(revision=REVISION, projects=len(cases), grouped_members=members,
                lifecycle_comparisons=len(cases) * 4, different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--public", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True), args.public), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Public merge profile comparison failed or unavailable")
