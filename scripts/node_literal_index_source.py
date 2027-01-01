"""Run two real Node literal managers against the finite supplied distribution index.

No live registry, source project, package installation, credentials or Git
operations. Each lookup crosses the original datasource, schema and version
policy with only the index transport and cache replaced by in-memory values.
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
from original_node_index_native import WITNESS, observations
from original_node_index_source import FIXTURE, INDEX_SHA, REGISTRY, TRAIN, RECENCY, STABILITY

NODE_SHA = "a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01"
SPECS = {
    "lib/modules/manager/nvm/extract.spec.ts":
        "77b8f0d01efc6e5e92a46bde3e36fb0c62df5fdf65955e89bbe2657c26a891a1",
    "lib/modules/manager/nodenv/extract.spec.ts":
        "df0ba919734338730d74f91dc7b209737df7e19c5d9978ffd46d3b823588eab7",
}
PROFILES = (
    ("stable", FIXTURE, "14.15.0"),
    ("unstable_current", FIXTURE, "16.0.0"),
    ("allow_unstable", FIXTURE, "14.15.0"),
    ("v_pin", TRAIN, "v24.19.0"),
    ("latest_not_lts", STABILITY, "24.19.0"),
    ("latest_recent", RECENCY, "24.19.0"),
)

PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {NodeReleases} from './lib/modules/datasource/node-version/schema.ts';
import * as nvm from './lib/modules/manager/nvm/index.ts';
import * as nodenv from './lib/modules/manager/nodenv/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,registry,indexes,cases}=JSON.parse(readFileSync(0,'utf8'));
Settings.defaultZone='utc';
Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
await init();
GlobalConfig.set({localDir:process.env.HOME});
const managers={nvm,nodenv};
const ds=getDatasourceFor('node-version');
const getReleases=ds.getReleases.bind(ds);
const source={},rows=[];
let pages=0;
async function lookup(c,content){
  reset();
  const {manager,packageFile,index,config}=c;
  const requests=[],responses=[],caches=[];
  ds.cached=async(opts,fn)=>{
    if(opts.key!==registry||opts.fallback!==true||caches.length) throw Error('wrong index cache');
    caches.push(opts.key);
    return await fn({});
  };
  ds.http.getJson=async(url,opts,schema)=>{
    if(String(url)!==registry+'/index.json'||schema!==NodeReleases||requests.length)
      throw Error('unexpected Node lookup');
    requests.push(String(url));
    pages++;
    return {body:schema.parse(JSON.parse(indexes[index]))};
  };
  ds.getReleases=async cfg=>{
    if(cfg.packageName!=='node'||cfg.registryUrl!==registry) throw Error('unexpected Node package');
    const response=await getReleases(cfg);
    responses.push(structuredClone(response));
    return response;
  };
  const extracted=await managers[manager].extractPackageFile(content,packageFile);
  if(extracted?.deps?.length!==1) throw Error('unexpected Node declaration');
  const dep=extracted.deps[0];
  normalizeDepNames(dep);
  if(dep.packageName!=='node'||dep.datasource!=='node-version') throw Error('wrong Node dependency');
  const cfg=applyDatasourceDefaultConfig({...getManagerConfig(getConfig(),manager),
    ...dep,...config,manager,packageFile});
  const {val,err}=(await lookupUpdates(cfg)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length) throw Error('unexpected Node result '+c.label);
  if(requests.length!==1||responses.length!==1||caches.length!==1) throw Error('missing Node page');
  if(index in source && JSON.stringify(source[index])!==JSON.stringify(responses[0]))
    throw Error('Node index projection changed across lookups');
  source[index]=responses[0];
  const observed={depName:dep.depName,packageName:dep.packageName,currentValue:dep.currentValue,
    versioning:val.versioning,ignoreUnstable:cfg.ignoreUnstable,currentVersion:val.currentVersion,
    updates:val.updates.map(u=>({
      version:u.newVersion,value:u.newValue,kind:u.updateType,published:u.releaseTimestamp,
      pending:u.pendingChecks??false,waiting:u.pendingVersions??[]}))};
  return {cfg,observed,ready:val.updates.filter(u=>!u.pendingChecks)};
}
for(const c of cases){
  const path=process.env.HOME+'/'+c.packageFile;
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length!==1) throw Error('need a single edit '+c.label+JSON.stringify(first.observed));
  const edited=await doAutoReplace({...first.cfg,...first.ready[0],depIndex:0},c.manifest,false);
  if(typeof edited!=='string'||edited===c.manifest||readFileSync(path,'utf8')!==edited)
    throw Error('unobserved Node edit '+c.label);
  const second=await lookup(c,edited);
  if(second.ready.length) throw Error('fresh Node lookup still has ready update '+c.label);
  rows.push({label:c.label,first:first.observed,edited,replan:second.observed});
}
console.log(JSON.stringify({source,rows,pages}));
"""


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def profiles():
    for manager, filename in (("nvm", ".nvmrc"), ("nodenv", ".node-version")):
        for profile, index, current in PROFILES:
            config = {}
            if profile == "allow_unstable":
                config.update(ignoreUnstable=False, separateMajorMinor=False)
            if profile == "latest_recent":
                config.update(minimumReleaseAge="3 days", minimumReleaseAgeBuffer="30 minutes")
            manifest = current + "\n"
            if manager == "nvm" and profile == "v_pin":
                # Upstream's comment example with the archived Node train's starting value.
                manifest = ("# This is a comment\n" + current +
                            " # This is an inline comment\n# This is another comment")
            yield dict(label=manager + "/" + profile, manager=manager, packageFile=filename,
                       manifest=manifest, current=current, index=index, config=config)


