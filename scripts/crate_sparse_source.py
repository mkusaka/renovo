"""Replay the pinned Cargo sparse adapter, lookup, literal edit and fresh lookup.

Only the index records come from the historical fixtures. The no-API index
config follows the upstream test. The single-file manifests and clocks are
controlled. No network, Cargo, workspace, lock file or project execution.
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

MANIFEST = "Cargo.toml"
INDEX = "https://index.crates.io/"
REGISTRY = "sparse+" + INDEX.removesuffix("/")  # The lookup trims the default URL before getReleases.
CONFIG = {"dl": "https://static.crates.io/crates"}
SPEC = "lib/modules/datasource/crate/index.spec.ts"
FIXTURES = {
    "amethyst": "6ef8af78e7c608f2c852f0b35e47fe375aa9d02c29d31d0c17eb4d9a54bbee48",
    "sentry": "7a4b0c117f83ad96d14107924ee7489d18e2cb9a4ff5d9b58cc539a439ae1e9e",
}
SUFFIX = {"amethyst": "am/et/amethyst", "sentry": "se/nt/sentry"}
# verify() binds all production TypeScript files. Its archive check does not
# include the tests or index fixtures; pin those independently.
SPEC_SHA = "be219ba229ba98c499e961bfcc58d01476467dfa80ce6f62b7befed7189609c2"
EDGE = int(datetime.fromisoformat("2016-05-30T18:59:40+00:00").timestamp())


def lines(text):
    return [load(line) for line in text.splitlines() if line.strip()]


def bodies(root):
    result = {}
    for name, digest in FIXTURES.items():
        raw = (root / "lib/modules/datasource/crate/__fixtures__" / name).read_bytes()
        require(sha(raw) == digest)
        result[name] = raw.decode()
    return result


def projection(text):
    fields = ("name", "vers", "yanked", "pubtime", "rust_version")
    return "".join(json.dumps({k: r[k] for k in fields if k in r},
                              separators=(",", ":")) + "\n" for r in lines(text))


def cases():
    def case(label, name, value, seconds=None, *, newline=True):
        now = 1727740800  # A fixed clock; no age comparison in undated cases.
        config = {}
        if seconds is not None:
            config["minimumReleaseAge"] = "1 day"
            now = EDGE + seconds
        body = ('[package]\nname = "ordinary-example"\nversion = "1.0.0"\n\n'
                '[dependencies]\n' + name + ' = "' + value + '"  # pinned fixture')
        return dict(label=label, name=name, value=value, now=now, config=config,
                    manifest=body + ("\n" if newline else ""))

    yield case("clean-minor", "amethyst", "=0.9.0")
    yield case("clean-head", "amethyst", "=0.10.0")
    yield case("yanked-current", "amethyst", "=0.10.1")
    yield case("implicit-minor", "amethyst", "0.9.0", newline=False)
    yield case("implicit-head", "amethyst", "0.10.0")
    yield case("published", "sentry", "=0.1.0")
    yield case("fallback-before", "sentry", "=0.1.0", -1)
    yield case("fallback-after", "sentry", "=0.1.0", 0)
    yield case("last-before", "sentry", "=0.1.1", -1)
    yield case("last-after", "sentry", "=0.1.1", 0, newline=False)
    yield case("published-head", "sentry", "=0.1.2")
    yield case("implicit-in-range", "sentry", "0.1.0")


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
import {RegistryConfig} from './lib/modules/datasource/crate/schema.ts';
import {extractPackageFile} from './lib/modules/manager/cargo/index.ts';
import {api as versioning} from './lib/modules/versioning/cargo/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,config,index,suffix,packageFile,originals,compact,cases}=await json(process.stdin);
const manager='cargo', file=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const crate=getDatasourceFor('crate'), getReleases=crate.getReleases.bind(crate);
const catalogs={},rows=[];
let requests=0;

async function lookup(c,content,payload){
  reset();
  const result=await extractPackageFile(content,packageFile);
  if(result?.deps.length!==1||result.lockFiles?.length||result.packageRules?.length)
    throw Error('not a single unlocked root '+c.label);
  const [dep]=result.deps;
  normalizeDepNames(dep);
  const {depName,packageName,depType,datasource,currentValue}=dep;
  if(packageName!==c.name||depName!==packageName||depType!=='dependencies'||
     datasource!=='crate'||dep.registryUrls?.length||dep.skipReason||dep.lockedVersion)
    throw Error('unexpected crate declaration '+c.label);
  const calls=[];
  let observed;
  crate.http.getText=async url=>{
    calls.push(String(url));
    if(String(url)!==index+suffix[packageName]) throw Error('incorrect index path '+c.label);
    return {body:payload};
  };
  crate.http.getJson=async (url,schema)=>{
    calls.push(String(url));
    if(String(url)!==index+'config.json'||schema!==RegistryConfig)
      throw Error('unexpected crate request '+c.label);
    return {body:schema.parse(config)};
  };
  crate.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==packageName)
      throw Error('incorrect source identity '+c.label);
    const source=await getReleases(cfg);
    if(!source?.releases?.length||source.sourceUrl||source.homepage)
      throw Error('missing index records or unexpected API metadata '+c.label);
    observed=structuredClone(source);
    return source;
  };
  const base=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),
    {...dep,...c.config,manager,packageFile}));
  base.versioning??=getDefaultVersioning(datasource);
  const policy=await applyPackageRules(base,'pre-lookup');
  const effectiveStrategy=resolveRangeStrategy(policy);
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed||
     !isDeepStrictEqual(calls,[index+suffix[packageName],index+'config.json']))
    throw Error('incomplete crate lookup '+JSON.stringify({label:c.label,calls,
      skip:val?.skipReason,warnings:val?.warnings}));
  const receipt={calls,registry,source:observed};
  if(catalogs[packageName]&&!isDeepStrictEqual(catalogs[packageName],receipt))
    throw Error('index observation changed '+c.label);
  catalogs[packageName]=receipt;
  requests+=calls.length;
  const current=val.currentVersion;
  const row={depName,packageName,depType,datasource,currentValue,current,
    currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    configuredStrategy:policy.rangeStrategy,effectiveStrategy,
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

async function cycle(c,payload){
  writeFileSync(file,c.manifest);
  const first=await lookup(c,c.manifest,payload);
  if(first.ready.length>1) throw Error('multiple ready changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    if(!upgrade.newVersion||!upgrade.newValue) throw Error('no manifest requirement '+c.label);
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(file,'utf8')!==after) throw Error('literal differs from local file '+c.label);
  const fresh=await lookup(c,after,payload);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  return {label:c.label,first:first.row,after,replan:fresh.row};
}

for(const c of cases){
  mock.timers.setTime(c.now*1000);
  const row=await cycle(c,originals[c.name]);
  if(!isDeepStrictEqual(row,await cycle(c,compact[c.name])))
    throw Error('selection relies on other line fields '+c.label);
  rows.push(row);
}
console.log(JSON.stringify({requests,catalogs,rows}));
"""


