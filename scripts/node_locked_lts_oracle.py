"""Compare the Node LTS read-only pin mode on the original Pi lock.

The real package declaration/lock and upstream policy are pinned; target
release catalogs and timestamps are synthetic. A separately explicit group
policy tests composition into the ordinary read-only planner, rather than
claiming that the full original repository policy can execute.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from actions_lts_oracle import cases as pinned_schedule_cases
from best_practices_oracle import PI, ROOT
from compare import REVISION, load, normalize, require
from groups_oracle import verify
from public_corpus import read_files

FILE = "package.json"
LOCK = "pnpm-lock.yaml"
LOOKUP = "npm:@types/node"
LOCKED = "26.6.12"
START26 = 1793145600
START27 = 1823990400
PROBE = """
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import {mock} from 'node:test';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractAllPackageFiles} from './lib/modules/manager/npm/extract/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import {groupReleasesIntoBuckets} from './lib/workers/repository/process/lookup/bucket.ts';
import {generateUpdate} from './lib/workers/repository/process/lookup/generate.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import node from './lib/modules/versioning/node/index.ts';

const {dir,raw,cases}=JSON.parse(readFileSync(process.env.NODE_PROBE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:0});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const full=mergeChildConfig(getConfig(),resolved);
const [file]=await extractAllPackageFiles(getManagerConfig(full,'npm'),['package.json']);
const selected=file.deps.filter(dep=>dep.depName==='@types/node'&&dep.depType==='devDependencies');
if(selected.length!==1)throw Error('ambiguous node declaration');
const [dep]=selected;
normalizeDepNames(dep);
if(dep.datasource!=='npm'||dep.packageName!=='@types/node'||dep.currentValue!=='^26.6.11'||
   dep.lockedVersion!=='26.6.12')throw Error('wrong observed declaration or lock');
const original=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,'npm'),
                            {...dep,packageFile:'package.json'}));
original.versioning??=getDefaultVersioning(original.datasource);
const actual=await applyPackageRules(original,'pre-lookup');
if(actual.versioning!=='node'||resolveRangeStrategy(actual)!=='pin')throw Error('wrong pinned node policy');
const rawRangeExample=node.getNewValue({currentValue:dep.currentValue,currentVersion:dep.lockedVersion,
                                          newVersion:'26.6.13',rangeStrategy:'pin'});
if(rawRangeExample==='26.6.13')throw Error('raw range pin behavior unexpectedly changed');
const rows=[];
for(const item of cases){
  Settings.now=()=>item.now*1000;
  mock.timers.setTime(item.now*1000);
  const releases=item.versions.map(version=>({version,
    ...(item.published?.[version]===undefined?{}:{releaseTimestamp:new Date(item.published[version]*1000).toISOString()})}));
  // This explicit candidate control uses the source's actual Node filter and
  // exact installed version. The observed locked release can be absent from
  // the supplied catalog without changing the installed identity.
  const current=dep.lockedVersion;
  // Source raw-range lookup can favor the sole satisfying catalog version
  // and generates a separate pin before replace-mode ordinary updates.
  // Compare only a virtual exact reviewed lock pin, never the original
  // whole raw pin/replace workflow.
  const rawCurrent=resolveCurrentVersion(dep.currentValue,current,node,'pin',undefined,releases);
  const virtualCurrent=resolveCurrentVersion(current,current,node,'replace',undefined,releases);
  if(virtualCurrent!==current)throw Error('virtual current pin unexpectedly drifted');
  const filtered=filterVersions({ignoreUnstable:item.ignore},current,current,releases,node);
  const actualGroups={};
  const eligible=[];
  for(const release of filtered){
    const kind=classifyRelease(node,current,release.version);
    const policy=await resolveUpdateTypeConfig({...actual,currentVersion:current,
                      newVersion:release.version},kind);
    actualGroups[kind]=policy.groupName??null;
    if(resolveRangeStrategy(policy)!=='pin')throw Error('wrong pinned effective range');
    const age=checkMinimumReleaseAge({
      minimumReleaseAge:item.age+' seconds',minimumReleaseAgeBuffer:item.buffer+' seconds',
      minimumReleaseAgeBehaviour:'timestamp-required'},release.releaseTimestamp);
    if(!age.isPending)eligible.push(release);
  }
  const buckets=groupReleasesIntoBuckets({separateMajorMinor:true,separateMinorPatch:true},
                                        virtualCurrent,eligible,node);
  const updates=[];
  for(const [bucket,options] of Object.entries(buckets)){
    const release=options.sort((left,right)=>node.sortVersions(left.version,right.version)).at(-1);
    const update=await generateUpdate({manager:'npm',datasource:'npm',packageName:dep.packageName,
        currentValue:virtualCurrent,packageRules:[]},virtualCurrent,node,'replace',virtualCurrent,
        bucket,release,new Set(releases.map(row=>row.version)));
    if(update.updateType!==bucket||update.newValue!==release.version)throw Error('virtual exact range changed');
    // The existing native planner separates major/patch group IDs
    // with its documented kind suffix; upstream bucket/group scope is unchanged.
    const key='node-'+bucket+(bucket==='minor'?'':' ('+bucket+')');
    updates.push({name:key,updates:[{
      dep:{manager:'npm',datasource:'npm',name:dep.packageName,current:dep.currentValue,file:'package.json'},
      next:update.newValue
    }]});
  }
  rows.push({groups:updates,filtered:filtered.map(release=>release.version),actual_group_intent:actualGroups,raw_pre_pin_current:rawCurrent??null,virtual_exact_current:virtualCurrent});
}
console.log(JSON.stringify({current:{declared:dep.currentValue,locked:dep.lockedVersion,
                                    versioning:actual.versioning,range_strategy:resolveRangeStrategy(actual)},raw_range_example:rawRangeExample,rows}));
