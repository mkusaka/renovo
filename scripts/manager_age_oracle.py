"""Compare manager release-age precedence using pinned public manifests."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from manager_schedule_oracle import MANAGERS, MONDAY, public_files


ELAPSED = (None, 0, 19, 20, 29, 30, 34, 35, 44, 45, 52, 53, 94, 95, 99, 100)
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {extractPackageFile} from './lib/modules/manager/cargo/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';

GlobalConfig.set({localDir:process.env.HOME});
const {files,managers,policies,now,elapsed}=JSON.parse(readFileSync(0,'utf8'));
const deps={};
for (const [manager,identity] of Object.entries(managers)) {
  const {file,name,datasource,current}=identity;
  const body=files[file];
  const extracted=manager==='npm'?extractPackageJson(JSON.parse(body),file):
    await extractPackageFile(body,file);
  const selected=extracted.deps.filter(dep=>dep.depName===name);
  if(selected.length!==1) throw Error('unexpected declaration count');
  const [found]=selected;
  normalizeDepNames(found);
  if(found.skipReason||found.datasource!==datasource||found.currentValue!==current||
     found.packageName!==name) throw Error('unexpected declaration identity');
  deps[manager]={...found,manager,packageFile:file};
}
mock.timers.enable({apis:['Date'],now:now*1000});
const scenarios=[];
for (const policy of policies) {
  const merged=mergeChildConfig(getConfig(),policy);
  const resolved=[];
  for (const [manager,dep] of Object.entries(deps)) {
    const config=getManagerConfig(merged,manager);
    const p=await resolveUpdateTypeConfig({...config,...dep},'patch');
    if(!p.enabled||!p.groupName) throw Error('unexpected resolved policy');
    resolved.push(p);
  }
  const windows=[];
  for (const seconds of elapsed) {
    const date=seconds===null?undefined:new Date((now-seconds)*1000).toISOString();
    const groups=[], missing=[];
    for (const p of resolved) {
      const {isPending,hasTimestamp}=checkMinimumReleaseAge(p,date);
      const {manager,datasource,depName:name,currentValue:current,packageFile:file}=p;
      if (isPending) {
        if (!hasTimestamp) missing.push(datasource+':'+name);
        continue;
      }
      groups.push({name:p.groupName,updates:[{dep:{manager,datasource,name,current,file},
                                             next:managers[manager].target}]});
    }
    windows.push({groups,missing});
  }
  scenarios.push(windows);
}
console.log(JSON.stringify({scenarios}));
"""


def policies():
    rules = [dict(matchPackageNames=["*"], enabled=False)]
    for manager, dep in MANAGERS.items():
        rules.append(dict(matchManagers=[manager], matchPackageNames=[dep["name"]],
                          groupName=manager, enabled=True))
    base = dict(groupSingleUpdates=True, minimumReleaseAge="90 seconds",
                minimumReleaseAgeBuffer="10 seconds", packageRules=rules)
    npm = dict(minimumReleaseAge="30 seconds", minimumReleaseAgeBuffer=None)
    patch = dict(minimumReleaseAgeBuffer="5 seconds")
    yield base
    yield dict(base, npm=npm)
    yield dict(base, npm=npm, patch=patch)
    yield dict(base, npm=npm, patch=patch, packageRules=[
        *rules, dict(matchManagers=["npm"], matchUpdateTypes=["patch"], minimumReleaseAge="15 seconds"),
    ])
    yield dict(base, npm=dict(minimumReleaseAge=None, minimumReleaseAgeBuffer="2 hours"))
    yield dict(base, cargo=dict(minimumReleaseAge="45 seconds", minimumReleaseAgeBuffer="8 seconds"))


def capture(root, files, configs):
    verify(root)
    with TemporaryDirectory() as scratch:
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE],
            cwd=root, input=json.dumps(dict(files=files, managers=MANAGERS, policies=configs,
                                            now=MONDAY, elapsed=ELAPSED)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": scratch, "LOG_LEVEL": "fatal",
                 "RENOVATE_X_IGNORE_RE2": "true"},
            capture_output=True, check=True, timeout=120,
        )
    result = load(proc.stdout)
    require(set(result) == {"scenarios"} and isinstance(result["scenarios"], list))
    return result["scenarios"]


def replay(binary, files, configs, reference):
    targets = {f"{dep['datasource']}:{dep['name']}": dep["target"] for dep in MANAGERS.values()}
    for config, rows in zip(configs, reference, strict=True):
        for elapsed, expected in zip(ELAPSED, rows, strict=True):
            if elapsed is None:
                dates = {}
            else:
                dates = {key: {target: MONDAY - elapsed} for key, target in targets.items()}
            snapshot = dict(files=files, config=json.dumps(config),
                            releases={key: [version] for key, version in targets.items()},
                            time=dict(now=MONDAY, published=dates))
            result = subprocess.run(
                [binary, "plan"], input=json.dumps(snapshot).encode(), env={},
                capture_output=True, check=True, timeout=15,
            )
            require(not result.stderr)
            # The pinned check identifies affected candidates; Renovo reports
            # missing timestamp warnings as plan diagnostics.
            expected_report = dict(schema=1, groups=expected["groups"], warnings=[
                f"{key}: missing release timestamp" for key in expected["missing"]
            ])
            actual = normalize(load(result.stdout), reference=False, require_checked_files=True)
            require(actual == normalize(expected_report, reference=True))
    require(len(configs) == len(reference) == 6)
    return dict(revision=REVISION, profiles=len(configs),
                decisions=len(configs) * len(ELAPSED) * len(MANAGERS), different=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate checkout")
    parser.add_argument("public", type=Path, help="staged public corpus")
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    try:
        files = public_files(args.public)
        configs = list(policies())
        reference = capture(args.root, files, configs)
        print(json.dumps(replay(args.binary.resolve(strict=True), files, configs, reference)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Manager release-age comparison failed or unavailable")


if __name__ == "__main__":
    main()