def expected_catalog(name, text):
    releases = []
    for row in lines(text):
        require(row["name"] == name and type(row["yanked"]) is bool)
        release = dict(version=row["vers"])
        if row["yanked"]:
            release["isDeprecated"] = True
        if "rust_version" in row:
            release["constraints"] = {"rust": [row["rust_version"]]}
        if "pubtime" in row:
            # The sparse records, where dated, use whole-second UTC timestamps.
            require(datetime.fromisoformat(row["pubtime"]).timestamp().is_integer())
            release["releaseTimestamp"] = row["pubtime"].removesuffix("Z") + ".000Z"
        releases.append(release)
    return dict(calls=[INDEX + SUFFIX[name], INDEX + "config.json"], registry=REGISTRY,
                source=dict(dependencyUrl="https://crates.io/crates/" + name, releases=releases))


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def check_observation(case, observation, current, releases):
    require(observation["depName"] == observation["packageName"] == case["name"])
    require(observation["depType"] == "dependencies" and observation["datasource"] == "crate")
    require(observation["versioning"] == "cargo" and observation["currentValue"] == current)
    require(observation["configuredStrategy"] == "auto")
    require(observation["effectiveStrategy"] == "update-lockfile")
    require(observation["ignoreDeprecated"] and observation["ignoreUnstable"])
    require(observation["minimumReleaseAgeBuffer"] == "30 minutes")
    version = observation["current"]
    require(observation["currentSatisfies"] and version in releases)
    if current.startswith("="):
        require(current == "=" + version)
    if observation["currentTimestamp"] is not None:
        require(observation["currentTimestamp"] == releases[version].get("releaseTimestamp"))
    for update in observation["updates"]:
        release = releases[update["version"]]
        require(not release.get("isDeprecated"))
        require(update["published"] == release.get("releaseTimestamp"))
        if not update["lockOnly"]:
            require(update["value"] == ("=" if current.startswith("=") else "") + update["version"])


def check(inputs, compact, report):
    require(inputs == list(cases()) and len(inputs) == 12)
    require(set(compact) == set(FIXTURES))
    require(report["requests"] == 2 * 2 * 2 * len(inputs))  # index + config, two scans, two forms
    require(report["catalogs"] == {n: expected_catalog(n, text) for n, text in compact.items()})
    for case, row in zip(inputs, report["rows"], strict=True):
        name = case["name"]
        releases = report["catalogs"][name]["source"]["releases"]
        by_version = {r["version"]: r for r in releases}
        require(len(by_version) == len(releases) == {"amethyst": 19, "sentry": 3}[name])
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["value"]
        check_observation(case, row["first"], current, by_version)
        edited = case["manifest"]
        if edits := ready(row["first"]):
            before = f'{name} = "{current}"'
            current = edits[0]["value"]
            require(edited.count(before) == 1)
            edited = edited.replace(before, f'{name} = "{current}"')
        require(row["after"] == edited and not ready(row["replan"]))
        check_observation(case, row["replan"], current, by_version)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    require(sha((root / SPEC).read_bytes()) == SPEC_SHA)
    originals = bodies(root)
    compact = {name: projection(records) for name, records in originals.items()}
    inputs = list(cases())
    payload = dict(registry=REGISTRY, config=CONFIG, index=INDEX, suffix=SUFFIX,
                   packageFile=MANIFEST, originals=originals, compact=compact, cases=inputs)
    with TemporaryDirectory(prefix="renovo-crate-sparse-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={Path(home) / MANIFEST}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    observed = load(run.stdout)
    try:
        check(inputs, compact, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA,
                upstream_sparse_sha256=FIXTURES, upstream_spec_sha256=SPEC_SHA,
                controlled_config=CONFIG, package_file=MANIFEST, records=compact,
                cases=inputs, observed=observed,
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
    print(json.dumps(dict(sha256=sha(raw), cases=len(report["rows"]),
                          edits=sum(len(ready(r["first"])) for r in report["rows"]),
                          in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
