"""Compare pinned public PR limits and synthetic priority-ordered quota selection."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import equal
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
PROJECTS = ("eslint-plugin-with-tsc-error", "pi-speed-mode")
HOUR_START = 1704067200
NOW = HOUR_START + 1800
OBSERVATIONS = (
    (0, ()),
    (9, (HOUR_START - 1, HOUR_START, HOUR_START + 1)),
    (9, (HOUR_START + 1, NOW)),
    (10, (HOUR_START + 1,)),
    (12, (HOUR_START + 1, HOUR_START + 1, NOW)),
)
# Finalized ordinary branch rows isolate sorting from grouping and title rendering.
PRIORITY_BRANCHES = (
    dict(branchName="a-major", prTitle="Update alpha", updateType="major"),
    dict(branchName="m-patch", prTitle="Update middle", updateType="patch"),
    dict(branchName="z-priority", prTitle="Update last", updateType="major", prPriority=5),
)
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {calcLimit,incCountValue,isLimitReached,resetAllLimits,setCount} from './lib/workers/global/limits.ts';
import {getConcurrentPrsCount,getPrHourlyCount} from './lib/workers/repository/process/limits.ts';
import {sortBranches} from './lib/workers/repository/process/sort.ts';

const {sources,observations,now,priority_branches}=JSON.parse(readFileSync(0,'utf8'));
const prefix='renovate/', onboarding=prefix+'configure';
const createdAt=(seconds)=>new Date(seconds*1000).toISOString();
let history=[];
let open=new Set();
GlobalConfig.set({onboardingBranch:onboarding});
platforms.set('local',{
  getPrList:async()=>history,
  getBranchPr:async(branch,base)=>{
    if(base!=='main') throw Error('unexpected base');
    return open.has(branch)?{sourceBranch:branch,state:'open'}:null;
  },
});
setPlatformApi('local');
mock.timers.enable({apis:['Date'],now:now*1000});
const projects={};
for (const [name,raw] of Object.entries(sources)) {
  const {config}=await resolveConfigPresets(json5.parse(raw));
  const policy=mergeChildConfig(getConfig(),config);
  if(policy.branchPrefix!==prefix) throw Error('unexpected branch prefix');
  policy.baseBranch='main';
  const upgrade={depName:'quota-probe',prConcurrentLimit:policy.prConcurrentLimit,
                 prHourlyLimit:policy.prHourlyLimit};
  const upgrades=[upgrade];
  const concurrent_limit=calcLimit(upgrades,'prConcurrentLimit');
  const hourly_limit=calcLimit(upgrades,'prHourlyLimit');
  projects[name]=[];
  for(const [openPrs,events] of observations){
    open=new Set([onboarding,...Array.from({length:openPrs},(_,i)=>prefix+'open-'+i)]);
    const branches=[...open].map(branchName=>({branchName}));
    history=events.map((date,i)=>({sourceBranch:prefix+'created-'+i,state:'closed',createdAt:createdAt(date)}));
    history.push({sourceBranch:onboarding,state:'open',createdAt:createdAt(now)});
    history.push({sourceBranch:'foreign/feature',state:'open',createdAt:createdAt(now)});
    const open_prs=await getConcurrentPrsCount(policy,branches);
    const created_this_hour=await getPrHourlyCount(policy);
    resetAllLimits();
    setCount('ConcurrentPRs',open_prs);
    setCount('HourlyPRs',created_this_hour);
    const outcome=isLimitReached('ConcurrentPRs',{upgrades})?'limit_reached':'opening_fits';
    const capacity=Math.min(concurrent_limit?Math.max(0,concurrent_limit-open_prs):Infinity,
                            hourly_limit?Math.max(0,hourly_limit-created_this_hour):Infinity);
    projects[name].push({concurrent_limit,hourly_limit,open_prs,created_this_hour,outcome,
                         remaining_prs:Number.isFinite(capacity)?capacity:null});
  }
}
const candidates=priority_branches.map(branch=>({
  ...branch,
  upgrades:[{depName:branch.branchName,prConcurrentLimit:0,prHourlyLimit:1}],
}));
sortBranches(candidates);
resetAllLimits();
const order=candidates.map(branch=>branch.branchName);
const decisions={};
for(const branch of candidates){
  if(isLimitReached('ConcurrentPRs',branch)){
    decisions[branch.branchName]='hold_quota';
  } else {
    decisions[branch.branchName]='create';
    incCountValue('ConcurrentPRs');
    incCountValue('HourlyPRs');
  }
}
console.log(JSON.stringify({projects,priority:{order,decisions}}));
"""


