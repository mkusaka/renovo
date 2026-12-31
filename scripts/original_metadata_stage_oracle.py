"""Original 20 exact public current identities: raw timestamp then pre-lookup abandonment."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_composite_oracle import PROFILES, ROOT, SOURCES_SHA, digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files
from most_recent_timestamp_oracle import NOW,YEAR,DAY,MILLENNIUM

SCENARIOS=("threshold_equal","threshold_older_one","threshold_younger_one","lower_newer","invalid_label_newer","provided_old_fallback",
           "deprecated_highest_provided_recent","duplicate_first_old","duplicate_first_recent","invalid_old_boundary","invalid_future_boundary","raw_highest_beyond_stable_candidates")
PROBE=r"""
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractAllPackageFiles} from './lib/modules/manager/npm/extract/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {toMs} from './lib/util/pretty-time.ts';
import * as versioning from './lib/modules/versioning/index.ts';
import {calculateMostRecentTimestamp} from './lib/workers/repository/process/lookup/timestamps.ts';
import {calculateAbandonment} from './lib/workers/repository/process/lookup/abandonment.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {dir,raw,sourceRows,now,year,day,millennium,scenarios}=JSON.parse(readFileSync(process.env.METADATA_STAGE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now;mock.timers.enable({apis:['Date'],now});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rawRules=JSON.stringify(canonical(resolved.packageRules));const catalogDigest=createHash('sha256').update(rawRules).digest('hex');
const full=mergeChildConfig(getConfig(),resolved);const sourceById=new Map();
for(const row of sourceRows){
  if(row.status!=='observed')continue;
  const endpoint='https://example.invalid/';const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
    if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected metadata identity');
    return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
  }},endpoint,row.name);
  if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('actual source record drift');
  addMetaData(metadata,'npm',row.name);sourceById.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
