"""Read two pinned Galaxy V1 pages through the ordinary Ansible role manager.

Only a temporary, unlocked requirements.yml is edited. No Ansible, collection,
role code, live requests, custom sources or remote branches are involved.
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

REGISTRY = "https://galaxy.ansible.com/"
FILE = "requirements.yml"
BODIES = {
    "timezone": "a5c621d490dfd56fa67c1f6376b0ae8fd7204de491ae3721d18173f4794a221d",
    "datadog": "d2628506734b27151e658e2edb07d58e4b2f1d489b81092c0af3eb87f6bf055f",
}
NOW = 1572315671  # 1.2.0 + one day + 30 minutes, before its fractional second.


def pages(root):
    out = {}
    for role, digest in BODIES.items():
        raw = (root / f"lib/modules/datasource/galaxy/__fixtures__/{role}.json").read_bytes()
        require(sha(raw) == digest)
        out[role] = load(raw)
    return out


def url(name):
    owner, role = name.split(".")
    return f"{REGISTRY}api/v1/roles/?owner__username={owner}&name={role}"


def expected(data):
    out = {}
    for role, page in data.items():
        require(page["count"] == len(page["results"]))
        require(page["previous"] is None and page["next"] is None)
        for row in page["results"]:
            owner = row["github_user"]
            name = owner + "." + role
            fields = row["summary_fields"]
            require(row["name"] == role and name not in out)
            require(fields["namespace"]["name"] == row["username"] == owner)
            releases = []
            for item in fields["versions"]:
                release = dict(version=item["name"])
                if role == "timezone":
                    stamp = datetime.fromisoformat(item["created"]).isoformat(timespec="milliseconds")
                    release["releaseTimestamp"] = stamp.replace("+00:00", "Z")
                else:
                    # The V1 datasource uses created, not release_date.
                    require("created" not in item and bool(item["release_date"]))
                releases.append(release)
            require(len(releases) == len({r["version"] for r in releases}))
            out[name] = dict(releases=releases, dependencyUrl=f"{REGISTRY}{owner}/{role}",
                             sourceUrl=f"https://github.com/{owner}/{row['github_repo']}")
    require({k: len(v["releases"]) for k, v in out.items()} ==
            {"yatesr.timezone": 3, "DataDog.datadog": 11, "datadog.datadog": 11})
    return out


def cases():
    def case(label, current, *, name="yatesr.timezone", now=NOW, **policy):
        text = f'roles:\n  - name: {name}\n    version: "{current}"\n'
        return dict(label=label, name=name, current=current, now=now, url=url(name),
                    manifest=text, config=dict(separateMajorMinor=False, **policy))

    yield case("current", "1.2.0")
    yield case("minor", "1.0.0")
    yield case("before", "1.1.0", minimumReleaseAge="1 day")
    yield case("after", "1.1.0", now=NOW + 1, minimumReleaseAge="1 day")
    yield case("older", "1.0.0", minimumReleaseAge="1 day")
    yield case("zero", "1.1.0", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    for label, name, current in [("upper", "DataDog.datadog", "4.22.0"),
                                 ("lower", "datadog.datadog", "4.23.0")]:
        yield case(label + "-current", current, name=name, now=1798761600)
        yield case(label + "-minor", "4.20.0", name=name, now=1798761600)
        yield case(label + "-undated", "4.20.0", name=name, now=1798761600, minimumReleaseAge="1 day")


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
import {GalaxyV1} from './lib/modules/datasource/galaxy/schema.ts';
import {extractPackageFile} from './lib/modules/manager/ansible-galaxy/extract.ts';
import {api as versioning} from './lib/modules/versioning/pep440/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,packageFile,pages,cases}=await json(process.stdin);
const manager='ansible-galaxy',path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const galaxy=getDatasourceFor('galaxy'),getReleases=galaxy.getReleases.bind(galaxy);
const requests=[],catalogs={},rows=[];
let lookups=0;

async function lookup(c,content){
  reset();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=await extractPackageFile(content,packageFile);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary role '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,depType,currentValue}=dep;
  if(depName!==c.name||packageName!==c.name||dep.datasource!=='galaxy'||depType!=='role'||
      dep.skipReason||dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest)
    throw Error('unexpected role '+c.label);
  let observed;
  galaxy.http.getJson=async (requested,options,schema)=>{
    if(String(requested)!==c.url||schema!==GalaxyV1)
      throw Error('unexpected Galaxy role request '+c.label+' '+String(requested));
    requests.push(c.url);
    return {body:schema.parse(pages[c.name.split('.')[1]])};
  };
  galaxy.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==c.name)
      throw Error('unexpected role query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty role result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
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
  if(catalogs[c.name]&&!isDeepStrictEqual(catalogs[c.name],observed))
    throw Error('catalog changed '+c.label);
  catalogs[c.name]=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreUnstable:policy.ignoreUnstable,separateMajorMinor:policy.separateMajorMinor,
    minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    minimumReleaseAgeBehaviour:policy.minimumReleaseAgeBehaviour,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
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
console.log(JSON.stringify({requests,lookups,catalogs,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def check_observation(case, row, current, releases):
    config = case["config"]
    require(row["depName"] == row["packageName"] == case["name"])
    require(row["manager"] == "ansible-galaxy" and row["packageFile"] == FILE)
    require(row["datasource"] == "galaxy" and row["versioning"] == "pep440")
    require(row["depType"] == "role")
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreUnstable"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = 86400 if row["minimumReleaseAge"] else 0
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["currentValue"] == current == row["current"])
    require(row["currentTimestamp"] == releases[current].get("releaseTimestamp"))
    for change in row["updates"]:
        require(not change["lockOnly"] and change["value"] == change["version"])
        require(change["published"] == releases[change["version"]].get("releaseTimestamp"))
        require(all(wait in releases for wait in change["waiting"]))


def check(inputs, pages, report):
    require(inputs == list(cases()) and len(inputs) == 12)
    require(report["lookups"] == len(inputs) * 2)
    require(3 <= len(report["requests"]) <= report["lookups"])
    require(set(report["requests"]) == {c["url"] for c in inputs})
    require(report["catalogs"] == expected(pages))
    for case, row in zip(inputs, report["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        releases = {r["version"]: r for r in report["catalogs"][case["name"]]["releases"]}
        current = case["current"]
        check_observation(case, row["first"], current, releases)
        after = case["manifest"]
        if edits := ready(row["first"]):
            before = f'"{current}"'
            current = edits[0]["value"]
            require(after.count(before) == 1)
            after = after.replace(before, f'"{current}"')
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(case, row["replan"], current, releases)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    data = pages(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, packageFile=FILE, pages=data, cases=inputs)
    with TemporaryDirectory(prefix="renovo-galaxy-role-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={Path(home) / FILE}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    observed = load(run.stdout)
    try:
        check(inputs, data, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA,
                upstream_body_sha256=BODIES, registry=REGISTRY, file=FILE,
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
