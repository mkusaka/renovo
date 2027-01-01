"""Offline GitHub Actions runtime inputs through the real release worker.

One manager, three setup actions. Tags are extracted and preserved; only
the runtime input gets an in-memory releases response and an update.
No workflow activation, network query, runtime installation or Git write.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from actions_runtime_oracle import FILE, workflow
from compare import REVISION, load, require
from github_release_literal_source import (
    NODE_SHA, NOW, PROFILES, SEED, SEED_SPEC, SPECS, expected_raw, sha,
)
from groups_oracle import verify

SOURCES = {
    SEED_SPEC: SPECS[SEED_SPEC],
    "lib/modules/datasource/common.ts":
        "2e6a3ca9fcf13001eeb1be92b8b75eb6da190d5cd9d3d444714ddc669d318c72",
    "lib/modules/datasource/index.ts":
        "46d3257001a6197b097832ac08e94b9583991301cfbff4c643fad9000f909ed8",
    "lib/util/github/graphql/index.spec.ts": SPECS["lib/util/github/graphql/index.spec.ts"],
    "lib/modules/manager/github-actions/extract.spec.ts":
        "b513562dfbe9eeb8597e34dce338a2b51e6d0111f16d3817c5124c68cccf8ca1",
    "lib/modules/manager/github-actions/known-actions/github-releases.ts":
        "093a41b3786d09d9c78338d6fbeee83091c7a6078b861cae6bb87b6487352d21",
    "lib/modules/manager/github-actions/known-actions/utils.ts":
        "3d275a82a66050c7ef92354be7b49d9ee263b6bc628b1b79c0e833c82a1be269",
    "lib/data/node-js-schedule.json":
        "50fe35a4df02398f741fdffbc666aceca323fcdb7f46d05af93145bf610d0049",
}
PINS = {"node": ("20.0.0", 1), "go": ("1.23.1", 123), "python": ("3.11.4", 2)}
EXTRACT_VERSION = r"^(?<version>\d+\.\d+\.\d+)(-\d+)?$"

PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import {adapter} from './lib/util/github/graphql/query-adapters/releases-query-adapter.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {now,packageFile,cases}=JSON.parse(readFileSync(0,'utf8'));
Settings.defaultZone='utc';
Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
await init();
GlobalConfig.set({localDir:process.env.HOME});
const manager='github-actions', ds=getDatasourceFor('github-releases');
const getReleases=ds.getReleases.bind(ds);
const rows=[];
let pages=0;
async function lookup(c,content){
  memory.init();
  const key=buildCacheKey(manager,actionsLockFile), missing=Promise.resolve({type:'missing'});
  memory.set(key,missing);
  const {packageName,nodes,config}=c;
  const requests=[],releases=[];
  // Exercise the original fetcher, adapter, extraction and version selection.
  // Only the transport response is a fixture. No lookup of the sibling tag.
  ds.http.postJson=async(path,opts)=>{
    const {owner,name,cursor,count}=opts.body.variables;
    if(path!=='/graphql'||opts.repository!==packageName||owner+'/'+name!==packageName||
       cursor!==null||count!==100||opts.readOnly!==true||opts.body.query!==adapter.query||
       requests.length) throw Error('unexpected actions release query');
    requests.push({packageName,cursor,count});
    pages++;
    const payload={nodes:structuredClone(nodes),pageInfo:{hasNextPage:false,endCursor:null}};
    return {body:{data:{repository:{isPrivate:false,payload}}}};
  };
  ds.getReleases=async cfg=>{
    if(cfg.packageName!==packageName||cfg.registryUrl!=='https://github.com'||releases.length)
      throw Error('unexpected actions release domain');
    const r=await getReleases(cfg);
    releases.push(structuredClone(r));
    return r;
  };
  const extracted=await extractPackageFile(content,packageFile,{});
  if(memory.get(key)!==missing||extracted?.deps?.length!==2||
     extracted.deps.some(d=>d.skipReason||d.enabled===false))
    throw Error('expected action and input');
  for(const dep of extracted.deps) normalizeDepNames(dep);
  const [tag,input]=extracted.deps;
  if(tag.depType!=='action'||tag.datasource!=='github-tags'||input.depType!=='uses-with'||
     input.datasource!=='github-releases'||input.packageName!==packageName)
    throw Error('unexpected setup context');
  const declarations=extracted.deps.map(({depName,packageName,datasource,depType,currentValue,versioning,extractVersion})=>
    ({depName,packageName,datasource,depType,currentValue,versioning,extractVersion}));
  const cfg=applyDatasourceDefaultConfig({...getManagerConfig(getConfig(),manager),
    ...input,...config,manager,packageFile,pinDigests:false});
  const {val,err}=(await lookupUpdates(cfg)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||requests.length!==1||releases.length!==1)
    throw Error('unexpected runtime lookup '+c.label);
  const observed={declarations,currentVersion:val.currentVersion,versioning:val.versioning,
    ignoreUnstable:cfg.ignoreUnstable,updates:val.updates.map(u=>({
      version:u.newVersion,value:u.newValue,kind:u.updateType,published:u.releaseTimestamp,
      pending:u.pendingChecks??false,waiting:u.pendingVersions??[]}))};
  return {cfg,observed,source:{query:requests[0],raw:releases[0]},
          ready:val.updates.filter(u=>!u.pendingChecks)};
}

const path=process.env.HOME+'/'+packageFile;
for(const c of cases){
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length!==1) throw Error('expected one ready runtime '+c.label);
  const edited=await doAutoReplace({...first.cfg,...first.ready[0],depIndex:1},c.manifest,false);
  if(typeof edited!=='string'||edited===c.manifest||readFileSync(path,'utf8')!==edited)
    throw Error('unexpected temporary workflow edit '+c.label);
  const second=await lookup(c,edited);
  if(second.ready.length||JSON.stringify(first.source)!==JSON.stringify(second.source))
    throw Error('changed runtime response or unexpected replan '+c.label);
  rows.push({label:c.label,source:first.source,first:first.observed,edited,replan:second.observed});
}
console.log(JSON.stringify({pages,rows}));
"""


