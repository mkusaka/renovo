"""Offline RubyGems lookup and exact literal reference for two manifest forms.

Take only the plain foobar example from the pinned datasource spec. It
is synthetic upstream test data, not a live feed or a registry snapshot.
Each manager uses one disposable file. No Ruby, Bundler, lock, checkout
or package installation is involved.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from textwrap import dedent

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

SPEC = Path("lib/modules/datasource/rubygems/index.spec.ts")
SPEC_SHA = "e4063811396cf5cfe6d97e01913743137d18d74f8d0748fa3b8351dcffc34b07"
REGISTRY = "https://rubygems.org"
PACKAGE = "foobar"
INDEX_URL = REGISTRY + "/versions"
VERSIONS_URL = REGISTRY + f"/api/v1/versions/{PACKAGE}.json"
METADATA_URL = REGISTRY + f"/api/v1/gems/{PACKAGE}.json"
FILES = {"bundler": "Gemfile", "gemspec": "sample.gemspec"}
BEFORE = 1672619399  # 2023-01-02 00:29:59 UTC


def upstream(root):
    # Extract fixed data *without* importing or executing a test file.
    raw = (root / SPEC).read_bytes()
    require(sha(raw) == SPEC_SHA)
    lines = raw.decode().splitlines()
    require(lines[9].startswith("const rubygemsOrgVersions = codeBlock"))
    compact = dedent("\n".join(lines[10:13]))
    require(compact.splitlines()[:2] == ["created_at: 2023-01-01T00:00:00.000Z", "---"])
    require("returns a dep for rubygems.org package hit" in lines[100])
    require([x.strip() for x in lines[102:107]] == [
        f".scope('{REGISTRY}')", ".get('/versions')", ".reply(200, rubygemsOrgVersions)",
        f".get('/api/v1/versions/{PACKAGE}.json')", ".reply(200, ["])
    versions = []
    for line in lines[107:110]:
        matched = re.fullmatch(r"\{ number: '(\d+\.\d+\.\d+)', created_at: '(\d{4}-\d\d-\d\d)' \},",
                               line.strip())
        require(matched is not None)
        versions.append(dict(number=matched[1], created_at=matched[2]))
    require([line.strip() for line in lines[110:113]] ==
            ["])", f".get('/api/v1/gems/{PACKAGE}.json')", ".reply(200, {});"])
    require(compact.splitlines()[2].split()[:2] == [PACKAGE, ",".join(x["number"] for x in versions)])
    return {INDEX_URL: compact, VERSIONS_URL: versions, METADATA_URL: {}}


def cases(manager):
    def case(label, current, *, now=BEFORE, **policy):
        if manager == "bundler":
            manifest = f"source '{REGISTRY}'\ngem '{PACKAGE}', '{current}'\n"
        else:
            manifest = ("Gem::Specification.new do |spec|\n"
                        f"  spec.add_dependency '{PACKAGE}', '{current}'\nend\n")
        return dict(label=label, current=current, now=now, manifest=manifest,
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "3.0.0")
    yield case("latest", "1.0.0")
    yield case("before", "2.0.0", minimumReleaseAge="1 day")
    yield case("after", "2.0.0", minimumReleaseAge="1 day", now=BEFORE + 2)
    yield case("zero", "2.0.0", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "1.0.0", minimumReleaseAge="1 day")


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
import {AsyncResult} from './lib/util/result.ts';
import {memCache} from './lib/modules/datasource/rubygems/versions-endpoint-cache.ts';
import {GemMetadata,GemVersions} from './lib/modules/datasource/rubygems/schema.ts';
import {extractPackageFile as bundler} from './lib/modules/manager/bundler/extract.ts';
import {extractPackageFile as gemspec} from './lib/modules/manager/gemspec/extract.ts';
import {api as versioning} from './lib/modules/versioning/ruby/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,manager,packageFile,responses,cases}=await json(process.stdin);
const datasource='rubygems',extract={bundler,gemspec}[manager];
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const gems=getDatasourceFor(datasource),getReleases=gems.getReleases.bind(gems);
const indexUrl=registry+'/versions',versionUrl=registry+'/api/v1/versions/'+name+'.json';
const metaUrl=registry+'/api/v1/gems/'+name+'.json';
const requests=[],rows=[];
let catalog,lookups=0;
gems.http.getText=async (url,opts)=>{
  if(url!==indexUrl||opts?.headers?.Range||opts?.headers?.range)
    throw Error('expected a full compact index read');
  requests.push(url);
  return {body:responses[url]};
};
gems.http.getJsonSafe=(url,schema)=>{
  const expected=url===versionUrl?GemVersions:url===metaUrl?GemMetadata:null;
  if(!expected||schema!==expected) throw Error('unexpected RubyGems metadata read');
  requests.push(url);
  return AsyncResult.ok(schema.parse(responses[url]));
};

async function lookup(c,content){
  reset();
  memCache.clear();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=await extract(content,packageFile);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary dependency '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||
      depType!==(manager==='gemspec'?'runtime':null)||dep.skipReason||
      dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest||
      !isDeepStrictEqual(file.registryUrls??[],manager==='bundler'?[registry]:[]))
    throw Error('unexpected ordinary dependency '+JSON.stringify({manager,dep,file}));
  let observed;
  gems.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty gem result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
  };
  const {deps,...fileConfig}=file;
  const config=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,
    {...fileConfig,...dep,...c.config,manager,packageFile}));
  config.versioning??=getDefaultVersioning(config.datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({manager,label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('gem responses changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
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


def stamp(day):
    date = datetime.strptime(day, "%Y-%m-%d").replace(tzinfo=timezone.utc)
    return date.isoformat(timespec="milliseconds").replace("+00:00", "Z")


def check_observation(row, manager, case, current, dates):
    config = case["config"]
    require(row["depName"] == row["packageName"] == PACKAGE)
    require(row["manager"] == manager and row["packageFile"] == FILES[manager])
    require(row["depType"] == ("runtime" if manager == "gemspec" else None))
    require(row["datasource"] == "rubygems" and row["versioning"] == "ruby")
    # Both managers export updateLockedDependency. Auto can resolve to
    # update-lockfile even with an exact pin and no lock present. Record
    # that strategy independently of an actual lock-only update.
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "update-lockfile")
    require(row["ignoreUnstable"] and row["ignoreDeprecated"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = 86400 if row["minimumReleaseAge"] else 0
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["currentValue"] == f"'{current}'" and row["current"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == "'" + change["version"] + "'")
        require(change["published"] == dates[change["version"]])
        require(all(wait in dates for wait in change["waiting"]))


def check(manager, responses, item):
    inputs = list(cases(manager))
    require(item["cases"] == inputs and len(inputs) == 6)
    report = item["observed"]
    dates = {r["number"]: stamp(r["created_at"]) for r in responses[VERSIONS_URL]}
    require(len(dates) == 3 and report["catalog"] == {
        "releases": [dict(version=v, releaseTimestamp=t) for v, t in dates.items()]})
    require(report["lookups"] == len(inputs) * 2)
    require(report["requests"] == [INDEX_URL, VERSIONS_URL, METADATA_URL] * report["lookups"])
    for case, row in zip(inputs, report["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(row["first"], manager, case, current, dates)
        after = case["manifest"]
        if edits := ready(row["first"]):
            before = f"'{current}'"
            current = edits[0]["version"]
            require(after.count(before) == 1)
            after = after.replace(before, edits[0]["value"])
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(row["replan"], manager, case, current, dates)


def observe(root, node, manager, responses):
    file = FILES[manager]
    inputs = list(cases(manager))
    payload = dict(registry=REGISTRY, name=PACKAGE, manager=manager, packageFile=file,
                   responses=responses, cases=inputs)
    # Separate directories and processes prevent the two manager examples
    # from seeing a sibling manifest, cached data or generated artifacts.
    with TemporaryDirectory(prefix="renovo-rubygems-literal-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={Path(home) / file}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [Path(home) / file])
    result = dict(cases=inputs, observed=load(run.stdout))
    try:
        check(manager, responses, result)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(result)) from exc
    return result


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    observed = {manager: observe(root, node, manager, responses) for manager in FILES}
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, upstream_spec_sha256=SPEC_SHA,
                registry=REGISTRY, package_name=PACKAGE, responses=responses, managers=observed,
                synthetic_upstream_example=True, synthetic_manifests=True, live_registry=False,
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
    records = [item["observed"] for item in result["managers"].values()]
    print(json.dumps(dict(sha256=sha(raw), managers=len(records),
                          cases=sum(len(m["rows"]) for m in records),
                          edits=sum(len(ready(r["first"])) for m in records for r in m["rows"]),
                          lookups=sum(m["lookups"] for m in records),
                          in_memory_requests=sum(len(m["requests"]) for m in records))))


if __name__ == "__main__":
    main()