const [file]=await extractAllPackageFiles(getManagerConfig(full,'npm'),['package.json']);const reports=[],outside=[];
const release=(version,timestamp,isDeprecated=false)=>({version,timestamp:timestamp??null,isDeprecated});
const iso=ts=>typeof ts==='number'?new Date(ts).toISOString():ts??undefined;
for(const dep of file.deps){
  normalizeDepNames(dep);
  if(dep.datasource!=='npm'||!['dependencies','devDependencies','packageManager'].includes(dep.depType)){
    outside.push({dep_type:dep.depType,name:dep.depName,datasource:dep.datasource??null});continue;
  }
  const current=dep.lockedVersion??dep.currentValue;const id=dep.packageName+'@'+current;
  if(!sourceById.has(id)||dep.depName!==dep.packageName||dep.skipReason)throw Error('exact current/source missing '+id);
  const sourceUrl=sourceById.get(id);
  const actual=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,'npm'),{...dep,packageFile:'package.json'}));actual.versioning??=getDefaultVersioning(actual.datasource);
  const pre=await applyPackageRules(actual,'pre-lookup');const post=await applyPackageRules({...pre,sourceUrl:sourceUrl??undefined},'source-url');
  const preThreshold=pre.abandonmentThreshold?toMs(pre.abandonmentThreshold)||null:null;
  const postThreshold=post.abandonmentThreshold?toMs(post.abandonmentThreshold)||null:null;
  const api=versioning.get(pre.versioning);if(!api.isVersion(current))throw Error('actual current invalid');
  const span=preThreshold??year;const old=now-span-1;const recent=now-10000;
  const higher=pre.versioning==='node'?`${Number(current.split('.')[0])+1}.0.0`:`${Number(current.split('.')[0])+1}.0.0-alpha.1`;
  const rows=[];
  for(const scenario of scenarios){
    let releases,provided=null;
    switch(scenario){
      case 'threshold_equal':releases=[release(current,now-span)];break;
      case 'threshold_older_one':releases=[release(current,old)];break;
      case 'threshold_younger_one':releases=[release(current,now-span+1)];break;
      case 'lower_newer':releases=[release('0.0.0',recent),release(current,old)];break;
      case 'invalid_label_newer':releases=[release('invalid-version',recent),release(current,old)];break;
      case 'provided_old_fallback':releases=[release('0.0.0',recent),release(current,old)];provided=old-100;break;
      case 'deprecated_highest_provided_recent':releases=[release(current,old,true)];provided=recent;break;
      case 'duplicate_first_old':releases=[release(current,old),release(current,recent)];break;
      case 'duplicate_first_recent':releases=[release(current,recent),release(current,old)];break;
      case 'invalid_old_boundary':releases=[release(current,millennium)];provided=old;break;
      case 'invalid_future_boundary':releases=[release(current,now+day)];break;
      case 'raw_highest_beyond_stable_candidates':releases=[release(current,old),release(higher,recent)];break;
    }
    memCache.init();const result={releases:releases.map(r=>({version:r.version,releaseTimestamp:iso(r.timestamp),isDeprecated:r.isDeprecated})),...(provided===null?{}:{mostRecentTimestamp:iso(provided)})};
    // These are the actual order in lookupUpdates before datasource filters
    // and source-url rules. The latter do not determine abandonment here.
    const timestamped=calculateMostRecentTimestamp(api,result);
    const output=calculateAbandonment(timestamped,pre);
    rows.push({scenario,releases,provided_most_recent_ms:provided,most_recent_ms:output.mostRecentTimestamp?Date.parse(output.mostRecentTimestamp):null,abandoned:output.isAbandoned??null});memCache.reset();
  }
  reports.push({dep_type:dep.depType,name:dep.depName,package_name:dep.packageName,current_value:dep.currentValue,current,source_url:sourceUrl,
    pre_versioning:pre.versioning,post_versioning:post.versioning,pre_threshold_ms:preThreshold,post_threshold_ms:postThreshold,cases:rows});
}
console.log(JSON.stringify({catalog_digest:catalogDigest,catalog_count:resolved.packageRules.length,raw_rules_text:rawRules,reports,outside}));
"""


def verify_rows(results,records):
    expected={(r["name"],r["version"]) for r in records if r["status"]=="observed"};seen=set()
    for project,result in results.items():
        equal(result["catalog_count"],793 if project==ESLINT else 796);equal(digest(result["raw_rules_text"]),result["catalog_digest"])
        equal(len(result["reports"]),14 if project==ESLINT else 6)
        for row in result["reports"]:
            name=row["name"];seen.add((name,row["current"]));require(row["source_url"] and name==row["package_name"])
            threshold=None if name.startswith('@types/') else YEAR;versioning="node" if name=="@types/node" else "npm"
            equal([row["pre_threshold_ms"],row["post_threshold_ms"],row["pre_versioning"],row["post_versioning"]],[threshold,threshold,versioning,versioning])
            span=threshold or YEAR;old=NOW-span-1;recent=NOW-10000
            expected_ms=(NOW-span,old,NOW-span+1,None,None,old-100,recent,None,recent,old,None,recent)
            equal([c["scenario"] for c in row["cases"]],list(SCENARIOS))
            equal([c["most_recent_ms"] for c in row["cases"]],list(expected_ms))
            equal([c["abandoned"] for c in row["cases"]],[None if threshold is None or ts is None else ts+threshold<NOW for ts in expected_ms])
    require(seen==expected and len(seen)==20)


def capture(root,public,sources):
    verify(root);records=sources.read_bytes();equal(hashlib.sha256(records).hexdigest(),SOURCES_SHA);source_rows=load(records)["rows"]
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes());results={}
    for project,profile in PROFILES.items():
        files=read_files(public/project,inventory[project]["files"])
        with TemporaryDirectory() as dirname:
            directory=Path(dirname)
            for key in ("package.json",profile["lock"]):(directory/key).write_text(files[key])
            inp=directory/"probe.json";inp.write_text(json.dumps(dict(dir=dirname,raw=files["renovate.json5"],sourceRows=source_rows,now=NOW,year=YEAR,day=DAY,millennium=MILLENNIUM,scenarios=SCENARIOS)))
            p=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={directory}","--input-type=module","-e",PROBE],cwd=root,env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true","METADATA_STAGE_INPUT":str(inp)},capture_output=True,check=True,timeout=180)
        result=load(p.stdout);equal(result["catalog_digest"],profile["catalog_sha256"])
        result["basis"]=dict(config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),lock_sha256=digest(files[profile["lock"]]),source_metadata_sha256=SOURCES_SHA)
        results[project]=result
    verify_rows(results,source_rows)
    return dict(revision=REVISION,source_only=True,native_checked=False,synthetic_raw_release_metadata=True,actual_registry_abandonment_verified=False,results=results)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("public",type=Path);p.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json");p.add_argument("--show-rows",action="store_true");a=p.parse_args()
    try:
        report=capture(a.root,a.public,a.sources)
        if not a.show_rows:
            data=report.pop("results");rows=[r for x in data.values() for r in x["reports"]];checks=[c for r in rows for c in r["cases"]]
            report.update(profiles=len(data),exact_current_source_observations=len(rows),metadata_decisions=len(checks),derived_or_provided=sum(c["most_recent_ms"] is not None for c in checks),
                abandoned=sum(c["abandoned"] is True for c in checks),not_abandoned=sum(c["abandoned"] is False for c in checks),no_abandonment_judgment=sum(c["abandoned"] is None for c in checks),
                source_metadata_sha256=SOURCES_SHA)
        print(json.dumps(report,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed original metadata stage source comparison failed")

if __name__=='__main__':main()
