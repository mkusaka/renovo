"""Read-only npm policy replay on fixed inputs. No arbitrary config or manifests."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

ROOT = Path(__file__).resolve().parents[1]
CASES = {
    "pi-speed-mode": ("devDependencies", ["oxfmt", "oxlint"]),
    "eslint-plugin-with-tsc-error": ("dependencies", ["compare-versions", "tslib"]),
}
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const results=[];
for(const {policy,manifest,updates} of JSON.parse(readFileSync(0,'utf8'))) {
  const resolved=await resolveConfigPresets(policy);
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved.config);
  const packageFile='package.json';
  const found=extractPackageJson(manifest,packageFile);
  const decisions=[];
  for(const dep of found.deps) {
    normalizeDepNames(dep);
    const index=updates.findIndex(u=>u.name===dep.depName);
    const {next,value}=updates[index];
    const update={newValue:value,newVersion:next,newMajor:Number(next.split('.')[0]),updateType:'patch'};
    dep.updates=[update];
    const p=await applyPackageRules({...config,...dep,...update,manager:'npm',packageFile});
    if(p.enabled===false || dep.datasource!=='npm' || dep.packageName!==dep.depName) throw Error();
    decisions[index]={age:calculateMinimumReleaseAgeMs(p),automerge:p.automerge===true};
  }
  const result=await branchifyUpgrades(config,{npm:[{...found,packageFile}]});
  if(result.errors.length || result.warnings.length) throw Error();
  const groups=result.branches.map(b=>b.upgrades.map(u=>updates.findIndex(
    t=>t.name===u.depName && t.value===u.newValue)).sort());
  results.push({groups,decisions,types:result.branches.map(b=>b.upgrades.map(u=>u.updateType))});
}
console.log(JSON.stringify({results}));
"""


def sample(section, names):
    policy = {"extends": ["config:best-practices"], "minimumReleaseAge": "7 days"}
    if section == "devDependencies":
        policy.update(automerge=True, platformAutomerge=False, packageRules=[{
            "matchManagers": ["npm"], "matchDepTypes": [section],
            "matchUpdateTypes": ["minor", "patch"], "groupName": "Development tools",
            "minimumReleaseAge": "7 days",
        }])
    else:
        policy["extends"] += ["group:allNonMajor", "group:definitelyTyped"]
        policy.update(rangeStrategy="bump", dependencyDashboard=True,
                      postUpdateOptions=["yarnDedupeHighest"])
    prefix = "^" if section == "dependencies" else ""
    return {"renovate.json5": json.dumps(policy), "package.json": json.dumps({
        section: {name: prefix + "1.2.3" for name in names}})}


def prepare(binary, files, section, names):
    proc = subprocess.run([binary, "migrate"], input=files["renovate.json5"].encode(),
                          capture_output=True, check=True, timeout=10, env={})
    policy = load(proc.stdout)
    require(policy["extends"] in (["config:best-practices"],
            ["config:best-practices", "group:allNonMajor", "group:definitelyTyped"]))
    # Only digest-bound fixtures reach this point. Never forward custom regexes.
    policy.pop("customManagers", None)
    manifest = load(files["package.json"])[section]
    selected = {name: manifest[name] for name in names}
    updates = []
    for name, current in selected.items():
        match = re.fullmatch(r"([~^]?)([0-9]+\.[0-9]+\.)([0-9]+)", current)
        require(match)
        nxt = match[2] + str(int(match[3]) + 1)
        updates.append(dict(name=name, next=nxt, value=match[1]+nxt))
    return dict(policy=policy, manifest={section: selected}, updates=updates)


def run(root, binary, public):
    verify(root)
    corpus = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    cases = []
    for project, (section, names) in CASES.items():
        files = (read_files(public / project, corpus[project]["files"]) if public
                 else sample(section, names))
        cases.append(prepare(binary, files, section, names))
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(cases).encode(), capture_output=True, check=True, timeout=180,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    results = load(proc.stdout)["results"]
    require(len(results) == 2)
    for i, result in enumerate(results):
        require(sorted(zip(result["types"], result["groups"], strict=True)) == [
            (["lockFileMaintenance"], [-1]), (["patch", "patch"], [0, 1])])
        require(result["decisions"] == [{"age": [606600000, 261000000][i], "automerge": i == 0}] * 2)
    return {"revision": REVISION, "source": "public" if public else "synthetic",
            "npm_probes": 4, "groups": 2, "age_seconds": [606600, 261000], "maintenance_groups": 2, "automerge_intents": 2}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--public", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(), args.public)))
    except Exception:
        sys.exit("policy reference mismatch or unavailable")
