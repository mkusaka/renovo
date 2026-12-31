"""Fixed original supplied-file extraction → common response → joint source branches.

Synthetic catalogs, source revision fixed; no execution, network, registry,
provider, branch, lockfile, or runtime authority.
"""
import argparse
from collections import Counter
import copy
import json
from pathlib import Path
import subprocess
from best_practices_composite_oracle import ROOT,digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from public_corpus import read_files
from original_npm_source_branch_native_oracle import payload as ordinary_payload
from original_full_raw_pin_native_oracle import metadata_record,seconds
from original_full_lifecycle_scope_oracle import capture,validate,member_key

COMMAND='inspect-best-practices-original-source-joint'
PATH='.github/workflows/ci.yml'

def payload(project,files,source,recommended,case):
    ordinary=ordinary_payload(project,files,source,recommended,case)
    profile=ordinary['profile'];basis=profile['basis'];workflow=None
    if project==PI:
        workflow=dict(basis=dict(basis),path=PATH,contents=files[PATH],sha256=digest(files[PATH]))
    workflow_sha=None if workflow is None else workflow['sha256']
    responses=[]
    for row in case['response_catalogs']:
        datasource,package=row['key'].split('|',1);raw=row['response']
        key=dict(datasource=datasource,package_name=package);identity=dict(key=key,source=dict(status='observed',url=raw.get('sourceUrl')))
        if datasource=='github-tags':
            response=dict(status='observed',observed_at=case['now']-10,raw_releases=[dict(tag=r['version'],digest=r['newDigest'],published=seconds(r.get('releaseTimestamp'))) for r in raw['releases']])
            responses.append(dict(**identity,response=dict(kind='action_tags',response=response)))
        else:
            require(datasource in ('npm','node-version'))
            responses.append(dict(**identity,response=dict(kind='releases',response=metadata_record({},raw,case['now'])['response'])))
    return dict(schema=1,profile=profile,workflow=workflow,observed=dict(basis=dict(basis),workflow_sha256=workflow_sha,origin='synthetic_finite',now=case['now'],responses=responses),trusted=dict(policy=ordinary['trusted'],workflow_sha256=workflow_sha,max_response_age_seconds=10))

def invoke(binary,request,valid=True):
    result=subprocess.run([binary,COMMAND],input=json.dumps(request).encode(),env={},capture_output=True,timeout=120)
    if not valid:require(result.returncode!=0 and not result.stdout);return None
    if result.returncode or result.stderr:raise ValueError(f'joint inspection rejected input: {result.stderr.decode(errors="replace")}')
    return load(result.stdout)

def safe(r,q):
    equal([r['basis'],r['origin'],r['now'],r['workflow_sha256']],[q['profile']['basis'],q['observed']['origin'],q['observed']['now'],q['observed']['workflow_sha256']])
    require(not any(r[k] for k in ('actual_registry_verified','full_config_supported','full_repository_plan','artifact_complete','executable')))
    require(all(not x['merge_authorized'] and not x['executable'] for x in r['branches']))
    require(all(not x['actual_registry_verified'] for x in r['responses']))
    require(len(r['observation_sha256'])==len(r['trusted_sha256'])==64)

def pick(r,s):return {k:r[k] for k in s}

def compare_case(r,q,source,case):
    safe(r,q)
    equal([pick(x,s) for x,s in zip(r['inventory'],source['inventory'],strict=True)],source['inventory'])
    if not r['finite_original_supplied_source_scope_complete']:raise ValueError(f'joint incomplete: {r["stage_completeness"]}, {[x for x in r["responses"] if x["status"]!="reviewed_finite"]}')
    for row in r['inventory']:
        key=row['response_key']
        if row['extraction_skip'] is not None:equal(key,None)
        else:equal(key,dict(datasource=row['datasource'],package_name=row['package_name']))
    expected={x['key'] for x in case['response_catalogs']}
    equal(sorted(x['key']['datasource']+'|'+x['key']['package_name'] for x in r['responses']),sorted(expected))
    for x in r['responses']:
        equal([x['status'],x['source_status'],x['observed_at'],x['age_seconds']],['reviewed_finite','observed_present',case['now']-10,10]);require(len(x['response_sha256'])==64)
    actual=r['flattened'];wanted=case['joint']['flat']
    for p,s in zip(actual,wanted,strict=True):
        if p!=s:raise ValueError(f'flat diff {s["name"]}/{s["type"]}: { {k:(p.get(k),v) for k,v in s.items() if p.get(k)!=v} }')
    branches=r['branches']
    for b,s in zip(branches,case['joint']['branches'],strict=True):
        equal(pick(b,{k:v for k,v in s.items() if k!='members'}),{k:v for k,v in s.items() if k!='members'})
        require(b['finite_membership_complete'])
        equal([pick(actual[i],m) for i,m in zip(b['member_indices'],s['members'],strict=True)],s['members'])
    drops=[dict(branch=d['branch'],reason=d['reason'],winner=None if d['winner_index'] is None else list(member_key(actual[d['winner_index']])),discard=list(member_key(actual[d['discard_index']]))) for d in r['membership_drops']]
    equal(drops,case['source_branch_membership_drops'])
    return dict(flattened=len(actual),branches=len(branches),members=sum(len(b['member_indices']) for b in branches),drops=len(drops))

