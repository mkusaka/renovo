"""Full-tree source candidate parity over the trusted finite synthetic catalogs."""
import argparse
from collections import Counter
import copy
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
from best_practices_composite_oracle import ROOT
from best_practices_oracle import PI,equal
from compare import REVISION,load,require
from original_complete_tree_source_oracle import TREE_SHA,inputs,read_prior,replay_complete_tree_membership
from original_complete_tree_native_oracle import request_for as extraction_payload
from original_npm_source_branch_native_oracle import payload as supplied_payload
from original_full_raw_pin_native_oracle import metadata_record,seconds

COMMAND='inspect-best-practices-original-complete-tree-candidates'
SOURCE_SHA='271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859'
CATALOG_SHA='48348b65a6ae785c474a30b0a58de89f704daf16f8d357348187c1b0a8dcaf05'
BASE=ROOT/'fixtures/original-complete-tree-source'

def fixture(name,digest):
    p=BASE/name;raw=p.read_bytes() if p.exists()else gzip.decompress(p.with_suffix('.json.gz').read_bytes());equal(hashlib.sha256(raw).hexdigest(),digest);obj=load(raw);equal(obj['revision'],REVISION);return obj

def payload(project,files,tree,prior,recommended,case,now):
    extraction=extraction_payload(project,files,tree,prior,recommended)
    old=prior['results'][project];policy=supplied_payload(project,files,old,recommended,old['reports'][0])['trusted']
    raw=json.dumps(case['responses'],ensure_ascii=False,sort_keys=True,separators=(',',':')).encode();equal(hashlib.sha256(raw).hexdigest(),case['response_catalogs_sha256'])
    responses=[]
    for record in case['responses']:
        ds,pkg=record['key'].split('|',1);r=record['response'];key=dict(datasource=ds,package_name=pkg);source=dict(status='observed',url=r.get('sourceUrl'))
        if ds=='github-tags':
            value=dict(kind='action_tags',response=dict(status='observed',observed_at=now-10,raw_releases=[dict(tag=x['version'],digest=x['newDigest'],published=seconds(x.get('releaseTimestamp')))for x in r['releases']]))
        elif ds=='docker':
            value=dict(kind='docker_tags',response=dict(status='observed',observed_at=now-10,latest=dict(status='observed_absent'),raw_releases=[dict(tag=x['version'],digest=x['newDigest'],published=seconds(x.get('releaseTimestamp')))for x in r['releases']]))
        else:
            require(ds in ('npm','node-version','github-releases'));value=dict(kind='releases',response=metadata_record({},r,now)['response'])
        responses.append(dict(key=key,source=source,response=value))
    basis=extraction['profile']['basis']
    return dict(schema=1,extraction=extraction,observed=dict(basis=dict(basis),tree_fixture_sha256=TREE_SHA,origin='synthetic_finite',now=now,responses=responses),trusted=dict(policy=policy,tree_fixture_sha256=TREE_SHA,max_response_age_seconds=10))

def invoke(binary,q,valid=True):
    p=subprocess.run([binary,COMMAND],input=json.dumps(q).encode(),env={},capture_output=True,timeout=180)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f'complete-tree candidate input rejected: {p.stderr.decode(errors="replace")}')
    return load(p.stdout)

def safe(r,q):
    equal([r['basis'],r['tree_fixture_sha256'],r['origin'],r['now']],[q['extraction']['profile']['basis'],TREE_SHA,q['observed']['origin'],q['observed']['now']])
    require(not any(r[k]for k in ('full_config_supported','full_repository_plan','actual_registry_verified','artifact_complete','executable')))
    require(all(not x['executable']for x in r['flattened']))
    require(all(not b['merge_authorized']and not b['executable']for b in r['branches']))
    require(all(not v['actual_registry_verified'] for v in r['responses']))
    require(r['extraction']['finite_fixed_tree_extraction_complete'])
    require(len(r['observation_sha256'])==len(r['trusted_sha256'])==64)

def compare_row(a,b,label):
    different={k:(a.get(k),v)for k,v in b.items()if a.get(k)!=v}
    if different:raise ValueError(f'{label}: {different}')

