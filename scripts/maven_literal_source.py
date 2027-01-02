"""Ordinary pinned Maven metadata, lookup, literal replacement and fresh replay.

Retain the previously observed synthetic Maven coordinate and POM response
recipe; no live registry, solver, build, downloaded package or project code.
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
from maven_review_oracle import NOW, PACKAGE, case, pom, reseal

FILE = "pom.xml"
ROOT = ("<project><modelVersion>4.0.0</modelVersion>\n"
        "<groupId>org.example</groupId><artifactId>app</artifactId><version>0.1.0</version>\n"
        "<dependencies><dependency><groupId>org.example</groupId><artifactId>fixture</artifactId>"
        "<version>{current}</version></dependency></dependencies></project>\n")


def cases():
    old = pom("1.0.0", "not_upgrade", 1000)
    for label, entries, age, current in (
        ("existing", [old], 90, "1.0.0"),
        ("before", [old, pom("1.0.1", "release_too_young", 99)], 90, "1.0.0"),
        ("boundary", [old, pom("1.0.1", "eligible", 100)], 90, "1.0.0"),
        ("after", [old, pom("1.0.1", "eligible", 101)], 90, "1.0.0"),
        ("pending-higher", [old, pom("1.0.1", "eligible", 100),
                            pom("1.0.2", "release_too_young", 99)], 90, "1.0.0"),
        ("same-line", [old, pom("1.0.1", "eligible", 101),
                        pom("1.1.0", "eligible", 100)], 90, "1.0.0"),
        ("major", [old, pom("2.0.0", "eligible", 100)], 90, "1.0.0"),
        ("missing-higher", [old, pom("1.0.1", "eligible", 100),
                            pom("1.0.2", "not_found", status=404)], 90, "1.0.0"),
        ("missing-only", [old, pom("1.0.1", "not_found", status=404)], 90, "1.0.0"),
        ("age-disabled", [old, pom("1.0.1", "eligible", 1)], 0, "1.0.0"),
        ("current-latest", [old, pom("1.0.1", "not_upgrade", 100)], 90, "1.0.1"),
        ("missing-required", [old, pom("1.0.1", "missing_timestamp")], 90, "1.0.0"),
    ):
        item = case(label, entries, current=current, age=age, buffer=10)
        request = item["request"]
        request["manifest"]["body"] = ROOT.format(current=current)
        reseal(request)
        yield item


PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {MAVEN_REPO} from './lib/modules/datasource/maven/common.ts';
import {HttpError} from './lib/util/http/index.ts';
import {extractAllPackageFiles} from './lib/modules/manager/maven/extract.ts';
import {updateDependency} from './lib/modules/manager/maven/update.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';

const {now,cases}=JSON.parse(readFileSync(0,'utf8'));
const file='pom.xml',dest=process.env.HOME+'/'+file;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const ds=getDatasourceFor('maven'), getReleases=ds.getReleases.bind(ds);
const rows=[];
async function lookup(c,manifest){
  reset();
  writeFileSync(dest,manifest);
  const request=c.request;
  const managerConfig=getManagerConfig(getConfig(),'maven');
  const extracted=(await extractAllPackageFiles(managerConfig,[file]));
  if(extracted.length!==1||extracted[0].deps.length!==1) throw Error('unexpected Maven extraction '+c.label);
  const {deps,...fileConfig}=extracted[0];
  const [dep]=deps;normalizeDepNames(dep);
  if(dep.depName!==request.metadata.package||dep.packageName!==request.metadata.package||
      dep.skipReason||dep.datasource!=='maven'||dep.lockedVersion||dep.currentDigest||
      JSON.stringify(dep.registryUrls)!==JSON.stringify([MAVEN_REPO]))
    throw Error('unexpected Maven owner '+c.label);
  const expected=new Map(request.poms.map(p=>[p.endpoint,p]));
  let seen=[],catalog,lookups=0;
  ds.http={hostType:'maven',getText:async url=>{
    seen.push(url);
    if(url===request.metadata.endpoint)return {authorization:false,body:request.metadata.body,headers:{}};
    const p=expected.get(url);
    if(!p)throw Error('unexpected Maven fixture request '+url);
    if(p.status!==200){
      const error=new HttpError('fixed POM response',{},{});error.response={statusCode:p.status};throw error;
    }
    return {authorization:false,body:p.body,headers:p.last_modified===null?{}:{'last-modified':p.last_modified}};
  }};
  ds.getReleases=async cfg=>{
    if(cfg.packageName!==request.metadata.package||cfg.registryUrl!==MAVEN_REPO)
      throw Error('wrong Maven catalog '+JSON.stringify(cfg));
    lookups++;
    const result=await getReleases(cfg);
    catalog=structuredClone(result);
    return result;
  };
  const t=request.trusted;
  const base=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,{...fileConfig,...dep,
    manager:'maven',packageFile:file,separateMajorMinor:false,
    minimumReleaseAge:t.minimum_release_age_seconds+' seconds',
    minimumReleaseAgeBuffer:t.minimum_release_age_buffer_seconds+' seconds',
    minimumReleaseAgeBehaviour:'timestamp-required'}));
  base.versioning??=getDefaultVersioning(base.datasource);
  const {val,err}=(await lookupUpdates(base)).unwrap();
  if(err||!val||val.skipReason||lookups!==1||!catalog?.releases?.length||
      !seen.includes(request.metadata.endpoint)||seen.some(url=>url!==request.metadata.endpoint&&!expected.has(url)))
    throw Error('incomplete Maven lookup '+JSON.stringify({label:c.label,lookups,seen,val,err}));
  const updates=val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
    timestamp:u.releaseTimestamp??null,pending:u.pendingChecks??false,waiting:u.pendingVersions??[],
    lockOnly:u.isLockfileUpdate??false}));
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==dep.currentValue);
  return {base,ready,row:{depName:dep.depName,packageName:dep.packageName,manager:base.manager,
    datasource:base.datasource,currentValue:dep.currentValue,current:val.currentVersion,
    versioning:base.versioning,strategy:resolveRangeStrategy(base),catalog,seen,updates,warnings:val.warnings}};
}
for(const c of cases){
 const before=c.request.manifest.body;
 const first=await lookup(c,before);
 if(first.ready.length>1)throw Error('multiple ready Maven changes '+c.label);
 let after=before;
 if(first.ready.length){
   after=updateDependency({fileContent:before,upgrade:{...first.base,...first.ready[0]}});
   if(typeof after!=='string'||after===before)throw Error('no Maven literal change '+c.label);
 }
 const fresh=await lookup(c,after);
 if(fresh.ready.length)throw Error('Maven replan still ready '+c.label);
 rows.push({label:c.label,first:first.row,after,fresh:fresh.row});
}
console.log(JSON.stringify({rows}));
"""


