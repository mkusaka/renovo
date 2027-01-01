"""Pinned ordinary npm package metadata, selection, local edit and fresh scan.

The two historical bodies are real files in the reference archive. The
package.json files, clock and HTTP cache-control header are controlled.
The worker executes only the pinned source modules, not a package manager,
repository code, lock worker or network transport.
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
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

REGISTRY = "https://registry.npmjs.org"
LOOKUP = "lib/workers/repository/process/lookup/__fixtures__/"
FILES = {"q": "01.json", "coffeelint": "coffeelint.json"}
FIXTURES = {
    "q": "eee25e0e1f2726ecd87d7aefe1b7e2e25630fb37ccf2db5f56e5ccca102eebae",
    "coffeelint": "0581d387c2529573638a31a38eb9b809b288551572a47ab52df7e27af552f3ea",
}
SPECS = {
    "lib/modules/datasource/npm/common.ts":
        "c3a18b027a6d307acfb6bdfb76ca2d530dc51b0b1092c15421db66e682f47f4c",
    "lib/modules/datasource/npm/get.ts":
        "4b390b4d1b8f0e998aac4a4a9439a7dbf7f8e2547e37ed384c2f817ce1252447",
    "lib/modules/datasource/npm/index.ts":
        "f236834d4d56a15c89cadc7254f0a1393a94c67ed64ffe62ede7522a8dbcb91b",
    "lib/modules/datasource/npm/index.spec.ts":
        "45ca5dfd48ab6ca7a00eeda459588291f3a0bbd2046f80e40f179bd57b47f92f",
    "lib/modules/datasource/npm/schema.ts":
        "aace32b4582310330cbce18e3d6487ccf04c118cd1417f387626097ffb8e6eef",
    "lib/modules/manager/npm/extract/common/dependency.ts":
        "c83c0db698afbfee264e1ec5e9b702c215c57d5c8d9b9166d0403714a9a4eb52",
    "lib/modules/versioning/npm/index.ts":
        "6640cf06f1e43709ae5c191ecbb23ed9822d7327f4d1e0b812adad82fc4a6b73",
    "lib/util/timestamp.ts":
        "0381b370041980381cf4b252968079fedf897355c73ad5302200835e57fb3169",
    "lib/modules/manager/npm/extract/common/package-file.ts":
        "5325a41742bb05c74c4684dc5ca0f1ee6d9860a5d5cdfc445decf13fead98c32",
    "lib/modules/manager/npm/update/dependency/index.ts":
        "abf9d507f1d8bd72e09db563ab654c36d9f9efc099336ef1747645e607d6d3e6",
    "lib/workers/repository/process/lookup/index.ts":
        "8d1551273a9fe8a59a35a03b90deaaa2403a0e51fa0cbed76267be140584bed3",
    "lib/workers/repository/process/lookup/filter.ts":
        "d35fdcfa04dc04d671925dd6af25c5f8147b133a2b31ff91f140510c86909c36",
    "lib/workers/repository/process/lookup/filter-checks.ts":
        "5b1bfb2a1931ae132c7a61b9ee562ec80aac0eb6c0806fb2eeb94da493e122c9",
    "lib/util/minimum-release-age.ts":
        "f44e218e1a2f9a0ae2ed7c5e2879da5799ec49b8fb40f78d21e9b764bdc5a179",
    "lib/config/options/index.ts":
        "46790ebd3497e2a10492eba8694e9fd7074fe3cfcea443fc177dcd6d4a11de81",
}
NOW = int(datetime.fromisoformat("2017-07-06T00:00:00+00:00").timestamp())
# With the source's 30 minute buffer the threshold is 23846618s.
# At NOW the 1.16.0 upload has aged 23846617.827s.
AGE = "23844818 seconds"
HEADER = "public, expires=300"
PACKAGE_FILE = "package.json"


def cases():
    for label, q, lint, age, second in (
        ("below-latest", "1.4.0", None, None, 0),
        ("at-latest", "1.4.1", None, None, 0),
        ("above-latest", "2.0.0", None, None, 0),
        ("deprecated-age", None, "1.14.2", "442 days", 0),
        ("current-deprecated", None, "1.15.1", None, 0),
        ("combined-age", "1.4.0", "1.14.2", "442 days", 0),
        ("combined-partial", "1.4.1", "1.15.1", None, 0),
        ("age-before", None, "1.15.7", AGE, 0),
        ("age-after", None, "1.15.7", AGE, 1),
    ):
        doc = {"name": "demo", "private": True}
        if q:
            doc["dependencies"] = {"q": q}
        if lint:
            doc["devDependencies"] = {"coffeelint": lint}
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "combined-partial" else "\n")
        yield dict(label=label, now=NOW + second, config=config, manifest=manifest)


def bodies(root):
    result = {}
    for name, file in FILES.items():
        raw = (root / LOOKUP / file).read_bytes()
        require(sha(raw) == FIXTURES[name])
        body = load(raw)
        require(body["name"] == name)
        for version, entry in body["versions"].items():
            require(entry["name"] == name and entry["version"] == version)
            require(version in body["time"])
        result[name] = body
    return result


def projection(body):
    # Only the fields that determine selection for these unconstrained
    # exact pins. Run the full source a second time to check this subset.
    versions = {version: {k: item[k] for k in ("name", "version", "deprecated") if k in item}
                for version, item in body["versions"].items()}
    dates = {version: body["time"][version] for version in versions}
    return {"name": body["name"], "versions": versions, "time": dates, "dist-tags": body["dist-tags"]}


PROBE = r"""
import {json} from 'node:stream/consumers';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmResponse} from './lib/modules/datasource/npm/schema.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';