def expected_drops(flat,branches):
    by={}
    for i,p in enumerate(flat):by.setdefault(p['source_branch_name'],[]).append(i)
    drops=[]
    for b in branches:
        known={};kept=[]
        for i in by[b['name']]:
            p=flat[i];key=(p['file'],p['name'],p['current_value']);prior=known.get(key)
            if prior is not None and flat[prior]['value']and flat[prior]['value']!=p['value']:
                drops.append(dict(branch=b['name'],reason='first_declaration_value_collision',winner_index=prior,discard_index=i));continue
            known[key]=i;kept.append(i)
        if any(not flat[i]['pending']for i in kept):
            for i in kept:
                if flat[i]['pending']:drops.append(dict(branch=b['name'],reason='pending_member_in_ready_branch',winner_index=None,discard_index=i))
    return drops

def compare(r,q,source):
    safe(r,q)
    if not r['finite_complete_tree_source_candidate_complete']:
        raise ValueError(f'complete-tree candidate held: occurrences={[(x["file"],x["ordinal"],x["name"],x["hold_reason"])for x in r["occurrence_reviews"]if not x["complete"]]}, responses={[(x["key"],x["status"])for x in r["responses"]if x["status"]!="reviewed_finite"]}, branches={[(x["name"],x["finite_membership_complete"])for x in r["branches"]if not x["finite_membership_complete"]]}')
    expected_keys=[x['key']['datasource']+'|'+x['key']['package_name']for x in q['observed']['responses']]
    equal(sorted(x['key']['datasource']+'|'+x['key']['package_name'] for x in r['responses']),sorted(expected_keys));equal(len(r['responses']),source['common_response_count'])
    for row in r['responses']:equal([row['status'],row['observed_at'],row['age_seconds']],['reviewed_finite',q['observed']['now']-10,10]);require(len(row['response_sha256'])==64)
    keys=('manager','file','ordinal','name','source_current','source_skip_reason')
    proposal_keys=('type','bucket','release','value','digest','pending','pending_versions','lockfile_update','source_is_bump','new_name')
    for row,s in zip(r['occurrence_reviews'],source['observed'],strict=True):
        expected=dict(s);expected['source_skip_reason']=expected.pop('skip_reason');compare_row(row,{k:expected[k]for k in keys},'occurrence')
        for p,w in zip(row['proposals'],s['updates'],strict=True):compare_row(p,{k:w[k]for k in proposal_keys},f'lookup {row["name"]}/{row["ordinal"]}')
    actual=r['flattened'];wanted=source['flattened']
    for p,s in zip(actual,wanted,strict=True):compare_row(p,s,f'flattened {s["manager"]}/{s["file"]}/{s["name"]}/{s["type"]}')
    for b,s in zip(r['branches'],source['branches'],strict=True):
        compare_row(b,{k:v for k,v in s.items()if k!='members'},f'branch {s["name"]}')
        for i,x in zip(b['member_indices'],s['members'],strict=True):compare_row(actual[i],x,f'branch member {s["name"]}')
    equal(r['membership_drops'],expected_drops(wanted,source['branches']))
    duplicates=[p for p in actual if p['manager']=='github-actions'and p['file']=='.github/workflows/workflow-lint.yml'and p['name']=='actions/checkout']
    if duplicates:
        for kind in {p['type']for p in duplicates}:equal(len({p['occurrence_ordinal']for p in duplicates if p['type']==kind}),4)
    counters=replay_complete_tree_membership(source)
    return dict(flattened=len(actual),branches=len(r['branches']),members=sum(len(b['member_indices'])for b in r['branches']),first_drops=counters[0],pending_drops=counters[1],equal_occurrences=counters[2])

