"""Pinned original full replacement applicability + synthetic conflict source only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_composite_oracle import PROFILES, ROOT, SOURCES_SHA, NOW, digest
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

PROBE=r"""
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {Settings} from 'luxon';
import {mock} from 'node:test';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractAllPackageFiles} from './lib/modules/manager/npm/extract/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {isReplacementRulesConfigured,addReplacementUpdateIfValid} from './lib/workers/repository/process/lookup/utils.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {replacementAlreadyExists} from './lib/workers/repository/common.ts';

const {dir,raw,sourceRows,project,now}=JSON.parse(readFileSync(process.env.REPLACEMENT_SCOPE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',errors:[],warnings:[]},resolved);
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rawRulesText=JSON.stringify(canonical(resolved.packageRules));
const catalogDigest=createHash('sha256').update(rawRulesText).digest('hex');
if(full.branchPrefix!=='renovate/'||full.additionalBranchPrefix!==''||full.branchNameStrict!==false||full.hashedBranchLength||
   full.branchName!=='{{{branchPrefix}}}{{{additionalBranchPrefix}}}{{{branchTopic}}}'||
   full.replacement?.branchTopic!=='{{{depNameSanitized}}}-replacement'||full.replacementApproach!=='replace')throw Error('replacement branch defaults drift');
const isReplacementRule=r=>Object.keys(r).some(k=>k.startsWith('replacement'));
const replacementRules=resolved.packageRules.map((r,i)=>[i,r]).filter(([,r])=>isReplacementRule(r));
const literal=replacementRules.filter(([,r])=>r.matchDatasources?.includes('npm'));
if(replacementRules.length!==171||literal.length!==136||replacementRules.some(([,r])=>!r.matchDatasources?.length)||literal.some(([,r])=>r.matchDatasources.length!==1||!r.replacementName||Object.keys(r).some(k=>!['description','matchDatasources','matchPackageNames','matchCurrentVersion','replacementName','replacementVersion'].includes(k))))throw Error('replacement catalog drift');
const sources=new Map();
for(const row of sourceRows){
  if(row.status!=='observed')continue;
  const endpoint='https://example.invalid/';
  const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
    if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected metadata call');
    return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
  }},endpoint,row.name);
  if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('unexpected exact metadata');
  addMetaData(metadata,'npm',row.name);sources.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
let active=null,intercepted=0;const realGet=NpmDatasource.prototype.getReleases;
NpmDatasource.prototype.getReleases=async function(config){
  if(!active||config.packageName!==active.name)throw Error('unexpected datasource request');
  intercepted++;return structuredClone(active.response);
};
const fields=c=>({name:c.packageName,datasource:c.datasource,versioning:c.versioning,replacement_configured:isReplacementRulesConfigured(c),
  replacement_name:c.replacementName??null,replacement_version:c.replacementVersion??null,group:c.groupName??null,group_slug:c.groupSlug??null});
const projectUpdate=u=>({type:u.updateType,package:u.packageName??null,dep_name:u.depName??null,new_name:u.newName??null,new_value:u.newValue??null,
  release:u.newVersion??null,group:u.groupName??null,slug:u.groupSlug??null,branch:u.branchName??null});
