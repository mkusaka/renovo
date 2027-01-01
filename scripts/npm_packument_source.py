"""Pinned ordinary npm package metadata, selection, local edit and fresh scan.

The ordinary, wider and scoped bodies are historical archives. The
package.json files, clock and HTTP cache-control header are controlled.
The worker executes only the pinned source modules, not a package manager,
repository code, lock worker or network transport.
"""
import argparse
from collections import Counter
from collections.abc import Callable
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from typing import NamedTuple

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

REGISTRY = "https://registry.npmjs.org"
LOOKUP = "lib/workers/repository/process/lookup/__fixtures__/"
FIXTURES = {
    "q": "eee25e0e1f2726ecd87d7aefe1b7e2e25630fb37ccf2db5f56e5ccca102eebae",
    "coffeelint": "0581d387c2529573638a31a38eb9b809b288551572a47ab52df7e27af552f3ea",
}
SCOPED = "@types/helmet"
SCOPED_FIXTURES = {
    **FIXTURES,
    SCOPED: "7c32e88ec5595ad860a0a4061415d04a534f8c4d344406f21f935735f2220fc6",
}
FILES = {"q": "01.json", SCOPED: "02.json"}
OWNER_FIXTURES = {
    **FIXTURES,
    "next": "73015804d74a78d33c60fb6e85751f5d67c31f24acb22fd543d0c0a00b360bbc",
    "vue": "ae6880ac6fb7957f5d3283db0a18c113670d048dd88b6c9bbb8e7ba79f819385",
    "webpack": "f31ddd5d0ba64a3f76e384862afd65ad1d1d705e396fc7572c2e71d4bd32365a",
    "typescript": "eeccec1b532e1d1a61903ff6c146eacc597a25b26a40b3a52e7238c4298a65d1",
}
OWNER_COUNTS = Counter(q=4, coffeelint=5, next=5, vue=4, webpack=4, typescript=2)
PREVIOUS = Path(__file__).resolve().parents[1] / "fixtures/npm-packument.reference.json"
PREVIOUS_SHA = "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"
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
SCOPED_SPECS = {
    **SPECS,
    "lib/util/url.ts": "a2f8c2440516e003b7c2b7f0466c7b1ec94d5e13d8efce427dc4b6b240a044cc",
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


def owner_cases():
    now = int(datetime.fromisoformat("2018-09-01T00:00:00+00:00").timestamp())
    # Mix declaration order, age holds and already-current siblings.
    for label, direct, dev, age in (
        ("three-age",
         {"q": "1.4.0", "next": "4.2.2"}, {"coffeelint": "1.14.2"}, "864 days"),
        ("four-reverse",
         {"next": "4.2.2", "vue": "2.5.15"},
         {"webpack": "3.8.0", "coffeelint": "1.15.1"}, None),
        ("five-above-latest",
         {"q": "2.0.0", "next": "4.2.3", "vue": "2.5.13"},
         {"coffeelint": "1.16.0", "webpack": "3.8.0"}, None),
        ("six-age",
         {"q": "1.4.0", "next": "4.2.2", "vue": "2.5.15"},
         {"typescript": "2.9.1", "webpack": "3.8.0", "coffeelint": "1.15.1"}, "45 days"),
        ("six-at-latest",
         {"q": "1.4.1", "next": "4.2.3", "vue": "2.5.16"},
         {"typescript": "3.0.1", "webpack": "3.8.1", "coffeelint": "1.16.0"}, None),
    ):
        doc = dict(name="demo", private=True, dependencies=direct, devDependencies=dev)
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "four-reverse" else "\n")
        yield dict(label=label, now=now, config=config, manifest=manifest)


def scoped_cases():
    # Keep the identity in the manifest and at the datasource separate
    # from the URL spelling of its single scope separator.
    cutoff = "5985054 seconds"  # 479 ms short including the 30 minute buffer
    for label, direct, dev, age, tick in (
        ("scope-dev", {}, {SCOPED: "0.0.34"}, None, 0),
        ("scope-current", {SCOPED: "0.0.35"}, {}, None, 0),
        ("scope-age", {"q": "1.4.0"}, {SCOPED: "0.0.33", "coffeelint": "1.15.1"},
         "90 days", 0),
        ("scope-held", {SCOPED: "0.0.34"}, {"q": "2.0.0"}, "90 days", 0),
        ("scope-at-latest", {"coffeelint": "1.16.0", "q": "1.4.1"},
         {SCOPED: "0.0.35"}, None, 0),
        ("scope-before", {}, {SCOPED: "0.0.34"}, cutoff, 0),
        ("scope-after", {}, {SCOPED: "0.0.34"}, cutoff, 1),
    ):
        doc = dict(name="demo", private=True)
        if direct:
            doc["dependencies"] = direct
        if dev:
            doc["devDependencies"] = dev
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "scope-held" else "\n")
        yield dict(label=label, now=NOW + tick, config=config, manifest=manifest)