const {registry,header,packageFile,originals,compact,cases}=await json(process.stdin);
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const manager='npm', npm=getDatasourceFor('npm'), getReleases=npm.getReleases.bind(npm);
const catalogs={},rows=[];
let requests=0;

async function queryPin(c,dep,bodies){
  reset();
  normalizeDepNames(dep);
  const {depName,packageName,depType,datasource,currentValue}=dep;
  if(!['dependencies','devDependencies'].includes(depType)||depName!==packageName||
     datasource!==manager||!bodies[packageName]||dep.skipReason||dep.lockedVersion)
    throw Error('unsupported declaration '+c.label);
  let query,raw;
  npm.http.getJson=async(url,opts,schema)=>{
    if(query||String(url)!==registry+'/'+packageName||schema!==NpmResponse)
      throw Error('unexpected npm lookup '+c.label);
    requests++;
    query={packageName,url:String(url)};
    return {body:schema.parse(bodies[packageName]),headers:{'cache-control':header}};
  };
  npm.getReleases=async cfg=>{
    if(raw||cfg.registryUrl!==registry||cfg.packageName!==packageName)
      throw Error('unexpected source identity '+c.label);
    const result=await getReleases(cfg);
    if(!result?.tags?.latest||!result.releases?.length||result.isPrivate)
      throw Error('incomplete source response '+c.label);
    raw={tags:result.tags,releases:result.releases.map(r=>({
      version:r.version,published:r.releaseTimestamp,deprecated:r.isDeprecated??null,
    }))};
    return result;
  };
  const config=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),
    {...dep,...c.config,manager,packageFile}));
  config.versioning??=getDefaultVersioning(datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!query||!raw)
    throw Error('incomplete source lookup '+c.label+' '+packageName);
  const receipt={query,raw};
  if(catalogs[packageName]&&!isDeepStrictEqual(catalogs[packageName],receipt))
    throw Error('changed npm selection fields '+c.label);
  catalogs[packageName]=receipt;
  const observed={depName,packageName,depType,datasource,currentValue,
    current:val.currentVersion,currentTimestamp:val.currentVersionTimestamp,
    versioning:val.versioning,respectLatest:policy.respectLatest,
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    maxMajorIncrement:policy.maxMajorIncrement,minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp,pending:u.pendingChecks??false,waiting:u.pendingVersions??[],
      lockOnly:u.isLockfileUpdate??false}))};
  return {dep,observed,ready:val.updates.filter(u=>!u.pendingChecks)};
}

async function scan(c,content,bodies){
  const items=[];
  const file=extractPackageJson(JSON.parse(content),packageFile);
  for(const dep of file.deps) items.push(await queryPin(c,dep,bodies));
  return items;
}

async function cycle(c,bodies) {
  const first=await scan(c,c.manifest,bodies);
  const edits=[];
  let after=c.manifest;
  for(const [depIndex,{dep,ready}] of first.entries()){
    if(ready.length>1) throw Error('multiple ready candidates '+c.label);
    if(!ready.length) continue;
    const {newVersion,newValue,isLockfileUpdate}=ready[0];
    if(!newVersion||newValue!==newVersion||isLockfileUpdate)
      throw Error('not a literal update '+c.label);
    const before=after;
    after=updateDependency({fileContent:before,packageFile,upgrade:{...dep,newVersion,newValue}});
    if(typeof after!=='string'||after===before) throw Error('source update failed '+c.label);
    edits.push({depIndex,after});
  }
  const fresh=await scan(c,after,bodies);
  if(fresh.some(item=>item.ready.length)) throw Error('another ready change '+c.label);
  return {label:c.label,first:first.map(item=>item.observed),edits,after,
          replan:fresh.map(item=>item.observed)};
}

