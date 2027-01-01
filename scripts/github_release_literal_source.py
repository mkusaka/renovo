"""Frozen GitHub release adapter -> ordinary lookup -> edit -> fresh replan.

The first row is the exact upstream GraphQL seed. Manager inputs use the
upstream spec literals. Their version trains are explicitly synthetic; no
actual releases, API traffic, local Git writes or repository code execution.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

NODE_SHA = "a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01"
NOW = 1727740800  # 2024-10-01 00:00 UTC
SEED_SPEC = "lib/util/github/graphql/query-adapters/releases-query-adapter.spec.ts"
SPECS = {
    SEED_SPEC: "2f160dd5477cd100cf12bd9151c16efa3cd4195e7a122e35cde06b064c9dbd86",
    "lib/util/github/graphql/index.spec.ts":
        "7045b1df5649f91423463ca9c1399b8b263e0811faf1d53f09550f445bd4dba2",
    "lib/modules/manager/terraform-version/extract.spec.ts":
        "d9e425176e7928874054a221c68509501e0e34cfa11a2aba8c26c93e93a556f4",
    "lib/modules/manager/terragrunt-version/extract.spec.ts":
        "223ac2cdfccfc4e571ba1fda92915104d95f5a322a6fa72aaf96c3042d428913",
    "lib/modules/manager/scalafmt/extract.spec.ts":
        "cd65384bcd96e91a3eb8f68ff3b85807217b04c62a10ed7abf6d1d000341b551",
}
SEED = dict(version="1.2.3", releaseTimestamp="2024-09-24", isDraft=False, isPrerelease=False,
            url="https://example.com", id=123, name="name", description="description")
MANAGERS = (
    ("terraform-version", ".terraform-version", "hashicorp/terraform", "12.0.0\n", "12.0.0"),
    ("terragrunt-version", ".terragrunt-version", "gruntwork-io/terragrunt", "12.0.0\n", "12.0.0"),
    ("scalafmt", ".scalafmt.conf", "scalameta/scalafmt", 'version = "3.8.0"', "3.8.0"),
)
PROFILES = ("stable", "source_prerelease", "allow_prerelease", "young")
PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import * as terraform from './lib/modules/manager/terraform-version/index.ts';
import * as terragrunt from './lib/modules/manager/terragrunt-version/index.ts';
import * as scalafmt from './lib/modules/manager/scalafmt/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {adapter} from './lib/util/github/graphql/query-adapters/releases-query-adapter.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,seed,cases}=JSON.parse(readFileSync(0,'utf8'));
Settings.defaultZone='utc';
Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
await init();
GlobalConfig.set({localDir:process.env.HOME});
const managers={'terraform-version':terraform,'terragrunt-version':terragrunt,scalafmt};
const ds=getDatasourceFor('github-releases');
const getReleases=ds.getReleases.bind(ds);
let query, received, raw;
function configure(packageName,nodes){
  reset();
  query=[]; received=[]; raw=[];
  ds.http.postJson=async(path,opts)=>{
    const {owner,name,cursor,count}=opts.body.variables;
    if(path!=='/graphql'||opts.repository!==packageName||owner+'/'+name!==packageName||
       cursor!==null||count!==100||opts.readOnly!==true||opts.body.query!==adapter.query||
       query.length) throw Error('unexpected release query');
    query.push({packageName,cursor,count});
    // The original index.spec.ts fixture has isPrivate, not isRepoPrivate.
    // Keeping it this way also keeps the upstream response in memory.
    return {body:{data:{repository:{isPrivate:false,payload:{nodes:structuredClone(nodes)}}}}};
  };
  ds.getReleases=async config=>{
    if(config.packageName!==packageName||config.registryUrl!=='https://github.com')
      throw Error('unexpected release scope');
    received.push(config.packageName);
    const r=await getReleases(config); raw.push(structuredClone(r)); return r;
  };
}
function receipt(){
  if(query.length!==1||received.length!==1||raw.length!==1) throw Error('missing release observation');
  return {query:query[0],raw:raw[0]};
}
configure('foo/bar',[seed]);
await ds.getReleases({packageName:'foo/bar',registryUrl:'https://github.com'});
const direct=receipt();
const seedControls=[seed,{...seed,isDraft:true},{...seed,isPrerelease:true}].map(x=>adapter.transform(x));
async function lookup(c,content){
  const {manager,packageFile,packageName,nodes,config}=c;
  configure(packageName,nodes);
  const extracted=await managers[manager].extractPackageFile(content,packageFile);
  if(extracted?.deps?.length!==1) throw Error('unexpected release manifest');
  const dep=extracted.deps[0];
  normalizeDepNames(dep);
  if(dep.packageName!==packageName||dep.datasource!=='github-releases') throw Error('wrong manager');
  const cfg=applyDatasourceDefaultConfig({...getManagerConfig(getConfig(),manager),
    ...dep,...config,manager,packageFile,pinDigests:false});
  const {val,err}=(await lookupUpdates(cfg)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length) throw Error('unexpected release lookup');
  const observed={depName:dep.depName,packageName:dep.packageName,currentValue:dep.currentValue,
    extractVersion:cfg.extractVersion,versioning:val.versioning,ignoreUnstable:cfg.ignoreUnstable,
    currentVersion:val.currentVersion,updates:val.updates.map(u=>({
      version:u.newVersion,value:u.newValue,kind:u.updateType,published:u.releaseTimestamp,
      pending:u.pendingChecks??false,waiting:u.pendingVersions??[]}))};
  return {cfg,observed,result:receipt(),ready:val.updates.filter(u=>!u.pendingChecks)};
}
const rows=[];
for(const c of cases){
  const path=process.env.HOME+'/'+c.packageFile;
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length!==1) throw Error('expected a single ready release for '+c.label);
  const edited=await doAutoReplace({...first.cfg,...first.ready[0],depIndex:0},c.manifest,false);
  if(typeof edited!=='string'||edited===c.manifest) throw Error('missing release edit');
  if(readFileSync(path,'utf8')!==edited) throw Error('literal differs from local fixture');
  const second=await lookup(c,edited);
  if(second.ready.length||JSON.stringify(first.result)!==JSON.stringify(second.result))
    throw Error('replan changed datasource or still has a ready update');
  rows.push({label:c.label,source:first.result,first:first.observed,edited,replan:second.observed});
}
console.log(JSON.stringify({direct,seedControls,rows}));
"""


