"""Pinned Composer ordinary exact literal lookup with the two archived P2 pages.

No PHP platform/version solver, Composer runtime, lock file, live registry or
project code. Only one disposable composer.json can be written by the helper.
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

FILE = "composer.json"
NAME = "drewm/mailchimp-api"
REGISTRY = "https://repo.packagist.org"
ARCHIVES = {
    "mailchimp-api.json": "dfa3487882f000d9a9793a84c3ce940554d69e86cfb9f142d12d4b7400bb7644",
    "mailchimp-api~dev.json": "3096a5c515686b890dbac4fe49a2ae30b87558e6198be33fbb3cc9c49a6b5514",
}
# Last fixed stable release + one day and 30-minute buffer.
BOUNDARY = int(datetime.fromisoformat("2019-08-06T09:24:58+00:00").timestamp()) + 86400 + 1800


def archive(root):
    result = {}
    for name, digest in ARCHIVES.items():
        path = root / "lib/modules/datasource/packagist/__fixtures__" / name
        require(path.is_file() and not path.is_symlink())
        raw = path.read_bytes(); require(sha(raw) == digest)
        result[name] = load(raw)
    require([len(result[name]["packages"][NAME]) for name in ARCHIVES] == [19,3])
    for page in result.values():
        require(page["minified"]=="composer/2.0" and list(page["packages"])==[NAME])
        require(all("version" in row and "time" in row and "published-time" not in row and "abandoned" not in row
                    for row in page["packages"][NAME]))
    return result


def manifest(section, current):
    return json.dumps({section:{NAME:current}},indent=2)+"\n"


def cases():
    for section in ("require","require-dev"):
        for label,current,now,age,buffer in (
            ("current","2.5.4",BOUNDARY,1,1800),
            ("before","2.5.2",BOUNDARY-1,1,1800),
            ("at","2.5.2",BOUNDARY,1,1800),
            ("latest-pending","2.5.3",BOUNDARY-1,1,1800),
            ("zero","2.5.1",BOUNDARY-1,1,0),
            ("no-age","2.5.1",BOUNDARY-1,0,1800),
        ):
            yield dict(label=section+"-"+label,section=section,current=current,now=now,
                manifest=manifest(section,current),config=dict(separateMajorMinor=False,
                    minimumReleaseAge=f"{age} days",minimumReleaseAgeBuffer=f"{buffer} seconds"))


PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/composer/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {cases,archives,registry,name}=JSON.parse(readFileSync(0,'utf8'));
const file='composer.json',dest=process.env.HOME+'/'+file;
Settings.defaultZone='utc';mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();GlobalConfig.set({localDir:process.env.HOME});await init();
const ds=getDatasourceFor('packagist'),getReleases=ds.getReleases.bind(ds);
const urls=new Map([[registry+'/packages.json',{'metadata-url':'/p2/%package%.json'}],
 [registry+'/p2/'+name+'.json',archives['mailchimp-api.json']],
 [registry+'/p2/'+name+'~dev.json',archives['mailchimp-api~dev.json']]]);
const rows=[];
async function lookup(c,body){
 reset(); const managerConfig=getManagerConfig(getConfig(),'composer');
 const extracted=await extractPackageFile(body,file);
 if(extracted?.deps?.length!==1||extracted.lockFiles?.length)throw Error('unexpected Composer extraction '+c.label);
 const {deps,...fileConfig}=extracted;const [dep]=deps;normalizeDepNames(dep);
 if(dep.depName!==name||dep.packageName!==name||dep.datasource!=='packagist'||dep.depType!==c.section||
  dep.lockedVersion||dep.skipReason||dep.currentDigest||dep.registryUrls?.length)
  throw Error('unexpected Composer declaration '+c.label);
 let seen=[],catalog,lookups=0;
 ds.http.getJson=async(url,options,schema)=>{
   if(!urls.has(url))throw Error('unexpected fixed Packagist request '+url);
   seen.push(url);const raw=structuredClone(urls.get(url));
   return {body:schema?schema.parse(raw):raw};
 };
 ds.getReleases=async cfg=>{
   if(cfg.packageName!==name||cfg.registryUrl!==registry||lookups++)throw Error('wrong Packagist lookup '+JSON.stringify(cfg));
   const value=await getReleases(cfg);catalog=structuredClone(value);return value;
 };
 const policy=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,{...fileConfig,...dep,
   ...c.config,manager:'composer',packageFile:file}));
 policy.versioning??=getDefaultVersioning(policy.datasource);
 const {val,err}=(await lookupUpdates(policy)).unwrap();
 if(err||!val||val.skipReason||val.warnings.length||!catalog?.releases?.length||seen.length!==3||new Set(seen).size!==3)
   throw Error('incomplete Packagist lookup '+JSON.stringify({label:c.label,seen,lookups,val,err}));
 const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==dep.currentValue);
 return {policy,ready,row:{name:dep.depName,packageName:dep.packageName,depType:dep.depType,currentValue:dep.currentValue,
   current:val.currentVersion,versioning:policy.versioning,strategy:resolveRangeStrategy(policy),seen,catalog,
   updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      timestamp:u.releaseTimestamp??null,pending:u.pendingChecks??false,waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))}};
}
for(const c of cases){
 mock.timers.setTime(c.now*1000);writeFileSync(dest,c.manifest);
 const first=await lookup(c,c.manifest);
 if(first.ready.length>1)throw Error('multiple exact Composer edits '+c.label);
 let after=c.manifest;
 if(first.ready.length){
  after=await doAutoReplace({...first.policy,...first.ready[0],depIndex:0},c.manifest,false);
  if(typeof after!=='string'||after===c.manifest)throw Error('no Composer literal edit '+c.label);
 }
 if(readFileSync(dest,'utf8')!==after)throw Error('Composer literal bytes differ '+c.label);
 const fresh=await lookup(c,after);
 if(fresh.ready.length)throw Error('unexpected additional Composer change '+c.label);
 rows.push({label:c.label,first:first.row,after,fresh:fresh.row});
}
console.log(JSON.stringify({rows}));
"""