def native(root,tree,public,prior_path,binary):
    prior=read_prior(prior_path);catalog=fixture('catalogs.reference.json',CATALOG_SHA);source=fixture('branch-witness.reference.json',SOURCE_SHA)
    totals=Counter();base=None;tree_text=tree.read_text();recommended=(root/'lib/data/monorepo.json').read_text()
    for project,(_,_,files) in inputs(tree,public).items():
        cases=catalog['results'][project];expected={x['scenario']:x for x in source['results'][project]['branch_witness']}
        for case in cases['cases']:
            q=payload(project,files,tree_text,prior,recommended,case,cases['now'])
            try:r=invoke(binary,q);metrics=compare(r,q,expected[case['name']])
            except Exception as e:raise ValueError(f'{project}/{case["name"]}: {e}') from e
            totals.update(metrics)
            if project==PI and case['name']=='mixed_age':base=q,r
    equal(dict(totals),dict(flattened=202,branches=79,members=168,first_drops=26,pending_drops=8,equal_occurrences=12));require(base is not None)
    q0,r0=base
    for kind in ('duplicate','unknown','skip_response','wrong_kind','invalid_docker_digest','basis','tree','wrong_runtime','missing_node','missing_action','stale_node','future','source_absent','response_unobserved','reorder','raw_reorder','trusted_deny'):
        q=copy.deepcopy(q0);rows=q['observed']['responses'];node=next(x for x in rows if x['key']==dict(datasource='node-version',package_name='node'));action=next(x for x in rows if x['key']==dict(datasource='github-tags',package_name='actions/checkout'));docker=next(x for x in rows if x['key']['datasource']=='docker')
        bad=kind in ('duplicate','unknown','skip_response','wrong_kind','invalid_docker_digest','basis','tree','wrong_runtime')
        if kind=='duplicate':rows.append(copy.deepcopy(node))
        elif kind=='unknown':node['key']['package_name']='unknown'
        elif kind=='skip_response':node['key']=dict(datasource='github-runners',package_name='ubuntu')
        elif kind=='wrong_kind':node['response']=copy.deepcopy(action['response'])
        elif kind=='invalid_docker_digest':docker['response']['response']['raw_releases'][0]['digest']='sha256:'+'0'*64
        elif kind=='basis':q['observed']['basis']['base']='b'*40
        elif kind=='tree':q['trusted']['tree_fixture_sha256']='b'*64
        elif kind=='wrong_runtime':q['trusted']['policy']['runtime_version']='13.0.0'
        elif kind=='missing_node':rows.remove(node)
        elif kind=='missing_action':rows.remove(action)
        elif kind=='stale_node':node['response']['response']['observed_at']-=1
        elif kind=='future':node['response']['response']['observed_at']=q['observed']['now']+1
        elif kind=='source_absent':node['source']['url']=None
        elif kind=='response_unobserved':node['response']['response']=dict(status='unobserved')
        elif kind=='reorder':rows.reverse()
        elif kind=='raw_reorder':node['response']['response']['raw_releases'].reverse()
        elif kind=='trusted_deny':q['trusted']['policy']['automerge']=False
        r=invoke(binary,q,not bad)
        if bad:continue
        safe(r,q)
        if kind in ('missing_node','stale_node','future','source_absent','response_unobserved'):
            require(not r['finite_complete_tree_source_candidate_complete']);require(all(not x['complete']for x in r['occurrence_reviews']if x['name']=='node' and x['manager'] in ('npm','nodenv')))
            require(not any(x['name']=='node'for x in r['flattened']))
        elif kind=='missing_action':
            require(not r['finite_complete_tree_source_candidate_complete']);require(all(not x['complete']for x in r['occurrence_reviews']if x['name']=='actions/checkout'))
            require(not any(x['name']=='actions/checkout'for x in r['flattened']))
        elif kind=='reorder':equal(r,r0)
        elif kind=='raw_reorder':require(r['observation_sha256']!=r0['observation_sha256'])
        elif kind=='trusted_deny':equal(r['flattened'],r0['flattened']);equal(r['branches'],r0['branches']);require(r['trusted_sha256']!=r0['trusted_sha256'])
    return dict(revision=REVISION,source_native_differences=0,**totals,negative_controls=17,artifact_complete=False,executable=False)

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',required=True,type=Path);p.add_argument('--tree-json',required=True,type=Path);p.add_argument('--public-root',required=True,type=Path);p.add_argument('--supplied-source-json',required=True,type=Path);p.add_argument('--binary',required=True,type=Path);a=p.parse_args();print(json.dumps(native(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.binary),indent=2))
if __name__=='__main__':main()
