"""Compare an offline global.json SDK pin against the fixed Renovate source.

Use all four archived SDK channels and their original index, in memory.
Run only extraction, lookup and text replacement on a disposable global.json.
No SDK, package manager, project code, download or lock operation is run.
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

FIXTURES = Path("lib/modules/datasource/dotnet-version/__fixtures__")
ARCHIVES = {
    "index": "de517eef936a46cc5e2b8dcef87e775420da48fb1f2ea3354f0870300b62da9b",
    "7.0": "998eb2790b3c2ea91db0aea09bc2b4885b75240dd46e28252fb0a5be5ada7a6d",
    "6.0": "3a493fe575c06be88f9200160e2012d610cfe808e9745c611921e9880ad57a60",
    "5.0": "83915d10de50152f9993d668d19f1779b8aa1d8d2d94ca7563f862c14aa15d37",
    "3.1": "bc85bdd7303bfcf9d5705823e10fa96302f5af517499fbbd28c7df4dd99a455a",
}
BASE = "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata"
REGISTRY = BASE + "/releases-index.json"
PACKAGE = "dotnet-sdk"
FILE = "global.json"
BEFORE = 1663115399  # 2022-09-13 UTC + 1 day + 30 minutes - 1 second


def upstream(root):
    def page(label):
        raw = (root / FIXTURES / f"releases-{label}.json").read_bytes()
        require(sha(raw) == ARCHIVES[label])
        return load(raw)

    index = page("index")
    entries = index["releases-index"]
    require([r["channel-version"] for r in entries] == ["7.0", "6.0", "5.0", "3.1"])
    responses = {REGISTRY: index}
    for row in entries:
        channel = row["channel-version"]
        url = row["releases.json"]
        require(url == f"{BASE}/{channel}/releases.json" and url not in responses)
        channel_page = page(channel)
        require(channel_page["channel-version"] == channel)
        responses[url] = channel_page
    return responses


def sdk_releases(responses):
    # A single release date may supply several independently selectable
    # SDK feature bands. Do not count runtime versions or latest-* hints.
    for entry in responses[REGISTRY]["releases-index"]:
        page = responses[entry["releases.json"]]
        for release in page["releases"]:
            for sdk in release["sdks"]:
                yield dict(version=sdk["version"],
                           releaseTimestamp=release["release-date"] + "T00:00:00.000Z",
                           changelogUrl=release["release-notes"])


def cases():
    def case(label, current, *, roll=True, now=BEFORE, **policy):
        sdk = dict(version=current)
        if roll:
            sdk["rollForward"] = "minor"
        return dict(label=label, current=current, now=now,
                    manifest=json.dumps({"sdk": sdk}, indent=2) + "\n",
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "6.0.401")
    yield case("cross", "3.1.101", roll=False)
    yield case("feature", "6.0.109")
    yield case("before", "6.0.101", minimumReleaseAge="1 day")
    yield case("after", "6.0.101", now=BEFORE + 2, minimumReleaseAge="1 day")
    yield case("zero", "6.0.101", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "5.0.408", minimumReleaseAge="1 day")
    yield case("shared-date", "6.0.304")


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
import {ReleasesIndex, DotnetSdkReleases} from './lib/modules/datasource/dotnet-version/schema.ts';
import {extractPackageFile} from './lib/modules/manager/nuget/extract.ts';
import {get as getVersioning} from './lib/modules/versioning/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,packageFile,responses,cases}=await json(process.stdin);
const manager='nuget',datasource='dotnet-version';
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const site=getDatasourceFor(datasource),getReleases=site.getReleases.bind(site);
const requests=[],rows=[];
let catalog,stable,lookups=0;
// Index getJson(url, schema) and channel fetchJson -> getJson(url, {}, schema).
site.http.getJson=async (requested,optionsOrSchema,channelSchema)=>{
  const expected=requested===registry?ReleasesIndex:DotnetSdkReleases;
  const schema=channelSchema??optionsOrSchema;
  if(!Object.hasOwn(responses,requested)||schema!==expected)
    throw Error('unexpected SDK metadata read '+requested);
  requests.push(requested);
  return {body:schema.parse(responses[requested])};
};

async function lookup(c,content){
  reset();
  const defaults=mergeChildConfig(getConfig(),c.config);
  const managerConfig=getManagerConfig(defaults,manager);
  const file=await extractPackageFile(content,packageFile,managerConfig);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one global.json SDK pin '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||depType!==name||
      file.extractedConstraints?.[name]!==currentValue||dep.skipReason||dep.registryUrls?.length||
      dep.lockedVersion||dep.currentDigest||dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  site.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty SDK result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
  };
  // Match the ordinary file/dep merge in process/fetch.ts. The file
  // extracts a single SDK constraint and there is no explicit override.
  const fileConfig=mergeChildConfig(managerConfig,{...file,manager,packageFile});
  fileConfig.constraints={...file.extractedConstraints,...defaults.constraints};
  const config=applyDatasourceDefaultConfig(mergeChildConfig(fileConfig,dep));
  config.versioning??=getDefaultVersioning(config.datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const versioning=getVersioning(policy.versioning);
  if(policy.constraints?.[name]!==currentValue||policy.constraintsFiltering==='strict')
    throw Error('unexpected SDK constraints '+c.label);
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({manager,label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('SDK catalog changed '+c.label);
  catalog=observed;
  const selected=catalog.releases.filter(r=>versioning.isStable(r.version)).map(r=>r.version);
  if(stable&&!isDeepStrictEqual(stable,selected)) throw Error('stable SDK set changed');
  stable=selected;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    constraint:policy.constraints[name],filter:policy.constraintsFiltering??null,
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
console.log(JSON.stringify({requests,lookups,catalog,stable,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def check_observation(row, case, current, dates, stable):
    config = case["config"]
    require(row["depName"] == row["packageName"] == PACKAGE)
    require(row["manager"] == "nuget" and row["packageFile"] == FILE and row["depType"] == PACKAGE)
    require(row["datasource"] == "dotnet-version" and row["versioning"] == "semver-coerced")
    require(row["constraint"] == current and row["filter"] != "strict")
    require(row["configuredStrategy"] == row["effectiveStrategy"] == "bump")
    require(row["ignoreUnstable"] and row["ignoreDeprecated"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = {None: 0, "1 day": 86400}[row["minimumReleaseAge"]]
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["current"] == row["currentValue"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == change["version"] and change["version"] in stable)
        require(change["published"] == dates[change["version"]])
        require(all(wait in dates for wait in change["waiting"]))


def check(responses, inputs, observed):
    require(inputs == list(cases()) and len(inputs) == 8)
    releases = list(sdk_releases(responses))
    dates = {r["version"]: r["releaseTimestamp"] for r in releases}
    stable = [v for v in dates if "-" not in v]
    require(len(releases) == len(dates) == 19 and len(stable) == 11)
    require(observed["catalog"]["sourceUrl"] == "https://github.com/dotnet/sdk")
    require(observed["catalog"]["releases"] == releases and observed["stable"] == stable)
    require(dates["6.0.401"] == dates["6.0.109"] == dates["6.0.304"])
    require(int(datetime.fromisoformat(dates["6.0.401"]).timestamp()) + 88200 == BEFORE + 1)
    reads = [REGISTRY] + [entry["releases.json"] for entry in responses[REGISTRY]["releases-index"]]
    require(observed["lookups"] == len(inputs) * 2 and observed["requests"] == reads * observed["lookups"])
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(row["first"], case, current, dates, stable)
        after = case["manifest"]
        if edits := ready(row["first"]):
            require(after.count(current) == 1)
            after = after.replace(current, edits[0]["value"])
            current = edits[0]["version"]
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(row["replan"], case, current, dates, stable)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, name=PACKAGE, packageFile=FILE, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-dotnet-index-") as home:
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
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, archive_sha256=ARCHIVES,
                registry=REGISTRY, package_name=PACKAGE, responses=responses, file=FILE, cases=inputs,
                sdk_execution=False, network_discovery=False,
                observed=observed, synthetic_manifests=True, live_registry=False,
                project_code=False, artifact_download=False, tool_execution=False, lock_worker=False,
                stage=False)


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
    record = result["observed"]
    print(json.dumps(dict(sha256=sha(raw), cases=len(record["rows"]),
                          edits=sum(len(ready(r["first"])) for r in record["rows"]),
                          lookups=record["lookups"], in_memory_requests=len(record["requests"]),
                          sdk_versions=len(record["catalog"]["releases"]), stable=len(record["stable"]))))


if __name__ == "__main__":
    main()