def check(record, inputs, result):
    require(result["source"] == record["source_datasource"])
    require(result["pages"] == 2 * len(inputs) == 24)
    for candidate, row in zip(inputs, result["rows"], strict=True):
        label = candidate["label"]
        require(row["label"] == label)
        for phase in (row["first"], row["replan"]):
            require(phase["depName"] == phase["packageName"] == "node")
            require(phase["versioning"] == "node")
            require(phase["ignoreUnstable"] is candidate["config"].get("ignoreUnstable", True))
        release_by_version = {value["version"]: value
                              for value in result["source"][candidate["index"]]["releases"]}
        before = row["first"]
        after = row["replan"]
        require(candidate["current"] == before["currentValue"])
        require(before["currentVersion"] in release_by_version)
        ready, = (u for u in before["updates"] if not u["pending"])
        require(ready["version"] == after["currentVersion"])
        require(ready["value"] == after["currentValue"])
        require(row["edited"] == candidate["manifest"].replace(before["currentValue"], ready["value"]))
        require(all(u["pending"] for u in after["updates"]))
        for update in before["updates"] + after["updates"]:
            require(update["published"] == release_by_version[update["version"]]["releaseTimestamp"])
            require(all(value in release_by_version for value in update["waiting"]))


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    record, indexes, _ = observations(root)
    inputs = list(profiles())
    payload = dict(now=record["now"], registry=REGISTRY, indexes=indexes, cases=inputs)
    with TemporaryDirectory(prefix="renovo-node-literal-source-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={home}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    result = load(run.stdout)
    try:
        check(record, inputs, result)
    except (ValueError, KeyError, TypeError) as exc:
        # Retain the fixed-fixture decisions in the failure log. No uncertain
        # observation can become an accepted native comparison by omission.
        raise ValueError(json.dumps(dict(pages=result.get("pages"), rows=result.get("rows")))) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, now=record["now"],
                upstream_specs_sha256=SPECS, upstream_index_sha256=INDEX_SHA,
                node_index_witness_sha256=WITNESS, index_sha256=record["body_sha256"],
                synthetic_catalogs=record["synthetic_catalogs"], cases=inputs, observed=result,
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
                          in_memory_pages=evidence["observed"]["pages"])))


if __name__ == "__main__":
    main()
