"""Compare manager schedule precedence on public manifests with pinned Renovate."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from public_corpus import read_files


INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
MANAGERS = {
    "npm": dict(project="pi-speed-mode", file="package.json", datasource="npm",
                name="oxfmt", current="0.81.0", target="0.81.1"),
    "cargo": dict(project="lunox", file="Cargo.toml", datasource="crate",
                  name="rustix", current="1.1.7", target="1.1.8"),
}
MONDAY = 1704067200
MONDAY_INSTANTS = [MONDAY + delta for delta in (
    -1, 0, 3599, 3600, 7199, 7200, 10799, 10800, 14399, 14400,
    32399, 32400, 35999, 36000, -32401, -32400, -28801, -28800,
)]
NEW_YORK_SPRING = 1710054000  # 2024-03-10 07:00 UTC
NEW_YORK_FALL = 1730613600  # 2024-11-03 06:00 UTC
DST_INSTANTS = [
    *(NEW_YORK_SPRING + delta for delta in (-14400, -1, 0, 3599, 3600)),
    *(NEW_YORK_FALL + delta for delta in (-3601, -3600, -1, 0, 3599, 3600)),
]
INSTANTS = MONDAY_INSTANTS + DST_INSTANTS
ROOT = "* 0 * * MON"
MANAGER = "* 1 * * MON"
KIND = "* 2 * * MON"
RULE = "* 3 * * MON"
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {massageConfig} from './lib/config/massage.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {extractPackageFile} from './lib/modules/manager/cargo/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {hasValidSchedule,isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';

GlobalConfig.set({localDir:process.env.HOME});
const {files,managers,policies,instants}=JSON.parse(readFileSync(0,'utf8'));
const deps={};
for (const [manager,identity] of Object.entries(managers)) {
  const {file,name,datasource,current}=identity;
  const body=files[file];
  const matches=(manager==='npm'?extractPackageJson(JSON.parse(body),file):
    await extractPackageFile(body,file)).deps.filter(dep=>dep.depName===name);
  if(matches.length!==1) throw Error('unexpected declaration count');
  const [found]=matches;
  normalizeDepNames(found);
  if(found.skipReason||found.datasource!==datasource||found.currentValue!==current||
     found.packageName!==name) throw Error('unexpected declaration identity');
  deps[manager]={...found,manager,packageFile:file};
}
mock.timers.enable({apis:['Date'],now:0});
const scenarios=[];
for (const policy of policies) {
  const defaultConfig=mergeChildConfig(getConfig(),massageConfig(policy));
  const resolved={};
  for (const [manager,dep] of Object.entries(deps)) {
    const config=getManagerConfig(defaultConfig,manager);
    resolved[manager]=await resolveUpdateTypeConfig({...config,...dep},'patch');
    if(!hasValidSchedule(resolved[manager].schedule)[0]) throw Error('unexpected invalid window');
  }
  const windows=[];
  for (const now of instants) {
    mock.timers.setTime(now*1000);
    const groups=[];
    for (const [manager,config] of Object.entries(resolved)) {
      if(!config.enabled||!isScheduledNow(config)) continue;
      const {depName:name,datasource,currentValue:current,packageFile:file,groupName}=config;
      groups.push({name:groupName,updates:[{dep:{manager,datasource,name,current,file},
                                           next:managers[manager].target}]});
    }
    windows.push(groups);
  }
  scenarios.push(windows);
}
console.log(JSON.stringify({scenarios}));
"""


def policies():
    base_rules = [dict(matchPackageNames=["*"], enabled=False)]
    for manager, row in MANAGERS.items():
        base_rules.append(dict(matchManagers=[manager], matchPackageNames=[row["name"]],
                               groupName=manager, enabled=True))
    base = dict(timezone="UTC", schedule=ROOT, groupSingleUpdates=True, packageRules=base_rules)
    yield base
    yield dict(base, npm=dict(schedule=MANAGER))
    for clear in ([], None, "at any time"):
        yield dict(base, npm=dict(schedule=clear))
    yield dict(base, npm=dict(schedule=MANAGER), patch=dict(schedule=[KIND]))
    override = dict(matchManagers=["npm"], matchUpdateTypes=["patch"], schedule=[RULE])
    yield dict(base, npm=dict(schedule=MANAGER), patch=dict(schedule=[KIND]),
               packageRules=[*base_rules, override])
    yield dict(base, npm=dict(schedule=[MANAGER]), cargo=dict(schedule=[RULE]))
    tokyo = dict(timezone="Asia/Tokyo")
    morning = "* 9 * * MON"
    yield dict(base, schedule=morning, npm=tokyo)
    yield dict(base, npm=dict(tokyo, schedule=morning))
    yield dict(base, npm=tokyo, patch=dict(schedule=[morning]))
    yield dict(base, npm=tokyo, packageRules=[*base_rules, dict(override, schedule=[morning])])
    yield dict(base, npm=tokyo)
    # npm interprets the inherited window in New York. Cargo still uses UTC.
    for hour in (1, 2, 3):
        yield dict(base, schedule=f"* {hour} * * SUN", npm=dict(timezone="America/New_York"))


def public_files(public):
    inventory = load(INVENTORY.read_bytes())
    result = {}
    for row in MANAGERS.values():
        project, file = row["project"], row["file"]
        result.update(read_files(public / project, {file: inventory[project]["files"][file]}))
    return result


def capture(root, files, configs):
    verify(root)
    with TemporaryDirectory() as scratch:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE],
            cwd=root, input=json.dumps(dict(files=files, managers=MANAGERS, policies=configs,
                                            instants=INSTANTS)).encode(),
            capture_output=True, check=True, timeout=120,
            env={"PATH": os.environ["PATH"], "HOME": scratch, "LOG_LEVEL": "fatal",
                 "RENOVATE_X_IGNORE_RE2": "true"},
        )
    report = load(result.stdout)
    require(set(report) == {"scenarios"} and isinstance(report["scenarios"], list))
    return report["scenarios"]


def replay(binary, files, configs, reference):
    releases = {
        f"{dep['datasource']}:{dep['name']}": [dep["target"]] for dep in MANAGERS.values()
    }
    for config, results in zip(configs, reference, strict=True):
        for now, groups in zip(INSTANTS, results, strict=True):
            snapshot = dict(files=files, config=json.dumps(config), releases=releases,
                            time=dict(now=now, published={}))
            proc = subprocess.run(
                [binary, "plan"], input=json.dumps(snapshot).encode(), env={},
                capture_output=True, check=True, timeout=15,
            )
            require(not proc.stderr)
            expected = dict(schema=1, groups=groups, warnings=[])
            require(normalize(load(proc.stdout), reference=False, require_checked_files=True)
                    == normalize(expected, reference=True))
    require(len(configs) == len(reference) == 16)
    return dict(revision=REVISION, profiles=len(configs),
                decisions=len(configs) * len(INSTANTS) * len(MANAGERS), different=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate checkout")
    parser.add_argument("public", type=Path, help="staged public corpus")
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        files = public_files(args.public)
        configs = list(policies())
        reference = capture(args.root, files, configs)
        print(json.dumps(replay(args.binary.resolve(strict=True), files, configs, reference)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Manager schedule comparison failed or unavailable")


if __name__ == "__main__":
    main()
