"""Observe one nonterminal, fixed Galaxy V3 collection page.

The original fixture has three version rows AND a next link. Supply the
unmodified project, page and matching details in memory. Do not follow
pagination, fetch artifacts or infer a complete catalog from this run.
"""
import argparse
from collections import Counter
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from galaxy_role_source import FILE, ready
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

REGISTRY = "https://galaxy.ansible.com/api/"
NAME = "community.kubernetes"
PATH = "/api/v3/plugin/ansible/content/published/collections/index/community/kubernetes/"
BASE = "https://galaxy.ansible.com" + PATH
RELEASES = BASE + "versions/"
FIXTURES = Path("lib/modules/datasource/galaxy-collection/__fixtures__")
HASHES = {
    "base": "8f9c9f99f61c6ee2ea4ae1b01c51e073c8da4fbde5ae6ce7ed1f66bf87fd7424",
    "versions": "810816a20c5e79614235ad91d5ffd53aeb508cb276f88d5c959a92bcaa5faec4",
    "version_details_1.2.1": "76c9bb38a0db33b5c81420f87620a7009436994b922855a6ff0173b397591c24",
    "version_details_1.2.0": "3cc83ec005778aee488fe23b60be8a89bf7a9e8758b2414793aa281bde2139f4",
    "version_details_0.11.1": "49fdb42bb398683d5fe8b9adb41aec5f4ad914bf7f730fe0cf7550105184ac57",
}
NOW = 1683665849  # one day + 30 minutes after the last label, before its fraction


def bodies(root):
    result = {}
    for stem, digest in HASHES.items():
        raw = (root / FIXTURES / f"community_kubernetes_{stem}.json").read_bytes()
        require(sha(raw) == digest)
        result[stem] = load(raw)
    return result


def detail_url(version):
    return RELEASES + version + "/"


def check_bodies(data):
    base, page = data["base"], data["versions"]
    require(base["namespace"] + "." + base["name"] == NAME and base["href"] == PATH)
    require(base["versions_url"] == PATH + "versions/" and not base["deprecated"])
    require(page["meta"]["count"] == len(page["data"]) == 3)
    require(page["links"]["next"] == PATH + "versions/?limit=10&offset=10")
    require(page["links"]["last"] == PATH + "versions/?limit=10&offset=1")
    require([r["version"] for r in page["data"]] == ["1.2.1", "1.2.0", "0.11.1"])
    require(base["highest_version"]["version"] == "1.2.1")
    require(base["highest_version"]["href"] == page["data"][0]["href"])
    responses = {BASE: base, RELEASES: page}
    releases = []
    for item in page["data"]:
        v = item["version"]
        detail = data["version_details_" + v]
        require(detail["version"] == v and detail["created_at"] == item["created_at"])
        require(detail["href"] == item["href"] == PATH + "versions/" + v + "/")
        require(detail["namespace"]["name"] + "." + detail["name"] == NAME)
        require(detail["collection"]["href"] == PATH)
        require(detail["metadata"]["dependencies"] == {})
        responses[detail_url(v)] = detail
        stamp = datetime.fromisoformat(item["created_at"]).isoformat(timespec="milliseconds")
        releases.append(dict(version=v, releaseTimestamp=stamp.replace("+00:00", "Z"),
                             sourceUrl=detail["metadata"]["repository"], isDeprecated=False,
                             downloadUrl=detail["download_url"], newDigest=detail["artifact"]["sha256"],
                             dependencies=detail["metadata"]["dependencies"]))
    return responses, dict(releases=releases, sourceUrl=releases[0]["sourceUrl"])


