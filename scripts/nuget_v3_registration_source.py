"""Observe the fixed NuGet v3 index -> inline registration -> nuspec lookup.

Two independent synthetic inputs, one per process. Only the original reader,
decision code and literal update run. No tool is installed or invoked. This
is not a restore, an artifact fetch, or a claim that NUnit is a dotnet tool
or Cake addin. --owners paket-cake tests a bare Paket pin and an explicit
Cake bump separately from the project and tool defaults.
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

FIXTURES = Path("lib/modules/datasource/nuget/__fixtures__")
ARCHIVES = {
    "v3_index.json": "b7ccc99a1b0c80d2e6180693e7114c95cc76afca47c85eb5b3f7a4b1e83d8a67",
    "nunit/v3_registration.json": "c5126bb9877679c560c6c9d98fbce93baeeffb10e1dc99f415372b9f4cd6da98",
    "nunit/v3_nuget_org.xml": "81e258e40e57b84284d5ad90fd59e31060d11ac7dc7830a2b77f34c6b4fa606d",
}
REGISTRY = "https://api.nuget.org/v3/index.json"
REGISTRATION = "https://api.nuget.org/v3/registration5-gz-semver2/nunit/index.json"
NUSPEC = "https://api.nuget.org/v3-flatcontainer/nunit/3.12.0/nunit.nuspec"
PACKAGE = "NUnit"
PROJECT = "App.csproj"
TOOLS = "dotnet-tools.json"
FILES = (PROJECT, TOOLS)
PAKET = "paket.dependencies"
CAKE = "build.cake"
SCRIPT_FILES = (PAKET, CAKE)
BEFORE = 1557968068  # 390 ms before the one-day + 30-minute age


def upstream(root):
    def read(name):
        raw = (root / FIXTURES / name).read_bytes()
        require(sha(raw) == ARCHIVES[name])
        return raw.decode() if name.endswith(".xml") else load(raw)

    return {REGISTRY: read("v3_index.json"),
            REGISTRATION: read("nunit/v3_registration.json"),
            NUSPEC: read("nunit/v3_nuget_org.xml")}


def cases(file):
    require(file in FILES or file in SCRIPT_FILES)

    def case(label, version, *, now=BEFORE, **policy):
        if file == PROJECT:
            body = ('<Project Sdk="Microsoft.NET.Sdk">\n  <ItemGroup>\n'
                    f'    <PackageReference Include="{PACKAGE}" Version="{version}" />\n'
                    '  </ItemGroup>\n</Project>\n')
        elif file == PAKET:
            # Bare versions are exact in Paket. No lock or custom group.
            body = f"nuget {PACKAGE} {version}\n"
        elif file == CAKE:
            # NuGet reads this version as a floor. Bump is opt-in here.
            body = f"#addin nuget:?package={PACKAGE}&version={version}\n"
            policy["rangeStrategy"] = "bump"
        else:
            spec = dict(version=version, commands=["example"])
            body = json.dumps(dict(version=1, isRoot=True, tools={PACKAGE: spec}), indent=2) + "\n"
        return dict(label=label, file=file, current=version, now=now, manifest=body,
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "3.12.0")
    yield case("latest", "2.6.1")
    yield case("before", "2.6.2", minimumReleaseAge="1 day")
    yield case("after", "2.6.2", now=BEFORE + 1, minimumReleaseAge="1 day")
    yield case("zero", "2.6.2", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "2.6.1", minimumReleaseAge="1 day")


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
import {ServicesIndexRaw,PackageRegistration} from './lib/modules/datasource/nuget/schema.ts';
import {extractPackageFile} from './lib/modules/manager/index.ts';
import {get as getVersioning} from './lib/modules/versioning/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,registration,nuspec,name,packageFile,responses,cases}=await json(process.stdin);
const datasource='nuget';
const [manager,expectedType]={
  'App.csproj':['nuget','nuget'],
  'dotnet-tools.json':['nuget','nuget'],
  'paket.dependencies':['paket','dependencies'],
  'build.cake':['cake',null],
}[packageFile];
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const site=getDatasourceFor(datasource),getReleases=site.getReleases.bind(site);
const requests=[],rows=[];
let catalog,lookups=0;
function read(url){
  requests.push(url);
  if(!Object.hasOwn(responses,url)) throw Error('unexpected NuGet metadata identifier');
  return responses[url];
}
// Do not expose an actual transport or artifact methods. Both service
// selections, the registration reader and nuspec parser remain upstream.
site.http={
  hostType:datasource,
  getJson:async (url,optionsOrSchema,third)=>{
    const schema=third??optionsOrSchema;
    if(!((url===registry&&schema===ServicesIndexRaw)||
         (url===registration&&schema===PackageRegistration)))
      throw Error('unexpected NuGet metadata schema');
    return {body:schema.parse(read(url))};
  },
  getText:async url=>{
    if(url!==nuspec) throw Error('unexpected NuGet text metadata');
    return {body:read(url)};
  }
};

async function lookup(c,content){
  reset();
  const defaults=mergeChildConfig(getConfig(),c.config);
  const managerConfig=getManagerConfig(defaults,manager);
  const file=await extractPackageFile(manager,content,packageFile,managerConfig);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary package '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||depType!==expectedType||
      (manager==='paket'&&dep.managerData?.group!=='Main')||
      dep.skipReason||dep.registryUrls?.length||
      dep.lockedVersion||dep.currentDigest||dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  site.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty NuGet result '+c.label);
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
    throw Error('NuGet catalog changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    single:versioning.isSingleVersion(currentValue),
    valid:catalog.releases.filter(r=>versioning.isVersion(r.version)).map(r=>r.version),
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    separateMajorMinor:policy.separateMajorMinor,minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    minimumReleaseAgeBehaviour:policy.minimumReleaseAgeBehaviour,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      digest:u.newDigest??null,published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))};
  if(manager==='paket') row.group=dep.managerData.group;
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


def check_observation(row, case, current, dates, stable, valid):
    config = case["config"]
    require(row["depName"] == row["packageName"] == PACKAGE)
    require(row["packageFile"] == case["file"] and row["valid"] == valid)
    require(row["datasource"] == "nuget")
    if row["packageFile"] == PAKET:
        require(row["manager"] == row["versioning"] == "paket" and row["single"])
        require(row["depType"] == "dependencies" and row["group"] == "Main")
        require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "update-lockfile")
    elif row["packageFile"] == CAKE:
        require(row["manager"] == "cake" and row["depType"] is None)
        require(row["versioning"] == "nuget" and row["single"] is False)
        require(config["rangeStrategy"] == row["configuredStrategy"] == row["effectiveStrategy"] == "bump")
    else:
        require(row["manager"] == row["depType"] == "nuget")
        tool = row["packageFile"] == TOOLS
        require(row["versioning"] == ("semver" if tool else "nuget") and row["single"] is tool)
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


def registration(responses):
    raw = responses[REGISTRATION]
    require(raw["@id"] == REGISTRATION and raw["count"] == len(raw["items"]) == 1)
    page, = raw["items"]
    require(page["count"] == len(page["items"]) == 6)
    releases = []
    for item in page["items"]:
        entry = item["catalogEntry"]
        require(entry["id"] == PACKAGE)
        version = entry["version"].split("+")[0]
        if not entry["listed"]:
            require(entry["deprecation"]["reasons"] == ["Legacy"])
            require(entry["published"] == "1900-01-01T00:00:00+00:00")
            releases.append(dict(version=version, isDeprecated=True))
        else:
            require("deprecation" not in entry)
            date = datetime.fromisoformat(entry["published"])
            stamp = date.isoformat(timespec="milliseconds").replace("+00:00", "Z")
            releases.append(dict(version=version, releaseTimestamp=stamp))
    require(page["items"][-1]["catalogEntry"]["version"] == "3.12.0+build-632")
    require(releases[-1] == dict(version="3.12.0", releaseTimestamp="2019-05-15T00:24:28.390Z"))
    require(releases[1] == dict(version="2.6.0.12051", isDeprecated=True))
    return releases


def check(responses, file, inputs, observed):
    require(inputs == list(cases(file)) and len(inputs) == 6)
    releases = registration(responses)
    dates = {r["version"]: r["releaseTimestamp"] for r in releases if not r.get("isDeprecated")}
    require(len(dates) == 5 and dates["3.0.0-alpha"] == "2014-09-23T03:11:33.430Z")
    require(int(datetime.fromisoformat(dates["3.12.0"]).timestamp()) + 88200 == BEFORE)
    require(observed["catalog"]["sourceUrl"] == "https://github.com/nunit/nunit")
    require(observed["catalog"]["homepage"] == "https://nunit.org/")
    require(observed["catalog"]["releases"] == releases)
    require(observed["lookups"] == len(inputs) * 2)
    reads = [REGISTRY, REGISTRATION, REGISTRY, NUSPEC]
    require(observed["requests"] == reads * observed["lookups"])
    valid = [r["version"] for r in releases]
    if file == TOOLS:
        valid = [version for version in valid if version.count(".") == 2]
    stable = [version for version in valid if version in dates and "-" not in version]
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(row["first"], case, current, dates, stable, valid)
        after = case["manifest"]
        if edits := ready(row["first"]):
            require(after.count(current) == 1)
            after = after.replace(current, edits[0]["value"])
            current = edits[0]["version"]
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(row["replan"], case, current, dates, stable, valid)


def observe(root, node, responses, file):
    inputs = list(cases(file))
    payload = dict(registry=REGISTRY, registration=REGISTRATION, nuspec=NUSPEC, name=PACKAGE,
                   packageFile=file, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-nuget-v3-") as home:
        manifest = Path(home) / file
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={manifest}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [manifest])
    return dict(cases=inputs, observed=load(run.stdout))


def capture(root, node, files=FILES):
    require(files in (FILES, SCRIPT_FILES))
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    records = {f: observe(root, node, responses, f) for f in files}
    try:
        for file, record in records.items():
            check(responses, file, record["cases"], record["observed"])
        require(records[files[0]]["observed"]["catalog"] == records[files[1]]["observed"]["catalog"])
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(records)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, archive_sha256=ARCHIVES,
                registry=REGISTRY, package_name=PACKAGE, responses=responses, records=records,
                synthetic_manifests=True, live_registry=False, project_code=False,
                sdk_execution=False, tool_execution=False, artifact_download=False,
                restore=False, lock_worker=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    cli.add_argument("--owners", choices=("project-tool", "paket-cake"), default="project-tool")
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    files = SCRIPT_FILES if args.owners == "paket-cake" else FILES
    result = capture(args.reference_root.resolve(), args.node.resolve(), files)
    raw = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    summary = {}
    for file, record in result["records"].items():
        observed = record["observed"]
        summary[file] = dict(cases=len(observed["rows"]), lookups=observed["lookups"],
                             edits=sum(len(ready(row["first"])) for row in observed["rows"]),
                             in_memory_reads=len(observed["requests"]))
    print(json.dumps(dict(sha256=sha(raw), files=summary)))


if __name__ == "__main__":
    main()
