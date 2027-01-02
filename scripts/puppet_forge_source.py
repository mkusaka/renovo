"""Compare pinned Puppetfile decisions against an archived Forge module page.

The public fixture is used as data only. The pinned manager and lookup
read a disposable Puppetfile. No package download, Puppet, Ruby, Git
checkout, live service, project code, or lock processing is involved.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

ARCHIVE = Path("lib/modules/datasource/puppet-forge/__fixtures__/puppetforge-response.json")
ARCHIVE_SHA = "38dd0151b141243a00f197d1d9f21a9fb6ffeb7854cfc48276548dbca02dbaa3"
REGISTRY = "https://forgeapi.puppet.com"
PACKAGE = "puppetlabs-apache"
FILE = "Puppetfile"
URL = REGISTRY + f"/v3/modules/{PACKAGE}?exclude_fields=current_release"
BEFORE = 1634051843  # 7.0.0 release + 1 day + 30 minutes - 1 second


def published(value):
    return datetime.strptime(value, "%Y-%m-%d %H:%M:%S %z").astimezone(timezone.utc)


def archive(root):
    raw = (root / ARCHIVE).read_bytes()
    require(sha(raw) == ARCHIVE_SHA)
    page = load(raw)
    require(page["slug"] == PACKAGE and page["owner"]["slug"] + "-" + page["name"] == PACKAGE)
    require(page["uri"] == "/v3/modules/" + PACKAGE and page["deprecated_for"] is None)
    require([r["version"] for r in page["releases"]] == ["7.0.0", "6.5.1", "6.5.0", "6.4.0"])
    for row in page["releases"]:
        require(row["slug"] == PACKAGE + "-" + row["version"] and row["deleted_at"] is None)
        require(row["uri"] == "/v3/releases/" + row["slug"])
        require(row["file_uri"] == "/v3/files/" + row["slug"] + ".tar.gz")
    latest = max(published(r["created_at"]) for r in page["releases"])
    require(int(latest.timestamp()) + 88200 == BEFORE + 1)
    return page


def cases():
    def case(label, current, *, now=BEFORE, **policy):
        return dict(label=label, current=current, now=now, manifest=f"mod '{PACKAGE}', '{current}'\n",
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "7.0.0")
    yield case("latest", "6.4.0")
    yield case("before", "6.5.1", minimumReleaseAge="1 day")
    yield case("after", "6.5.1", now=BEFORE + 2, minimumReleaseAge="1 day")
    yield case("zero", "6.5.1", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "6.5.0", minimumReleaseAge="1 day")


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
import {PuppetModule} from './lib/modules/datasource/puppet-forge/schema.ts';
import {extractPackageFile} from './lib/modules/manager/puppet/extract.ts';
import {api as versioning} from './lib/modules/versioning/semver-coerced/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,packageFile,url,page,cases}=await json(process.stdin);
const manager='puppet',datasource='puppet-forge';
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const forge=getDatasourceFor(datasource),getReleases=forge.getReleases.bind(forge);
const requests=[],rows=[];
let catalog,lookups=0;
forge.http.getJson=async (requested,opts,schema)=>{
  if(requested!==url||schema!==PuppetModule) throw Error('unexpected Forge module read '+requested);
  requests.push(requested);
  return {body:schema.parse(page)};
};

async function lookup(c,content){
  reset();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=extractPackageFile(content,packageFile);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary Puppetfile dependency '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||depType!==null||
      dep.skipReason||dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest||
      dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  forge.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty Forge result '+c.label);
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
    throw Error('Forge module changed '+c.label);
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


def check_observation(row, case, current, dates):
    config = case["config"]
    require(row["depName"] == row["packageName"] == PACKAGE)
    require(row["manager"] == "puppet" and row["packageFile"] == FILE and row["depType"] is None)
    require(row["datasource"] == "puppet-forge" and row["versioning"] == "semver-coerced")
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreUnstable"] and row["ignoreDeprecated"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = 86400 if row["minimumReleaseAge"] else 0
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["current"] == row["currentValue"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == change["version"])
        require(change["published"] == dates[change["version"]])
        require(all(wait in dates for wait in change["waiting"]))


def check(page, inputs, observed):
    require(inputs == list(cases()) and len(inputs) == 6)
    dates = {r["version"]: published(r["created_at"]).isoformat(timespec="milliseconds")
             .replace("+00:00", "Z") for r in page["releases"]}
    require(len(dates) == 4 and dates["7.0.0"] == "2021-10-11T14:47:24.000Z")
    catalog = observed["catalog"]
    require(catalog["homepage"] == page["homepage_url"] and not catalog.get("deprecationMessage"))
    require(catalog["releases"] == [
        dict(version=r["version"], releaseTimestamp=dates[r["version"]],
             registryUrl=REGISTRY, downloadUrl=r["file_uri"]) for r in page["releases"]])
    require(observed["lookups"] == len(inputs) * 2 and observed["requests"] == [URL] * observed["lookups"])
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
    page = archive(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, name=PACKAGE, packageFile=FILE, url=URL,
                   page=page, cases=inputs)
    with TemporaryDirectory(prefix="renovo-puppet-forge-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={Path(home) / FILE}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [Path(home) / FILE])
    observed = load(run.stdout)
    try:
        check(page, inputs, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, upstream_body_sha256=ARCHIVE_SHA,
                registry=REGISTRY, package_name=PACKAGE, url=URL, file=FILE, cases=inputs,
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
                          lookups=record["lookups"], in_memory_requests=len(record["requests"]))))


if __name__ == "__main__":
    main()