for (const c of cases) {
  mock.timers.setTime(c.now*1000);
  const row=await cycle(c,originals);
  if(!isDeepStrictEqual(row,await cycle(c,compact)))
    throw Error('selection depends on omitted packument metadata '+c.label);
  rows.push(row);
}
console.log(JSON.stringify({requests,catalogs,rows}));
"""


def check_catalog(name, body, receipt):
    require(receipt["query"] == dict(packageName=name, url=REGISTRY + "/" + name))
    raw = receipt["raw"]
    tags = body["dist-tags"]
    require(raw["tags"] == tags and tags["latest"] in body["versions"])
    # Neither observed latest is package-wide deprecated. Only literal
    # non-empty notices flag individual older releases in these bodies.
    require(not body["versions"][tags["latest"]].get("deprecated"))
    expected = [dict(version=version, published=body["time"][version],
                     deprecated=True if entry.get("deprecated") else None)
                for version, entry in body["versions"].items()]
    require(raw["releases"] == expected)


def check_observation(obs, name, dep_type, current, body, fresh):
    require(obs["depName"] == obs["packageName"] == name and obs["depType"] == dep_type)
    require(obs["datasource"] == obs["versioning"] == "npm")
    require(obs["current"] == obs["currentValue"] == current)
    require(obs["currentTimestamp"] == body["time"][current])
    require(obs["respectLatest"] is True and obs["ignoreDeprecated"] is True)
    require(obs["ignoreUnstable"] is True and obs["minimumReleaseAgeBuffer"] == "30 minutes")
    ready = []
    for update in obs["updates"]:
        version = update["version"]
        require(update["value"] == version and version in body["versions"] and version != current)
        require(update["published"] == body["time"][version] and not update["lockOnly"])
        if not update["pending"]:
            ready.append(version)
    require(len(ready) <= (0 if fresh else 1))
    return ready


def check(inputs, compact, report):
    require(len(inputs) == len(report["rows"]) == 9)
    require(report["requests"] == 44)
    require(set(report["catalogs"]) == set(compact))
    for name, body in compact.items():
        check_catalog(name, body, report["catalogs"][name])
    counts = Counter()
    for case, row in zip(inputs, report["rows"], strict=True):
        require(case["label"] == row["label"])
        text = case["manifest"]
        suffix = "\n" if text.endswith("\n") else ""
        doc = load(text)
        owners = [(dep_type, name) for dep_type in ("dependencies", "devDependencies")
                  for name in doc.get(dep_type, {})]
        edits = []
        phases = zip(owners, row["first"], row["replan"], strict=True)
        for index, ((dep_type, name), first, fresh) in enumerate(phases):
            counts[name] += 1
            target = doc[dep_type]
            ready = check_observation(first, name, dep_type, target[name], compact[name], False)
            if ready:
                target[name] = ready[0]
                text = json.dumps(doc, indent=2) + suffix
                edits.append(dict(depIndex=index, after=text))
            check_observation(fresh, name, dep_type, target[name], compact[name], True)
        require(row["edits"] == edits and row["after"] == text)
    require(counts == Counter(q=5, coffeelint=6))


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    originals = bodies(root)
    compact = {key: projection(body) for key, body in originals.items()}
    inputs = list(cases())
    payload = dict(registry=REGISTRY, header=HEADER, packageFile=PACKAGE_FILE,
                   originals=originals, compact=compact, cases=inputs)
    with TemporaryDirectory(prefix="renovo-npm-packument-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    report = load(run.stdout)
    try:
        check(inputs, compact, report)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(report)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, registry=REGISTRY,
                upstream_specs_sha256=SPECS, upstream_packuments_sha256=FIXTURES,
                synthetic_cache_control=HEADER, package_file=PACKAGE_FILE,
                packuments=compact, cases=inputs, observed=report,
                live_registry=False, project_code=False, tool_execution=False, stage=False)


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
    print(json.dumps(dict(sha256=sha(raw), manifests=len(report["rows"]),
                          edits=sum(len(r["edits"]) for r in report["rows"]),
                          in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