class Matrix(NamedTuple):
    fixtures: dict[str, str]
    widths: tuple[int, ...]
    counts: Counter
    manifests: Callable


def matrix(owners, scoped):
    require(not (owners and scoped))
    if scoped:
        return Matrix(SCOPED_FIXTURES, (1, 1, 3, 2, 3, 1, 1),
                      Counter({SCOPED: 7, "q": 3, "coffeelint": 2}), scoped_cases)
    if owners:
        return Matrix(OWNER_FIXTURES, (3, 4, 5, 6, 6), OWNER_COUNTS, owner_cases)
    return Matrix(FIXTURES, (1, 1, 1, 1, 1, 2, 2, 1, 1), Counter(q=5, coffeelint=6), cases)


def bodies(root, *, owners=False, scoped=False):
    result = {}
    fixtures = matrix(owners, scoped).fixtures
    for name, digest in fixtures.items():
        file = FILES.get(name, name + ".json")
        raw = (root / LOOKUP / file).read_bytes()
        require(sha(raw) == digest)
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
    const expected=registry+'/'+packageName.replace('/', '%2F');
    if(query||String(url)!==expected||schema!==NpmResponse)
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
    url = REGISTRY + "/" + name.replace("/", "%2F")
    require(receipt["query"] == dict(packageName=name, url=url))
    raw = receipt["raw"]
    tags = body["dist-tags"]
    require(raw["tags"] == tags and tags["latest"] in body["versions"])
    # No observed latest is package-wide deprecated. Only literal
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


def owner_projection(data):
    # In the wider fixture, store each version and date once. Retain the
    # actual datasource array order and the notices behind its bool flags.
    result = {}
    for name, observation in data["observed"]["catalogs"].items():
        raw = observation["raw"]
        notices = data["deprecation_notices"][name]
        versions, times = {}, {}
        for release in raw["releases"]:
            version = release["version"]
            require(version not in versions)
            item = dict(name=name, version=version)
            if release["deprecated"]:
                item["deprecated"] = notices[version]
            versions[version] = item
            times[version] = release["published"]
        require(set(notices) == {v for v in versions if "deprecated" in versions[v]})
        result[name] = {"name": name, "versions": versions, "time": times,
                        "dist-tags": raw["tags"]}
    return result


def check(inputs, compact, report, *, owners=False, scoped=False):
    expected = matrix(owners, scoped)
    require(len(inputs) == len(report["rows"]) == len(expected.widths))
    require(tuple(len(row["first"]) for row in report["rows"]) == expected.widths)
    require(report["requests"] == 4 * sum(expected.widths))
    require(set(report["catalogs"]) == set(compact))
    for name, body in compact.items():
        check_catalog(name, body, report["catalogs"][name])
    counts = Counter()
    for case, row in zip(inputs, report["rows"], strict=True):
        require(case["label"] == row["label"])
        text = case["manifest"]
        suffix = "\n" if text.endswith("\n") else ""
        doc = load(text)
        pins = [(dep_type, name) for dep_type in ("dependencies", "devDependencies")
                for name in doc.get(dep_type, {})]
        edits = []
        phases = zip(pins, row["first"], row["replan"], strict=True)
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
    require(counts == expected.counts)


def capture(root, node, *, owners=False, scoped=False):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    specs = SCOPED_SPECS if scoped else SPECS
    for path, digest in specs.items():
        require(sha((root / path).read_bytes()) == digest)
    profile = matrix(owners, scoped)
    originals = bodies(root, owners=owners, scoped=scoped)
    compact = {key: projection(body) for key, body in originals.items()}
    inputs = list(profile.manifests())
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
        check(inputs, compact, report, owners=owners, scoped=scoped)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(report)) from exc
    result = dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, registry=REGISTRY,
                  upstream_specs_sha256=specs, upstream_packuments_sha256=profile.fixtures,
                  synthetic_cache_control=HEADER, package_file=PACKAGE_FILE,
                  cases=inputs, observed=report,
                  live_registry=False, project_code=False, tool_execution=False, stage=False)
    if not (owners or scoped):
        return {**result, "packuments": compact}
    prior = PREVIOUS.read_bytes()
    require(sha(prior) == PREVIOUS_SHA)
    original = load(prior)["observed"]["catalogs"]
    require({k: report["catalogs"][k] for k in FIXTURES} == original)
    result.update(schema=2, previous_sha256=PREVIOUS_SHA, deprecation_notices={
        name: {v: item["deprecated"] for v, item in body["versions"].items()
               if "deprecated" in item}
        for name, body in compact.items()
    })
    require(owner_projection(result) == compact)
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    profile = cli.add_mutually_exclusive_group()
    profile.add_argument("--owners", action="store_true", help="observe three to six direct pins")
    profile.add_argument("--scoped", action="store_true", help="observe the scoped archive")
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    result = capture(args.reference_root.resolve(), args.node.resolve(),
                     owners=args.owners, scoped=args.scoped)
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
