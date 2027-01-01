"""Pinned Hex public JSON → exact, unlocked Mix and Rebar manifest edits.

The only response is the original checked-in certifi body. No package,
lock, Mix/Rebar process, project code, custom repository or live request.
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
from hex_literal_oracle import manifest

REGISTRY = "https://hex.pm"
NAME = "certifi"
URL = f"{REGISTRY}/api/packages/{NAME}"
FILES = {"mix": "mix.exs", "rebar": "rebar.config"}
FIXTURE = "lib/modules/datasource/hex/__fixtures__/certifi.json"
BODY_SHA = "35ed2142688fd2aff5c8da5219fae0a81ae8792a9f9e18424b17586d1ef56e8d"
NOW = 1583421856  # 2.5.2 + one day + 30 minutes, just before the fractional part.


def body(root):
    raw = (root / FIXTURE).read_bytes()
    require(sha(raw) == BODY_SHA)
    return load(raw)


def expected(data):
    require(data["name"] == NAME and data["repository"] == "hexpm" and data["url"] == URL)
    require(list(data["retirements"]) == ["0.1.1"])
    releases = []
    for item in data["releases"]:
        version = item["version"]
        require(item["url"] == f"{URL}/releases/{version}")
        release = dict(version=version)
        if "inserted_at" in item:
            timestamp = datetime.fromisoformat(item["inserted_at"]).isoformat(timespec="milliseconds")
            release["releaseTimestamp"] = timestamp.replace("+00:00", "Z")
        if version in data["retirements"]:
            release["isDeprecated"] = True
        releases.append(release)
    require(len(releases) == len({r["version"] for r in releases}) == 20)
    require([r["version"] for r in releases if "releaseTimestamp" not in r] == ["0.3.0"])
    return dict(homepage=data["html_url"], sourceUrl=data["meta"]["links"]["Github"],
                releases=releases)


def cases():
    def case(manager, label, current, *, now=NOW, **config):
        text = manifest(manager, current).replace("fixture", NAME)
        return dict(manager=manager, packageFile=FILES[manager], label=manager + "-" + label,
                    manifest=text, current=current, now=now,
                    config=dict(separateMajorMinor=False, **config))

    for manager in FILES:
        yield case(manager, "current", "2.5.2")
        yield case(manager, "patch", "2.5.1")
        yield case(manager, "explicit", "== 2.5.1")
        yield case(manager, "minor", "2.4.2")
        yield case(manager, "major", "1.2.1")
        yield case(manager, "retirement", "0.1.1")
        yield case(manager, "before", "2.5.1", minimumReleaseAge="1 day")
        yield case(manager, "after", "2.5.1", now=NOW + 1, minimumReleaseAge="1 day")
        yield case(manager, "older", "2.4.2", minimumReleaseAge="1 day")
        yield case(manager, "zero", "2.5.1",
                   minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")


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
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {HexRelease} from './lib/modules/datasource/hex/schema.ts';
import {extractPackageFile as mix} from './lib/modules/manager/mix/extract.ts';
import {extractPackageFile as rebar} from './lib/modules/manager/rebar/extract.ts';
import {api as versioning} from './lib/modules/versioning/hex/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,url,page,cases}=await json(process.stdin);
const extract={mix,rebar};
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const hex=getDatasourceFor('hex'), getReleases=hex.getReleases.bind(hex);
const requests=[],rows=[];
let catalog,lookups=0;
hex.http.getJson=async (requested,options,schema)=>{
  if(String(requested)!==url||schema!==HexRelease)
    throw Error('unexpected public JSON request');
  requests.push(String(requested));
  return {body:schema.parse(page)};
};

async function lookup(c,content){
  reset();
  const {manager,packageFile}=c;
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=await extract[manager](content,packageFile,managerConfig);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one unlocked declaration '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,depType,currentValue}=dep;
  if(depName!==name||packageName!==name||dep.datasource!=='hex'||dep.skipReason||
      dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest)
    throw Error('unexpected declaration '+c.label);
  let observed;
  hex.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected public registry '+c.label+' '+cfg.registryUrl);
    const source=await getReleases(cfg);
    if(!source?.releases?.length) throw Error('missing public JSON result '+c.label);
    observed=structuredClone(source);
    lookups++;
    return source;
  };
  const {deps,...fileConfig}=file;
  const base=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,
    {...fileConfig,...dep,...c.config,manager,packageFile}));
  base.versioning??=getDefaultVersioning(base.datasource);
  const policy=await applyPackageRules(base,'pre-lookup');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('catalog changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    separateMajorMinor:policy.separateMajorMinor,minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

for(const c of cases){
  const file=process.env.HOME+'/'+c.packageFile;
  mock.timers.setTime(c.now*1000);
  writeFileSync(file,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length>1) throw Error('multiple ready changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    if(!upgrade.newVersion||!upgrade.newValue) throw Error('no manifest requirement '+c.label);
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(file,'utf8')!==after) throw Error('literal differs from local file '+c.label);
  const fresh=await lookup(c,after);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  rows.push({label:c.label,first:first.row,after,replan:fresh.row});
}
console.log(JSON.stringify({requests,lookups,catalog,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def check_observation(case, row, current, releases):
    mix = case["manager"] == "mix"
    config = case["config"]
    require(row["depName"] == row["packageName"] == NAME)
    require(row["manager"] == case["manager"] and row["packageFile"] == case["packageFile"])
    require(row["datasource"] == row["versioning"] == "hex")
    require(row["depType"] == ("prod" if mix else "default"))
    require(row["configuredStrategy"] == "auto")
    require(row["effectiveStrategy"] == ("update-lockfile" if mix else "replace"))
    require(row["ignoreDeprecated"] and row["ignoreUnstable"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = 86400 if row["minimumReleaseAge"] else 0
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    version = current.removeprefix("== ")
    require(row["currentSatisfies"] and row["currentValue"] == current and row["current"] == version)
    require(row["currentTimestamp"] == releases[version].get("releaseTimestamp"))
    for change in row["updates"]:
        require(not change["lockOnly"] and change["value"] == "== " + change["version"])
        require(change["published"] == releases[change["version"]].get("releaseTimestamp"))
        require(all(wait in releases for wait in change["waiting"]))


def check(inputs, page, report):
    require(inputs == list(cases()) and len(inputs) == 20)
    require(report["lookups"] == len(inputs) * 2)
    require(1 <= len(report["requests"]) <= report["lookups"])
    require(set(report["requests"]) == {URL})
    require(report["catalog"] == expected(page))
    by_version = {r["version"]: r for r in report["catalog"]["releases"]}
    for case, row in zip(inputs, report["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(case, row["first"], current, by_version)
        after = case["manifest"]
        if edits := ready(row["first"]):
            before = f'"{current}"'
            current = edits[0]["value"]
            require(after.count(before) == 1)
            after = after.replace(before, f'"{current}"')
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(case, row["replan"], current, by_version)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    page = body(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, name=NAME, url=URL, page=page, cases=inputs)
    with TemporaryDirectory(prefix="renovo-hex-public-") as home:
        paths = [f"--allow-fs-write={Path(home) / file}" for file in FILES.values()]
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             *paths, "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    observed = load(run.stdout)
    try:
        check(inputs, page, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA,
                upstream_body_sha256=BODY_SHA, registry=REGISTRY, name=NAME, url=URL,
                cases=inputs, observed=observed, live_registry=False, project_code=False,
                tool_execution=False, lock_worker=False, stage=False)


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
    report = result["observed"]
    print(json.dumps(dict(sha256=sha(raw), cases=len(report["rows"]),
                          edits=sum(len(ready(r["first"])) for r in report["rows"]),
                          lookups=report["lookups"], in_memory_requests=len(report["requests"]))))


if __name__ == "__main__":
    main()