def ready(row):
    return [u for u in row["updates"] if not u["pending"] and not u["lockOnly"] and u["value"]!=row["currentValue"]]


def check(inputs,pages,rows):
    require(len(inputs)==len(rows)==12)
    raw_rows={r["version"].removeprefix('v'):r for page in pages.values() for r in page["packages"][NAME]}
    require(len(raw_rows)==22)
    numeric=lambda raw: tuple(map(int,raw.split('.'))) + (0,)*(3-len(raw.split('.')))
    for c,row in zip(inputs,rows,strict=True):
        current=c["current"];require(row["label"]==c["label"])
        # The pinned Timestamp validator rejects time outside the millennium
        # and fixed now + 24h range. The historical dev-master is a future
        # tag for this fixed 2019 clock, not a missing input date.
        expected={}
        for label,raw in raw_rows.items():
            stamp=datetime.fromisoformat(raw["time"])
            valid=946684800 < stamp.timestamp() < c["now"]+86400
            expected[label]=dict(gitRef=raw["version"],time=stamp.isoformat(timespec="milliseconds").replace("+00:00","Z") if valid else None)
        require([k for k,v in expected.items() if v["time"] is None]==["dev-master"])
        age=int(c["config"]["minimumReleaseAge"].split()[0])*86400
        minimum=age+int(c["config"]["minimumReleaseAgeBuffer"].split()[0]) if age else 0
        for phase in ("first","fresh"):
            x=row[phase];require(x["name"]==x["packageName"]==NAME and x["depType"]==c["section"])
            require(x["currentValue"]==x["current"]==current and x["versioning"]=="composer")
            observed={r["version"]:dict(gitRef=r["gitRef"],time=r.get("releaseTimestamp")) for r in x["catalog"]["releases"]}
            require(observed==expected and len(x["catalog"]["releases"])==22)
            require(all(r.get("constraints")=={"php":[">=5.3"]} for r in x["catalog"]["releases"]))
            stable=[k for k in expected if not k.startswith("dev-") and numeric(k)>numeric(current)]
            require(all(len(k.split('.'))==3 for k in stable))
            eligible=[k for k in stable if c["now"]-datetime.fromisoformat(raw_rows[k]["time"]).timestamp()>=minimum]
            wanted=[max(eligible,key=numeric)] if eligible else []
            require([u["value"] for u in ready(x)]==wanted)
            for update in x["updates"]:
                require(update["version"] in expected and update["value"]==update["version"] and not update["lockOnly"])
                require(update["timestamp"]==expected[update["version"]]["time"])
            if phase=="first":
                selected=ready(x);require(len(selected)<=1)
                if selected:current=selected[0]["value"]
                require(row["after"]==manifest(c["section"],current))
            else:require(not ready(x))


def capture(root,node):
    require(sha(node.read_bytes())==NODE_SHA);verify(root)
    pages=archive(root); inputs=list(cases())
    with TemporaryDirectory(prefix="renovo-composer-p2-") as home:
        result=subprocess.run([node,"--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
            f"--allow-fs-write={Path(home)/FILE}","--input-type=module","-e",PROBE],cwd=root,
            env={"PATH":os.environ["PATH"],"HOME":home,"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps(dict(cases=inputs,archives=pages,name=NAME,registry=REGISTRY)).encode(),capture_output=True,timeout=120)
    if result.returncode:raise ValueError(result.stderr.decode(errors="replace")[-4000:])
    rows=load(result.stdout)["rows"]
    try:check(inputs,pages,rows)
    except (ValueError,KeyError,TypeError) as exc:raise ValueError(json.dumps(rows)) from exc
    return dict(schema=1,revision=REVISION,node_sha256=NODE_SHA,archives=ARCHIVES,cases=inputs,rows=rows,
        live_registry=False,project_code=False,tool_execution=False,lock_worker=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True);p.add_argument("--node",type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument("--output",type=Path);mode.add_argument("--verify",type=Path);a=p.parse_args()
    report=capture(a.reference_root.resolve(),a.node.resolve());raw=(json.dumps(report,sort_keys=True,indent=2)+"\n").encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open("xb") as out:out.write(raw)
    print(json.dumps(dict(sha256=sha(raw),cases=len(report["rows"]),edits=sum(len(ready(r["first"])) for r in report["rows"]))))


if __name__=="__main__":main()