async function lookup(dep,current,sourceUrl){
  const actual=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,'npm'),{...dep,packageFile:'package.json'}));
  actual.versioning??=getDefaultVersioning(actual.datasource);
  const pre=await applyPackageRules(actual,'pre-lookup');
  const after=await applyPackageRules({...pre,sourceUrl:sourceUrl??undefined},'source-url');
  const possible=literal.filter(([,r])=>r.matchPackageNames.includes(after.packageName)).map(([i])=>i);
  const direct=[];if(isReplacementRulesConfigured(after))addReplacementUpdateIfValid(direct,after);
  const [a,b,c]=current.split('.').map(Number);
  if([a,b,c].some(x=>!Number.isSafeInteger(x)||x<0))throw Error('noncanonical actual current');
  const versions=[current,[a,b,c+1].join('.'),[a,b+1,0].join('.'),[a+1,0,0].join('.')];
  const response={releases:versions.map(version=>({version,releaseTimestamp:new Date((now-1000000)*1000).toISOString()})),
    tags:{latest:versions.at(-1)},sourceUrl:sourceUrl??undefined,respectLatest:true};
  memCache.init();active={name:dep.packageName,response};const before=intercepted;
  const out=(await lookupUpdates(pre)).unwrapOrThrow();
  if(intercepted!==before+1||out.skipReason==='internal-error'||out.warnings.length)throw Error('lookup exact mock not consumed: '+dep.depName+':'+out.skipReason);
  return {dep_type:dep.depType,dep_name:dep.depName,package_name:dep.packageName,current_value:dep.currentValue,current,source_url:sourceUrl??null,
    pre:fields(pre),source:fields(after),possible_literal_rule_indices:possible,direct_replacements:direct.map(projectUpdate),
    current_resolved:out.currentVersion??out.fixedVersion??null,lookup_updates:out.updates.map(projectUpdate),raw_updates:out.updates,skip_reason:out.skipReason??null};
}
const result={catalog_count:resolved.packageRules.length,catalog_digest:catalogDigest,raw_rules_text:rawRulesText,replacement_rule_count:replacementRules.length,npm_literal_count:literal.length,actual:[],outside:[],controls:[]};
try{
  const [actualFile]=await extractAllPackageFiles(getManagerConfig(full,'npm'),['package.json']);
  for(const dep of actualFile.deps){
    normalizeDepNames(dep);
    if(dep.datasource!=='npm'||!['dependencies','devDependencies','packageManager'].includes(dep.depType)){
      result.outside.push({dep_type:dep.depType,dep_name:dep.depName,datasource:dep.datasource??null,current_value:dep.currentValue??null,skip_reason:dep.skipReason??null});continue;
    }
    const current=dep.lockedVersion??dep.currentValue;
    if(!sources.has(dep.packageName+'@'+current)||dep.depName!==dep.packageName||dep.skipReason)throw Error('missing exact public current/source evidence '+dep.depName+':'+current);
    const row=await lookup(dep,current,sources.get(dep.packageName+'@'+current));delete row.raw_updates;result.actual.push(row);
  }
  const cases=project==='eslint-plugin-with-tsc-error'?[
    {id:'ordinary-and-replacement',section:'dependencies',names:{faker:'^5.0.0',widget:'^1.0.0'},inspect:['faker','widget']},
    {id:'destination-present',section:'dependencies',names:{faker:'^5.0.0','@faker-js/faker':'5.5.3',widget:'^1.0.0'},inspect:['faker','widget']},
    {id:'destination-alias-present',section:'dependencies',names:{faker:'^5.0.0','local-faker':'npm:@faker-js/faker@5.5.3',widget:'^1.0.0'},inspect:['faker','widget']},
    {id:'two-old-one-destination',section:'dependencies',names:{'apollo-server':'^3.10.3','apollo-server-express':'^3.10.3'},inspect:['apollo-server','apollo-server-express']},
    {id:'versionless-rename',section:'dependencies',names:{'framer-motion':'^11.11.12'},inspect:['framer-motion']},
    {id:'exact-selector-vs-lock',section:'dependencies',names:{'typeorm-seeding':'^1.6.0'},locked:{'typeorm-seeding':'1.7.0'},inspect:['typeorm-seeding']},
    {id:'version-boundary',section:'dependencies',names:{faker:'^4.9.0'},inspect:['faker']},
  ]:[
    {id:'pin-ordinary-replacement',section:'devDependencies',names:{faker:'^5.0.0',widget:'^1.0.0'},inspect:['faker','widget']},
    {id:'two-old-one-destination',section:'devDependencies',names:{'@tsconfig/node16':'1.0.0','@tsconfig/node17':'1.0.0'},inspect:['@tsconfig/node16','@tsconfig/node17']},
  ];
  for(const sample of cases){
    const file=extractPackageJson({name:'synthetic-review',version:'1.0.0',[sample.section]:sample.names},'package.json');
    const candidateRows=[];
    for(const dep of file.deps){normalizeDepNames(dep);dep.updates=[];}
    for(const dep of file.deps){
      if(!sample.inspect.includes(dep.depName))continue;
      const current=sample.locked?.[dep.depName]??dep.currentValue.replace(/^[\^~]/,'');dep.lockedVersion=current;
      const row=await lookup(dep,current,null);dep.updates=row.raw_updates;delete row.raw_updates;
      row.destination_collision=row.lookup_updates.filter(u=>u.type==='replacement').map(u=>({new_name:u.new_name,occupied:replacementAlreadyExists(file.deps,dep,u.new_name)}));
      candidateRows.push(row);
    }
    const instrumented={npm:[{...file,packageFile:'package.json'}]};
    const flat=await flattenUpdates(full,instrumented);
    const grouped=await branchifyUpgrades(full,instrumented);
    if(grouped.errors.length||grouped.warnings.length)throw Error('unexpected branch diagnostic '+sample.id);
    result.controls.push({id:sample.id,section:sample.section,names:sample.names,locked:sample.locked??{},candidates:candidateRows,
      flattened:flat.filter(u=>u.updateType!=='lockFileMaintenance').map(projectUpdate),
      branches:grouped.branches.filter(b=>b.upgrades.some(u=>u.updateType!=='lockFileMaintenance')).map(b=>({branch:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,
        members:b.upgrades.map(projectUpdate)}))});
  }
}finally{NpmDatasource.prototype.getReleases=realGet;}
result.mocked_lookups=intercepted;
console.log(JSON.stringify(result));
"""


def capture(root,public,sources):
    verify(root)
    records=sources.read_bytes();equal(hashlib.sha256(records).hexdigest(),SOURCES_SHA);source_rows=load(records)["rows"]
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes());results={}
    for project,profile in PROFILES.items():
        files=read_files(public/project,inventory[project]["files"])
        with TemporaryDirectory() as dirname:
            directory=Path(dirname)
            for key in ("package.json",profile["lock"]):(directory/key).write_text(files[key])
            input_path=directory/"probe.json";input_path.write_text(json.dumps(dict(dir=dirname,raw=files["renovate.json5"],sourceRows=source_rows,project=project,now=NOW)))
            p=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={directory}","--input-type=module","-e",PROBE],cwd=root,
              env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true","REPLACEMENT_SCOPE_INPUT":str(input_path)},capture_output=True,check=True,timeout=180)
        result=load(p.stdout);equal(result["catalog_digest"],profile["catalog_sha256"]);equal(digest(result["raw_rules_text"]),profile["catalog_sha256"])
        result["basis"]=dict(config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),lock_sha256=digest(files[profile["lock"]]),source_metadata_sha256=SOURCES_SHA)
        results[project]=result
    validate(results,source_rows)
    return dict(revision=REVISION,source_only=True,native_checked=False,results=results)


def validate(results, source_rows):
    observed={(r["name"],r["version"]) for r in source_rows if r["status"]=="observed"}
    actual=set()
    for project,result in results.items():
        expected_count=14 if project==ESLINT else 6
        equal(len(result["actual"]),expected_count)
        equal(result["replacement_rule_count"],171);equal(result["npm_literal_count"],136)
        equal(result["mocked_lookups"],25 if project==ESLINT else 10)
        for row in result["actual"]:
            require(row["source_url"] and row["dep_name"]==row["package_name"] and row["current"]==row["current_resolved"])
            actual.add((row["package_name"],row["current"]))
            for stage in ("pre","source"):
                state=row[stage]
                equal([state["name"],state["datasource"],state["replacement_configured"],state["replacement_name"],state["replacement_version"]],
                      [row["package_name"],"npm",False,None,None])
            require(not row["possible_literal_rule_indices"] and not row["direct_replacements"] and row["skip_reason"] is None)
            require(all(u["type"] in ("pin","minor","major","patch") and u["new_name"] is None for u in row["lookup_updates"]))
        # Four peer declarations do not have an independent exact current
        # identity; the Node engine is a different datasource, not a 21st npm row.
        expected_outside=({("peerDependencies","@typescript-eslint/parser","npm","*"),("peerDependencies","eslint","npm","*"),("peerDependencies","typescript","npm","*")}
                        if project==ESLINT else {("peerDependencies","@earendil-works/pi-coding-agent","npm","*"),("engines","node","node-version",">=22.18.0")})
        require({(r["dep_type"],r["dep_name"],r["datasource"],r["current_value"]) for r in result["outside"]}==expected_outside)
        if project==PI:equal([(r["dep_name"],r["current"]) for r in result["actual"] if r["dep_type"]=="packageManager"],[("pnpm","12.26.0")])
    require(actual==observed and len(actual)==20)
    eslint={c["id"]:c for c in results[ESLINT]["controls"]};pi={c["id"]:c for c in results[PI]["controls"]}
    require(len(eslint)==7 and len(pi)==2)
    def branch(c,name):
        found=[b for b in c["branches"] if b["branch"]==name];require(len(found)==1);return found[0]
    def members(c,name):return [(u["dep_name"],u["type"]) for u in branch(c,name)["members"]]
    def candidate(c,name):
        found=[r for r in c["candidates"] if r["dep_name"]==name];require(len(found)==1);return found[0]
    def lookup_replacement(c,name,target,value,occupied):
        row=candidate(c,name);lookup=[x for x in row["lookup_updates"] if x["type"]=="replacement"]
        require(len(row["direct_replacements"])==len(lookup)==1)
        for u in [row["direct_replacements"][0],lookup[0]]:
            equal([u["new_name"],u["new_value"],u["release"]],[target,value,None])
        equal(row["destination_collision"],[dict(new_name=target,occupied=occupied)])
        return row
    for cid in ("ordinary-and-replacement","destination-present","destination-alias-present"):
        c=eslint[cid];occupied=cid!="ordinary-and-replacement"
        row=lookup_replacement(c,"faker","@faker-js/faker","^5.5.3",occupied)
        equal([u["type"] for u in row["lookup_updates"]],["minor","major","replacement"])
        equal(members(c,"renovate/all-minor-patch"),[("faker","minor"),("widget","minor")]);equal(members(c,"renovate/faker-6.x"),[("faker","major")])
        if occupied:
            require(all(u["type"]!="replacement" for u in c["flattened"]) and all(b["branch"]!="renovate/faker-replacement" for b in c["branches"]))
        else:
            equal(members(c,"renovate/faker-replacement"),[("faker","replacement")])
    for c,names,target,value,gname,branches in (
        (eslint["two-old-one-destination"],["apollo-server","apollo-server-express"],"@apollo/server","^4.0.0","renovate/all-minor-patch",["renovate/apollo-server-replacement","renovate/apollo-server-express-replacement"]),
        (pi["two-old-one-destination"],["@tsconfig/node16","@tsconfig/node17"],"@tsconfig/node18","18.2.0","renovate/npm-non-major-development-dependencies",["renovate/tsconfig-node16-replacement","renovate/tsconfig-node17-replacement"])):
        equal(members(c,gname),[(n,"minor") for n in names])
        for name,bran in zip(names,branches,strict=True):
            lookup_replacement(c,name,target,value,False);equal(members(c,bran),[(name,"replacement")])
        require(sum(u["type"]=="replacement" and u["new_name"]==target for u in c["flattened"])==2)
    row=lookup_replacement(eslint["versionless-rename"],"framer-motion","motion","^11.11.12",False)
    equal([row["source"]["replacement_version"],row["current_value"]],[None,"^11.11.12"])
    row=lookup_replacement(eslint["exact-selector-vs-lock"],"typeorm-seeding","@jorgebodega/typeorm-seeding","^2.0.0",False)
    equal([row["current_value"],row["current"]],["^1.6.0","1.7.0"])
    equal(row["source"]["replacement_version"],"2.0.0")
    row=lookup_replacement(eslint["version-boundary"],"faker","@faker-js/faker","^4.1.0",False)
    equal([row["current_value"],row["current"],row["source"]["replacement_version"]],["^4.9.0","4.9.0","4.1.0"])
    c=pi["pin-ordinary-replacement"];row=lookup_replacement(c,"faker","@faker-js/faker","^5.5.3",False)
    equal([u["type"] for u in row["lookup_updates"]],["pin","major","replacement"])
    equal(members(c,"renovate/pin-dependencies"),[("faker","pin"),("widget","pin")]);equal(members(c,"renovate/faker-replacement"),[("faker","replacement")])


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path);parser.add_argument("public",type=Path);parser.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json");parser.add_argument("--show-rows",action="store_true");args=parser.parse_args()
    try:
        report=capture(args.root,args.public,args.sources)
        if not args.show_rows:
            results=report.pop("results");actual=[r for x in results.values() for r in x["actual"]];controls=[c for x in results.values() for c in x["controls"]]
            report.update(profiles=len(results),exact_public_npm_current_observations=len(actual),ordinary_direct_declarations=sum(r["dep_type"] in ("dependencies","devDependencies") for r in actual),
                          package_manager_declarations=sum(r["dep_type"]=="packageManager" for r in actual),outside_declarations=sum(len(x["outside"]) for x in results.values()),
                          replacement_configured=sum(r["source"]["replacement_configured"] for r in actual),actual_lookup_replacements=sum(u["type"]=="replacement" for r in actual for u in r["lookup_updates"]),
                          actual_lookup_calls=len(actual),synthetic_lookup_calls=sum(len(c["candidates"]) for c in controls),synthetic_controls=len(controls),
                          total_mock_calls=sum(x["mocked_lookups"] for x in results.values()),source_replacement_catalog_counts={k:[x["replacement_rule_count"],x["npm_literal_count"]] for k,x in results.items()},
                          source_metadata_sha256=SOURCES_SHA,synthetic_release_catalog=True,datasource_replacement_actual_metadata_verified=False)
        print(json.dumps(report,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed replacement scope source comparison failed")

if __name__=='__main__':main()