def capture(root, sources):
    verify(root)
    process = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
                       "LOG_LEVEL": "fatal"},
        input=json.dumps(dict(sources=sources, observations=OBSERVATIONS, now=NOW,
                              priority_branches=PRIORITY_BRANCHES)).encode(),
        capture_output=True, check=True, timeout=120,
    )
    reference = load(process.stdout)
    require(set(reference["projects"]) == set(sources))
    return reference


def compare_priority(binary, reference):
    names = [branch["branchName"] for branch in PRIORITY_BRANCHES]
    order = reference["order"]
    expected = reference["decisions"]
    require(isinstance(order, list) and sorted(order) == sorted(names)
            and order[0] != min(names))
    equal(expected, {name: "create" if name == order[0] else "hold_quota" for name in names})
    desired = [
        dict(name=name, updates=[
            dict(dep=dict(name=name, manager="npm", datasource="npm",
                          file="package.json", current="1.0.0"),
                 next="1.0.1" if branch["updateType"] == "patch" else "2.0.0")
        ]) for name, branch in zip(names, PRIORITY_BRANCHES, strict=True)
    ]
    snapshot = dict(base="a" * 40, complete=True, desired=desired, open=[],
                    policy=dict(prHourlyLimit=1), created_last_hour=0, pr_creation_order=order)
    result = subprocess.run([binary, "lifecycle"], input=json.dumps(snapshot).encode(), env={},
                            capture_output=True, check=True, timeout=15)
    require(not result.stderr)
    report = load(result.stdout)
    equal(report["decisions"], [
        dict(group=name, action=expected[name], number=None, expected_head=None)
        for name in sorted(names)
    ])


def compare(binary, sources, reference):
    probes = 0
    for project, source in sources.items():
        for (open_prs, created_prs), expected in zip(
            OBSERVATIONS, reference["projects"][project], strict=True
        ):
            request = dict(schema=1, config=source, now=NOW, open_prs=open_prs, created_prs=created_prs)
            result = subprocess.run([binary, "inspect-best-practices", "--pr-limits"],
                                    input=json.dumps(request).encode(), env={},
                                    capture_output=True, check=True, timeout=15)
            report = load(result.stdout)
            holds = report.pop("holds")
            schema = report.pop("schema")
            require(not result.stderr and type(schema) is int and schema == 1
                    and report.pop("full_config_supported") is False
                    and isinstance(holds, list) and "best_practices" in holds)
            if project == PROJECTS[0]:
                require("pr_limits" in holds)
            equal(report, expected)
            probes += 1
        request = dict(config=source, files={}, releases={})
        blocked = subprocess.run([binary, "plan"], input=json.dumps(request).encode(),
                                 env={}, capture_output=True, timeout=15)
        require(blocked.returncode == 1 and not blocked.stdout
                and blocked.stderr == b"renovo: invalid or unsupported config\n")
    compare_priority(binary, reference["priority"])
    return dict(revision=REVISION, public_configs=len(sources), observations=probes, priority_probes=1,
                full_config_holds=len(sources), different=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate checkout")
    parser.add_argument("public", type=Path, help="staged public corpus")
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    try:
        inventory = load(INVENTORY.read_bytes())
        sources = {}
        for name in PROJECTS:
            policy = "renovate.json5"
            digest = inventory[name]["files"][policy]
            sources[name] = read_files(args.public / name, {policy: digest})[policy]
        reference = capture(args.root, sources)
        print(json.dumps(compare(args.binary.resolve(strict=True), sources, reference)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("PR limit comparison failed or unavailable")


if __name__ == "__main__":
    main()
