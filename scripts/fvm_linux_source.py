"""Replay the pinned FVM extractor, Linux release reader and file edit.

The original release index is supplied in memory; the only writable input
is one synthetic .fvmrc. No Flutter, Dart or FVM executable or SDK runs.
"""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

FIXTURE = Path("lib/modules/datasource/flutter-version/__fixtures__/index.json")
ARCHIVE_SHA = "4981a5da92ce7a2d9d7e977e6350162de2b8e251eca713ab339256fa64598aa5"
REGISTRY = "https://storage.googleapis.com"
BASE = REGISTRY + "/flutter_infra_release/releases"
INDEX = BASE + "/releases_linux.json"
NAME = "flutter"
PACKAGE = "flutter/flutter"
FILE = ".fvmrc"
BEFORE = 1648869662  # 2.10.3 + 30 days + 30 minutes, truncated
PRIOR = 1647839258  # 2.10.2 + the same interval, truncated


def upstream(root):
    raw = (root / FIXTURE).read_bytes()
    require(sha(raw) == ARCHIVE_SHA)
    return {INDEX: load(raw)}


def cases():
    def case(label, current, *, now=BEFORE, **policy):
        return dict(label=label, current=current, now=now,
                    manifest=json.dumps({"flutter": current}, indent=2) + "\n",
                    config=dict(separateMajorMinor=False, **policy))

    # Both release boundaries are later than every row in this page.
    yield case("prior-before", "2.10.1", now=PRIOR, minimumReleaseAge="30 days")
    yield case("prior-after", "2.10.1", now=PRIOR + 1, minimumReleaseAge="30 days")
    yield case("current", "2.10.3")
    yield case("latest", "2.5.0")
    yield case("before", "2.10.2", minimumReleaseAge="30 days")
    yield case("zero", "2.10.2", minimumReleaseAge="30 days", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "2.5.0", minimumReleaseAge="30 days")
    yield case("after", "2.10.2", now=BEFORE + 1, minimumReleaseAge="30 days")


PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {json} from 'node:stream/consumers';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {FlutterResponse} from './lib/modules/datasource/flutter-version/schema.ts';
import {extractPackageFile} from './lib/modules/manager/fvm/extract.ts';
import {get as getVersioning} from './lib/modules/versioning/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,index,name,pkg,packageFile,responses,cases}=await json(process.stdin);
const manager='fvm',datasource='flutter-version';
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const site=getDatasourceFor(datasource),getReleases=site.getReleases.bind(site);
const requests=[],rows=[];
let catalog,lookups=0;
// Supply only the archived JSON body, using the reader's own schema.
site.http={
  hostType:datasource,
  getJson:async (url,options,schema)=>{
    if(url!==index||schema!==FlutterResponse||!Object.hasOwn(responses,url))
      throw Error('unexpected Flutter metadata identifier or schema');
    requests.push(url);
    return {body:schema.parse(responses[url])};
  }
};