def cases():
    def case(label, current, *, now=NOW, **policy):
        text = f'collections:\n  - name: {NAME}\n    version: "{current}"\n'
        return dict(label=label, current=current, manifest=text, now=now,
                    config=dict(separateMajorMinor=False, **policy), observed_page_only=True)

    yield case("current", "1.2.1")
    yield case("patch", "1.2.0")
    yield case("major", "0.11.1")
    yield case("before", "1.2.0", minimumReleaseAge="1 day")
    yield case("after", "1.2.0", now=NOW + 1, minimumReleaseAge="1 day")
    yield case("zero", "1.2.0", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")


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
import {GalaxyV3,GalaxyV3Versions,GalaxyV3DetailedVersion} from './lib/modules/datasource/galaxy-collection/schema.ts';
import {extractPackageFile} from './lib/modules/manager/ansible-galaxy/extract.ts';
import {api as versioning} from './lib/modules/versioning/pep440/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,base,versions,packageFile,responses,cases}=await json(process.stdin);
const manager='ansible-galaxy',datasource='galaxy-collection';
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const collection=getDatasourceFor(datasource),getReleases=collection.getReleases.bind(collection);
const requests=[],rows=[];
let catalog,lookups=0;
collection.http.getJson=async (requested,options,schema)=>{
  const url=String(requested);
  const type=url===base?GalaxyV3:(url===versions?GalaxyV3Versions:GalaxyV3DetailedVersion);
  if(!Object.hasOwn(responses,url)||schema!==type)
    throw Error('unexpected request outside the five fixed Galaxy observations: '+url);
  requests.push(url);
  return {body:schema.parse(responses[url])};
};

async function lookup(c,content){
  reset();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=await extractPackageFile(content,packageFile);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary collection '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,depType,currentValue}=dep;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||depType!==datasource||
      dep.skipReason||dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest)
    throw Error('unexpected collection '+c.label);
  let observed;
  collection.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected public query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty collection result '+c.label);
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
    throw Error('incomplete lookup '+JSON.stringify({label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('page observation changed '+c.label);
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
  rows.push({label:c.label,observed_page_only:true,first:first.row,after,replan:fresh.row});
}
// V3 fetches the three detail records concurrently. Count the reads,
// not their completion order. The actual release array order is retained.
console.log(JSON.stringify({requests:requests.sort(),lookups,catalog,rows}));
"""


def check_observation(case, row, current, releases):
    config = case["config"]
    require(row["depName"] == row["packageName"] == NAME)
    require(row["manager"] == "ansible-galaxy" and row["packageFile"] == FILE)
    require(row["datasource"] == row["depType"] == "galaxy-collection" and row["versioning"] == "pep440")
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreUnstable"] and row["ignoreDeprecated"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = 86400 if row["minimumReleaseAge"] else 0
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["currentValue"] == current == row["current"])
    require(row["currentTimestamp"] == releases[current]["releaseTimestamp"])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["value"] == change["version"])
        release = releases[change["version"]]
        require(change["published"] == release["releaseTimestamp"])
        require(change["digest"] is None or change["digest"] == release["newDigest"])
        require(all(wait in releases for wait in change["waiting"]))


def check(inputs, data, report):
    require(inputs == list(cases()) and len(inputs) == 6)
    responses, expected = check_bodies(data)
    require(report["catalog"] == expected)
    require(report["lookups"] == len(inputs) * 2)
    by_request = Counter(report["requests"])
    require(set(by_request) == set(responses) and max(by_request.values()) <= report["lookups"])
    releases = {r["version"]: r for r in expected["releases"]}
    for case, row in zip(inputs, report["rows"], strict=True):
        require(row["label"] == case["label"] and row["observed_page_only"])
        require(len(ready(row["first"])) <= 1)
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
    data = bodies(root)
    responses, _ = check_bodies(data)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, name=NAME, base=BASE, versions=RELEASES,
                   packageFile=FILE, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-galaxy-collection-") as home:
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
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, upstream_body_sha256=HASHES,
                registry=REGISTRY, file=FILE, package_name=NAME, base=BASE, versions=RELEASES,
                observed_page_only=True, catalog_complete=False, followed_pagination=False,
                unvisited_links=data["versions"]["links"], reported_count=data["versions"]["meta"]["count"],
                cases=inputs, observed=observed, live_registry=False, project_code=False,
                artifact_download=False, tool_execution=False, lock_worker=False, stage=False)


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
                          lookups=report["lookups"], in_memory_requests=len(report["requests"]),
                          observed_page_only=True, catalog_complete=False)))


if __name__ == "__main__":
    main()