def ready(row):
    return [u for u in row["updates"] if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def verify_rows(inputs, rows):
    require(len(inputs) == len(rows) == 12)
    for c, row in zip(inputs, rows, strict=True):
        require(c["label"] == row["label"])
        request = c["request"]
        source = dict((v, (rejected, epoch, greater, pending)) for v, rejected, epoch, greater, pending in c["source"])
        current = c["current"]
        for phase in ("first", "fresh"):
            observed = row[phase]
            require(observed["depName"] == observed["packageName"] == PACKAGE)
            require(observed["manager"] == observed["datasource"] == observed["versioning"] == "maven")
            require(observed["currentValue"] == observed["current"] == current)
            require(observed["strategy"] == "replace" and not observed["warnings"])
            require([r["version"] for r in observed["catalog"]["releases"]] == list(source))
            for update in observed["updates"]:
                require(update["value"] == update["version"] and not update["lockOnly"])
                rejected, epoch, _, pending = source[update["version"]]
                require(not rejected and update["pending"] == pending)
                timestamp = None if epoch is None else datetime.fromtimestamp(epoch, timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")
                require(update["timestamp"] == timestamp)
                require(tuple(map(int, update["version"].split("."))) > tuple(map(int, current.split("."))))
            if phase == "first":
                selected = ready(observed)
                require(len(selected) <= 1)
                if selected:
                    current = selected[0]["value"]
                require(row["after"] == ROOT.format(current=current))
            else:
                require(not ready(observed))


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    inputs = list(cases())
    with TemporaryDirectory(prefix="renovo-maven-literal-") as home:
        result = subprocess.run([node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
            f"--allow-fs-write={Path(home)/FILE}", "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH": os.environ["PATH"], "HOME": home, "TZ":"UTC", "LOG_LEVEL":"fatal",
                 "RENOVATE_X_IGNORE_RE2":"true"}, input=json.dumps(dict(now=NOW,cases=inputs)).encode(),
            capture_output=True, timeout=120)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace")[-4000:])
    rows = load(result.stdout)["rows"]
    try:
        verify_rows(inputs, rows)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(rows)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, cases=inputs, rows=rows,
                live_registry=False, project_code=False, tool_execution=False, lock_worker=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference-root",required=True,type=Path)
    parser.add_argument("--node",required=True,type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output",type=Path)
    mode.add_argument("--verify",type=Path)
    args = parser.parse_args()
    report = capture(args.reference_root.resolve(),args.node.resolve())
    raw = (json.dumps(report,sort_keys=True,indent=2)+"\n").encode()
    if args.verify:
        require(args.verify.read_bytes()==raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    print(json.dumps(dict(sha256=sha(raw),cases=len(report["cases"]),edits=sum(len(ready(r["first"])) for r in report["rows"]))))


if __name__ == "__main__":
    main()