def bump(pin, delta):
    line, patch = pin.rsplit(".", 1)
    return f"{line}.{int(patch) + delta}"


def cases():
    for runtime, (pin, build) in PINS.items():
        for profile in PROFILES:
            cfg = {}
            if profile == "allow_prerelease":
                cfg["ignoreUnstable"] = False
            if profile == "young":
                cfg.update(minimumReleaseAge="3 days", minimumReleaseAgeBuffer="30 minutes")
            # Includes the current, one plain fallback, two decimal builds, a
            # draft and two spellings rejected by the setup action's regex.
            nodes = []
            for n in (5, 4, 3, 2, 1, 0):
                suffix = {4: "-rc", 3: "-10", 2: f"-{build}"}.get(n, "")
                tag = ("v" if n == 5 else "") + bump(pin, n) + suffix
                day = 30 if n == 2 and profile == "young" else 24 + n
                nodes.append(dict(SEED, id=123 + n, version=tag,
                                  releaseTimestamp=f"2024-09-{day}T00:00:00Z",
                                  isDraft=n == 3, isPrerelease=n == 2 and
                                  profile in ("source_prerelease", "allow_prerelease")))
                if n == 2:
                    # A different build of the same numeric version. It has
                    # an older date and no prerelease flag. Its suffix sorts
                    # above the first for Node, below it for Go and Python.
                    other = 2 if build == 1 else build - 1
                    nodes.append(dict(SEED, id=120, version=f"{bump(pin, n)}-{other}",
                                      releaseTimestamp="2024-09-25T00:00:00Z"))
            yield dict(label=runtime + "/" + profile, packageName=f"actions/{runtime}-versions",
                       manifest=workflow(runtime, pin), config=cfg, nodes=nodes)


def check(inputs, report):
    require(len(report["rows"]) == 12 and report["pages"] == 24)
    for case, row in zip(inputs, report["rows"], strict=True):
        runtime, profile = case["label"].split("/")
        current, build = PINS[runtime]
        require(row["label"] == case["label"])
        require(row["source"] == expected_raw(case["packageName"], case["nodes"]))
        latest = bump(current, 2)
        aliases = [r for r in row["source"]["raw"]["releases"]
                   if r["version"].startswith(latest + "-")]
        require(len(aliases) == 2 and aliases[0]["version"] == f"{latest}-{build}")
        require(aliases[0]["releaseTimestamp"] > aliases[1]["releaseTimestamp"])
        require("isStable" not in aliases[1])
        target = bump(current, 1) if profile in ("source_prerelease", "young") else latest
        require(row["edited"] == workflow(runtime, target))
        tag = "actions/setup-" + runtime
        mode = "node" if runtime == "node" else "npm"
        pending = [latest] if profile == "young" else []
        for phase, version in (("first", current), ("replan", target)):
            result = row[phase]
            require(result["declarations"] == [
                dict(depName=tag, packageName=tag, datasource="github-tags", depType="action",
                     currentValue="v5", versioning="github-actions"),
                dict(depName=runtime, packageName=case["packageName"], datasource="github-releases",
                     depType="uses-with", currentValue=version, versioning=mode, extractVersion=EXTRACT_VERSION),
            ])
            require(result["currentVersion"] == version and result["versioning"] == mode)
            require(result["ignoreUnstable"] is (profile != "allow_prerelease"))
            if phase == "replan" and not pending:
                require(result["updates"] == [])
                continue
            waiting = phase == "replan"
            chosen = latest if waiting else target
            raw = f"{chosen}-{build}" if chosen == latest else chosen
            release = next(r for r in row["source"]["raw"]["releases"] if r["version"] == raw)
            require(result["updates"] == [dict(
                version=chosen, value=chosen, kind="patch", published=release["releaseTimestamp"],
                pending=waiting, waiting=[] if waiting else pending)])


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SOURCES.items():
        require(sha((root / path).read_bytes()) == digest)
    inputs = list(cases())
    require(FILE == ".github/workflows/runtime.yml")
    with TemporaryDirectory(prefix="renovo-runtime-literals-") as home:
        fixture = Path(home) / FILE
        fixture.parent.mkdir(parents=True)
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={fixture}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(dict(now=NOW, packageFile=FILE, cases=inputs)).encode(),
            capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    result = load(run.stdout)
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, now=NOW,
                sources_sha256=SOURCES, adapter_fixture=SEED, package_file=FILE,
                synthetic_cases=inputs, observed=result, tag_lookup=False,
                live_registry=False, workflow_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path, help="New capture; use as evidence only on exit 0")
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    evidence = capture(args.reference_root.resolve(), args.node.resolve())
    raw = (json.dumps(evidence, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    # Keep any observed mismatch in the caller's local capture for diagnosis.
    check(evidence["synthetic_cases"], evidence["observed"])
    print(json.dumps(dict(sha256=sha(raw), setup_replays=len(evidence["observed"]["rows"]),
                          mock_pages=evidence["observed"]["pages"])))


if __name__ == "__main__":
    main()