async function lookup(c,content){
  reset();
  const defaults=mergeChildConfig(getConfig(),c.config);
  const managerConfig=getManagerConfig(defaults,manager);
  const file=await extractPackageFile(content,packageFile,managerConfig);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary package '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==pkg||dep.datasource!==datasource||depType!==null||
      dep.skipReason||dep.registryUrls?.length||
      dep.lockedVersion||dep.currentDigest||dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  site.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==pkg)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty Flutter result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
  };
  const fileConfig=mergeChildConfig(managerConfig,{...file,manager,packageFile});
  const config=applyDatasourceDefaultConfig(mergeChildConfig(fileConfig,dep));
  config.versioning??=getDefaultVersioning(config.datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const versioning=getVersioning(policy.versioning);
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({manager,label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('Flutter catalog changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    single:versioning.isSingleVersion(currentValue),
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    separateMajorMinor:policy.separateMajorMinor,minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    minimumReleaseAgeBehaviour:policy.minimumReleaseAgeBehaviour,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      digest:u.newDigest??null,published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

for(const c of cases){
  mock.timers.setTime(c.now*1000);
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length>1) throw Error('multiple ready changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(path,'utf8')!==after) throw Error('literal differs from file '+c.label);
  const fresh=await lookup(c,after);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  rows.push({label:c.label,first:first.row,after,replan:fresh.row});
}
console.log(JSON.stringify({requests,lookups,catalog,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def release_rows(index):
    require(index["base_url"] == BASE and len(index["releases"]) == 37)
    require([(r["channel"], r["release_date"]) for r in index["releases"]
             if r["version"] == "2.5.0"] ==
            [("beta", "2021-09-10T22:05:24.891384Z"), ("stable", "2021-09-08T15:47:00.801389Z")])
    for release in index["releases"]:
        channel, version = release["channel"], release["version"]
        require(channel in ("stable", "beta", "dev") and not version.startswith("v"))
        if channel != "stable" and "-" not in version:
            # In this archive, the later beta 2.5.0 shares the stable
            # release's hash but not its publication time.
            require(version == "2.5.0")
            continue
        stamp = datetime.fromisoformat(release["release_date"])
        require(stamp.timestamp() < PRIOR)
        yield dict(version=version, isStable=channel == "stable",
                   releaseTimestamp=stamp.isoformat(timespec="milliseconds").replace("+00:00", "Z"))


def check_observation(row, case, current, dates):
    config = case["config"]
    require(row["depName"] == NAME and row["packageName"] == PACKAGE and row["depType"] is None)
    require(row["manager"] == "fvm" and row["datasource"] == "flutter-version")
    require(row["packageFile"] == FILE and row["versioning"] == "semver" and row["single"])
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreUnstable"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = {None: 0, "30 days": 30 * 86400}[row["minimumReleaseAge"]]
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["current"] == row["currentValue"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == change["version"] and change["version"] in dates)
        require(change["published"] == dates[change["version"]])
        require(all(version in dates for version in change["waiting"]))


def check(responses, inputs, observed):
    require(inputs == list(cases()) and len(inputs) == 8)
    require(observed["lookups"] == 2 * len(inputs) and observed["requests"] == [INDEX] * 16)
    rows = list(release_rows(responses[INDEX]))
    require(len(rows) == 36)
    catalog = observed["catalog"]
    require(catalog["sourceUrl"] == "https://github.com/flutter/flutter")
    require(catalog["homepage"] == "https://flutter.dev" and catalog["registryUrl"] == REGISTRY)
    require(catalog["releases"] == rows)
    dates = {r["version"]: r["releaseTimestamp"] for r in rows if r["isStable"]}
    require(len(dates) == 10 and dates["2.5.0"] == "2021-09-08T15:47:00.801Z")
    for name, tick in [("2.10.3", BEFORE), ("2.10.2", PRIOR)]:
        require(int(datetime.fromisoformat(dates[name]).timestamp()) + 30 * 86400 + 1800 == tick)
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(row["first"], case, current, dates)
        after = case["manifest"]
        if edits := ready(row["first"]):
            require(after.count(current) == 1)
            after = after.replace(current, edits[0]["value"])
            current = edits[0]["version"]
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(row["replan"], case, current, dates)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, index=INDEX, name=NAME, pkg=PACKAGE,
                   packageFile=FILE, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-fvm-linux-") as home:
        manifest = Path(home) / FILE
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={manifest}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [manifest])
    observed = load(run.stdout)
    try:
        check(responses, inputs, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, archive_sha256=ARCHIVE_SHA,
                registry=REGISTRY, dep_name=NAME, package_name=PACKAGE, file=FILE,
                responses=responses, cases=inputs, observed=observed,
                synthetic_manifests=True, live_registry=False, project_code=False,
                sdk_execution=False, tool_execution=False, artifact_download=False,
                lock_worker=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    result = capture(args.reference_root.resolve(), args.node.resolve())
    raw = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    observed = result["observed"]
    releases = observed["catalog"]["releases"]
    print(json.dumps(dict(sha256=sha(raw), cases=len(observed["rows"]),
                          lookups=observed["lookups"], in_memory_reads=len(observed["requests"]),
                          edits=sum(len(ready(row["first"])) for row in observed["rows"]),
                          source_rows=len(releases), stable=sum(r["isStable"] for r in releases))))


if __name__ == "__main__":
    main()