def native(root,public,binary,reference):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();totals=Counter();baseline=None;raw_queries=0
    for project,source in reference['results'].items():
        validate(project,source);files=read_files(public/project,inv[project]['files'])
        for case in source['reports']:
            q=payload(project,files,source,recommended,case)
            try:
                r=invoke(binary,q);totals.update(compare_case(r,q,source,case))
            except Exception as e:raise ValueError(f'{project}/{case["scenario"]}: {e}') from e
            raw_queries+=len(q['observed']['responses'])
            if project==PI and case['scenario']=='mixed_ready_pending':baseline=q,r
    equal(dict(totals),dict(flattened=221,branches=103,members=195,drops=26));equal(raw_queries,120);require(baseline is not None)
    q0,r0=baseline
    for kind in ('duplicate_response','unknown_response','wrong_type','skip_response','basis','workflow_hash','trusted_workflow','wrong_runtime','missing','stale','future','unobserved','source_absent','reorder','raw_reorder','trusted_deny'):
        q=copy.deepcopy(q0);rows=q['observed']['responses'];row=next(x for x in rows if x['key']['package_name']=='@earendil-works/pi-coding-agent')
        bad=kind in ('duplicate_response','unknown_response','wrong_type','skip_response','basis','workflow_hash','trusted_workflow','wrong_runtime')
        if kind=='duplicate_response':rows.append(copy.deepcopy(row))
        elif kind=='unknown_response':row['key']['package_name']='not-original'
        elif kind=='wrong_type':row['key']['datasource']='node-version'
        elif kind=='skip_response':row['key']=dict(datasource='github-runners',package_name='ubuntu')
        elif kind=='basis':q['observed']['basis']['base']='b'*40
        elif kind=='workflow_hash':q['observed']['workflow_sha256']='b'*64
        elif kind=='trusted_workflow':q['trusted']['workflow_sha256']='b'*64
        elif kind=='wrong_runtime':q['trusted']['policy']['runtime_version']='13.0.0'
        elif kind=='missing':rows.remove(row)
        elif kind=='stale':row['response']['response']['observed_at']-=1
        elif kind=='future':row['response']['response']['observed_at']=q['observed']['now']+1
        elif kind=='unobserved':row['response']['response']=dict(status='unobserved')
        elif kind=='source_absent':row['source']['url']=None
        elif kind=='reorder':rows.reverse()
        elif kind=='raw_reorder':row['response']['response']['raw_releases'].reverse()
        elif kind=='trusted_deny':q['trusted']['policy']['automerge']=False
        r=invoke(binary,q,not bad)
        if bad:continue
        safe(r,q)
        if kind in ('missing','stale','future','unobserved','source_absent'):
            require(not r['finite_original_supplied_source_scope_complete'])
            status={'missing':'held_missing_response','stale':'held_stale_response','future':'held_future_response','unobserved':'held_unobserved_response','source_absent':'held_absent_source'}[kind]
            equal(next(x for x in r['responses'] if x['key']['package_name']=='@earendil-works/pi-coding-agent')['status'],status)
            require(not any(x['name']=='@earendil-works/pi-coding-agent' for x in r['flattened']))
        elif kind=='reorder':equal(r,r0)
        elif kind=='raw_reorder':require(r['observation_sha256']!=r0['observation_sha256'])
        elif kind=='trusted_deny':
            equal(r['flattened'],r0['flattened']);equal(r['branches'],r0['branches']);require(r['trusted_sha256']!=r0['trusted_sha256'])
    return dict(revision=REVISION,source_native_differences=0,**totals,common_unique_response_observations=raw_queries,negative_controls=16,artifact_complete=False,executable=False)

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--reference-root',required=True,type=Path);parser.add_argument('--public-root',required=True,type=Path);parser.add_argument('--binary',required=True,type=Path);parser.add_argument('--source-json',required=True,type=Path);a=parser.parse_args()
    source=load(a.source_json.read_bytes());equal(source['revision'],REVISION);print(json.dumps(native(a.reference_root,a.public_root,a.binary,source),indent=2))
if __name__=='__main__':main()