"""


def cases():
    stable = ["26.6.11","26.6.13","26.7.0-alpha.1","26.7.0",
              "27.0.0-alpha.1","27.0.0","27.1.0","28.0.0"]
    pre_only = [item for item in stable if item != "26.7.0"]
    for now in [START26-1, START26, START26+1, START27-1, START27, START27+1]:
        for present in [False, True]:
            for candidates in [stable, pre_only]:
                versions = [*candidates, *([LOCKED] if present else [])]
                yield dict(now=now,versions=versions,ignore=True,age=0,buffer=0,published={})
    for now in [START26, START27+1]:
        yield dict(now=now,versions=[*pre_only,LOCKED],ignore=False,age=0,buffer=0,published={})
    yield dict(now=START26+1,versions=["26.6.11",LOCKED],ignore=True,age=0,buffer=0,published={})
    # A single satisfying raw-range release can override the locked base
    # in the full upstream pipeline. The virtual reviewed pin never does.
    for only in ["26.6.11", "26.6.13"]:
        yield dict(now=START27+1,versions=[only,"27.0.0"],ignore=True,age=0,buffer=0,published={})
    for elapsed in (99,100,101):
        now=START26+1000
        yield dict(now=now,versions=[LOCKED,"26.6.13"],ignore=True,age=90,buffer=10,
                   published={"26.6.13":now-elapsed})


def capture(root, public, profiles):
    verify(root)
    # Check the upstream schedule bytes against the exact tar member.
    require(len(pinned_schedule_cases(root)) == 56)
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    files=read_files(public/PI,inventory[PI]["files"])
    with TemporaryDirectory() as dirname:
        directory=Path(dirname)
        for key in (FILE,LOCK):
            (directory/key).write_text(files[key])
        input_path=directory/"probe.json"
        input_path.write_text(json.dumps(dict(dir=dirname,raw=files["renovate.json5"],cases=profiles)))
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={directory}",
                             "--input-type=module","-e",PROBE],cwd=root,
                            env={"PATH":os.environ["PATH"],"HOME":dirname,"TZ":"UTC","LOG_LEVEL":"fatal",
                                 "NODE_PROBE_INPUT":str(input_path),"RENOVATE_X_IGNORE_RE2":"true"},
                            capture_output=True,check=True,timeout=120)
    result=load(proc.stdout)
    require(result["current"] == dict(declared="^26.6.11",locked=LOCKED,versioning="node",range_strategy="pin"))
    require(len(result["rows"])==len(profiles) and result["raw_range_example"]=="^26.6.12")
    require(sum(row["raw_pre_pin_current"]!=LOCKED for row in result["rows"])==2)
    require([len(row["groups"]) for row in result["rows"][-3:]]==[0,1,1])
    return {key:files[key] for key in (FILE,LOCK)},result


def control(profile):
    rules=[dict(matchPackageNames=["*"],enabled=False),
           dict(matchManagers=["npm"],matchDatasources=["npm"],matchPackageNames=["@types/node"],
                matchDepTypes=["devDependencies"],versioning="node-locked-pin",rangeStrategy="pin",enabled=True)]
    rules.extend(dict(matchPackageNames=["@types/node"],matchUpdateTypes=[kind],groupName="node-"+kind)
                 for kind in ("major","minor","patch"))
    return dict(groupSingleUpdates=True,separateMajorMinor=True,separateMinorPatch=True,
                ignoreUnstable=profile["ignore"],minimumReleaseAge=f"{profile['age']} seconds",
                minimumReleaseAgeBuffer=f"{profile['buffer']} seconds",packageRules=rules)


def native(binary, files, profiles, reference):
    for profile,row in zip(profiles,reference["rows"],strict=True):
        snapshot=dict(config=json.dumps(control(profile)),files=files,releases={LOOKUP:profile["versions"]},
                      time=dict(now=profile["now"],published={LOOKUP:profile["published"]}))
        output=subprocess.run([binary,"plan"],input=json.dumps(snapshot).encode(),env={},
                              capture_output=True,check=True,timeout=30)
        require(not output.stderr)
        actual=load(output.stdout)
        expected=dict(schema=1,groups=row["groups"],warnings=[])
        require(normalize(actual,reference=False,require_checked_files=True)==normalize(expected,reference=True))
    return dict(revision=REVISION,declared=reference["current"]["declared"],locked=LOCKED,
                profiles=len(profiles),group_plan_differences=0,synthetic_catalog=True,
                raw_pre_pin_current_differs=sum(row["raw_pre_pin_current"]!=LOCKED for row in reference["rows"]),
                scope="virtual_exact_reviewed_lock_pin_only",
                full_config_supported=False)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("public",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    args=parser.parse_args()
    try:
        profiles=list(cases())
        files,reference=capture(args.root,args.public,profiles)
        print(json.dumps(native(args.binary.resolve(strict=True),files,profiles,reference)))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("locked Node LTS comparison failed")


if __name__=="__main__":
    main()