def sha(data):
    return hashlib.sha256(data).hexdigest()


def cases():
    for manager, filename, repo, manifest, current in MANAGERS:
        for profile in PROFILES:
            config = {}
            if profile == "allow_prerelease":
                config["ignoreUnstable"] = False
            if profile == "young":
                config.update(minimumReleaseAge="3 days", minimumReleaseAgeBuffer="30 minutes")
            nodes = []
            for patch in (4, 3, 2, 1, 0):
                version = ("" if patch == 4 else "v") + current[:-1] + str(patch)
                day = 30 if patch == 2 and profile == "young" else 24 + patch
                nodes.append(dict(SEED, id=123 + patch, version=version,
                                  releaseTimestamp=f"2024-09-{day}T00:00:00Z",
                                  isDraft=patch == 3, isPrerelease=patch == 2 and
                                  profile in ("source_prerelease", "allow_prerelease")))
            yield dict(label=manager + "/" + profile, manager=manager, packageFile=filename,
                       packageName=repo, manifest=manifest, nodes=nodes, config=config)


def expected_raw(repo, nodes):
    def normalize(row):
        tag = row["version"]
        stamp = row["releaseTimestamp"]
        published = stamp[:10] + "T00:00:00.000Z"
        release = dict(version=tag, gitRef=tag, releaseTimestamp=published)
        if row["isPrerelease"]:
            release["isStable"] = False
        return release
    return dict(query=dict(packageName=repo, count=100, cursor=None),
                raw=dict(sourceUrl="https://github.com/" + repo,
                         releases=[normalize(n) for n in nodes if not n["isDraft"]]))


def check(inputs, report):
    require(report["direct"] == expected_raw("foo/bar", [SEED]))
    direct = {k: v for k, v in SEED.items() if k not in ("isPrerelease", "isDraft")}
    direct["releaseTimestamp"] = "2024-09-24T00:00:00.000Z"
    require(report["seedControls"] == [direct, None, dict(direct, isStable=False)])
    for case, row in zip(inputs, report["rows"], strict=True):
        label = case["label"]
        profile = label.split("/")[1]
        repo = case["packageName"]
        name = case["manager"]
        current = next(x[-1] for x in MANAGERS if x[0] == name)
        target = current[:-1] + ("1" if profile in ("source_prerelease", "young") else "2")
        wait = [current[:-1] + "2"] if profile == "young" else []
        require(row["label"] == label and row["source"] == expected_raw(repo, case["nodes"]))
        require(row["edited"] == case["manifest"].replace(current, target))
        for phase, version in (("first", current), ("replan", target)):
            result = row[phase]
            require(result["packageName"] == repo)
            require(result["depName"] == ("scalafmt" if name == "scalafmt" else repo))
            require(result["versioning"] == ("semver" if name == "scalafmt" else "hashicorp"))
            require(result["extractVersion"].startswith("^v(?<version>"))
            require(result["currentValue"] == result["currentVersion"] == version)
            require(result["ignoreUnstable"] is (profile != "allow_prerelease"))
            if phase == "replan" and not wait:
                require(result["updates"] == [])
                continue
            pending = phase == "replan"
            chosen = wait[0] if pending else target
            raw = next(r for r in row["source"]["raw"]["releases"] if r["version"] == "v" + chosen)
            require(result["updates"] == [dict(
                version=chosen, value=chosen, kind="patch", published=raw["releaseTimestamp"],
                pending=pending, waiting=[] if pending else wait)])


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    inputs = list(cases())
    with TemporaryDirectory(prefix="renovo-github-release-source-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}", f"--allow-fs-write={home}",
             "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(dict(seed=SEED, now=NOW, cases=inputs)).encode(),
            capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    result = load(run.stdout)
    check(inputs, result)
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, now=NOW,
                upstream_specs_sha256=SPECS, adapter_fixture=SEED,
                synthetic_release_cases=inputs, observed=result,
                in_memory_graphql_pages=1 + 2 * len(inputs),
                live_registry=False, project_code=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    evidence = capture(args.reference_root.resolve(), args.node.resolve())
    raw = (json.dumps(evidence, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    print(json.dumps(dict(sha256=sha(raw), manager_replays=len(evidence["observed"]["rows"]),
                          mock_pages=evidence["in_memory_graphql_pages"])))


if __name__ == "__main__":
    main()
