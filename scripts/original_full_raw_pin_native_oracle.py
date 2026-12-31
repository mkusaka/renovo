"""Raw metadata-aware pin/replace on every original caret declaration.

Compare actual joint source lookup plus the older independently measured
raw-current and intermediate generation cases. No artifact or operations.
"""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES,ROOT,digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from group_merge_oracle import BASE
from original_full_lifecycle_scope_oracle import capture as capture_full
from raw_pin_stage_oracle import capture as capture_raw,SCENARIOS as RAW_SCENARIOS,request_for as raw_request,compare_native as compare_raw
from public_corpus import read_files

MAX_SECONDS=253402300799


def seconds(value):return None if value is None else int(datetime.fromisoformat(value.replace('Z','+00:00')).timestamp())


def metadata_record(identity,response,now):
    latest=response.get('tags',{}).get('latest');raw=[dict(version=r['version'],published=seconds(r.get('releaseTimestamp')),deprecated=r.get('isDeprecated'),source_stable=r.get('isStable')) for r in response['releases']]
    latest=dict(status='observed_absent') if latest is None else dict(status='present',version=latest)
    return dict(**copy.deepcopy(identity),response=dict(status='observed',observed_at=now-10,latest=latest,raw_releases=raw))


def payload(project,files,source,recommended,case):
    lock=PROFILES[project]['lock'];rules=source['raw_rules_text'];basis=dict(base=BASE,config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(rules),recommended_groups_sha256=digest(recommended));catalogs={row['key']:row for row in case['response_catalogs']};old=[];raw=[];expected={}
    for row in case['lookups']:
        if row['dep_type']!='devDependencies' or not row['current_value'].startswith('^'):continue
        response=catalogs['npm|'+row['package_name']]['response'];identity=dict(dep_type=row['dep_type'],dep_name=row['name'],current_version=row['locked'],source=dict(status='observed',url=row['source_url']));record=metadata_record(identity,response,case['now']);raw.append(record)
        old.append(dict(**identity,releases=[dict(version=r['version'],published=r['published']) for r in record['response']['raw_releases'] if '-' not in r['version']]))
        expected[row['name']]=row
    require(expected);q=dict(schema=1,profile=dict(basis=dict(basis),config=files['renovate.json5'],manifest=files['package.json'],lock=files[lock],rules=rules,recommended_groups=recommended),observed=dict(basis=dict(basis),origin='synthetic_finite',now=case['now'],declarations=old))
    q['source_catalog']=dict(observed=dict(basis=dict(basis),declarations=raw),trusted=dict(basis=dict(basis),max_response_age_seconds=10));return q,expected


def raw_output(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-raw-pin-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=60)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f'native explicit raw pin rejected input: {p.stderr.decode(errors="replace")}')
    return p.stdout


def invoke(binary,q,valid=True):
    out=raw_output(binary,q,valid);return None if out is None else load(out)


def safety(report,q):
    equal(report['basis'],q['profile']['basis']);equal([report['origin'],report['now']],[q['observed']['origin'],q['observed']['now']]);require(not any(report[k] for k in ('full_config_supported','full_repository_plan','registry_availability_verified','artifact_complete','executable')))
    c=report['source_catalog'];require(not c['actual_registry_response_verified'] and not c['executable']);equal(c['max_response_age_seconds'],q['source_catalog']['trusted']['max_response_age_seconds'])
    require(all(not row['executable'] for row in report['declarations']))


def final_rows(row):
    return [dict(type=u['final_type'],bucket=u['bucket'],release=u['release'],value=u['manifest_value'],pending=u['pending'],pending_versions=u['pending_versions'],lockfile_update=u['explicit_lockfile_update']) for i,u in enumerate(row['intermediate']) if i in row['final_ordinary_indices']]


def compare_joint(report,q,expected):
    safety(report,q);actual={row['key']['dep_name']:row for row in report['declarations']};require(set(actual)==set(expected));metrics=dict(rows=0,pins=0,ordinary=0,conflict=0,filtered=0)
    for name,source in expected.items():
        row=actual[name];metadata=row.get('source_metadata_review');require(metadata is not None)
        try:
            equal(row['stage_status'],'complete_source_stage_review');equal([row['actual_locked'],row['reported_current'],row['key']['dependency']['current'],row['configured_range_strategy'],row['ordinary_range_strategy'],row['versioning']],[source['locked'],source['source_current'],source['current_value'],'pin','replace',source['versioning']]);pin,=([u for u in source['updates'] if u['type']=='pin']);equal([row['pin']['source_pin_value'],row['pin']['release']],[pin['value'],pin['release']]);require(row['pin']['age_exempt'] and not row['pin']['executable']);equal(row['lookup_current'],pin['release']);equal(metadata['raw_lookup_current'],row['lookup_current']);equal(metadata['raw_current_conflicts_installed'],row['lookup_conflicts_installed_lock']);equal(metadata['raw_current_observed'],row['lookup_current_in_finite_catalog']);equal(metadata['response_age_seconds'],10);require(not metadata['executable']);equal(row['pin']['conflicts_installed_lock'],row['lookup_conflicts_installed_lock']);
            target=[{k:u[k] for k in ('type','bucket','release','value','pending','pending_versions','lockfile_update')} for u in source['updates'] if u['type'] in ('patch','minor','major')];equal(final_rows(row),target)
            admitted={c['version'] for c in metadata['filtered_rows'] if c['status']=='admitted'};actual_admitted={c['release'] for c in row['candidates'] if c['status'] in ('eligible','pending')};require(actual_admitted==admitted)
        except Exception as e:raise ValueError(f'{name}: stage {row["stage_status"]}, metadata {metadata["status"]}: {e}') from e
        metrics['rows']+=1;metrics['pins']+=1;metrics['ordinary']+=len(target);metrics['conflict']+=row['lookup_conflicts_installed_lock'];metrics['filtered']+=len(admitted)
    require(report['finite_named_raw_stage_complete']);return metrics


def attach_legacy(q):
    q=copy.deepcopy(q);basis=q['profile']['basis'];raw=[]
    for row in q['observed']['declarations']:
        record={k:copy.deepcopy(row[k]) for k in ('dep_type','dep_name','current_version','source')};releases=[dict(**r,deprecated=None,source_stable=None) for r in row['releases']];record['response']=dict(status='observed',observed_at=q['observed']['now']-10,latest=dict(status='present',version=releases[-1]['version']),raw_releases=releases);raw.append(record)
    q['source_catalog']=dict(observed=dict(basis=dict(basis),declarations=raw),trusted=dict(basis=dict(basis),max_response_age_seconds=10));return q


def native(root,public,binary,reference,raw_source,old_binary=None):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();totals=dict(rows=0,pins=0,ordinary=0,conflict=0,filtered=0);old_bytes=0;bases={}
    for project,source in reference['results'].items():
        files=read_files(public/project,inv[project]['files'])
        for case in source['reports']:
            q,expected=payload(project,files,source,recommended,case);r=invoke(binary,q);metrics=compare_joint(r,q,expected)
            for k,v in metrics.items():totals[k]+=v
            if old_binary is not None and case['scenario']=='current_only':
                legacy=copy.deepcopy(q);del legacy['source_catalog'];equal(raw_output(binary,legacy).hex(),raw_output(old_binary,legacy).hex());old_bytes+=1
            if case['scenario']=='current_only':bases[project]=(q,r,expected)
    equal([totals['rows'],totals['pins'],totals['ordinary'],totals['conflict']],[70,70,61,0]);drift=0;prior_rows=0;conflict_example=None
    for project in raw_source:
        for scenario in RAW_SCENARIOS:
            prior,source=raw_request(project,scenario,recommended);q=attach_legacy(prior);r=invoke(binary,q);safety(r,q);prior_rows+=compare_raw(r,source)
            for row in r['declarations']:
                md=row['source_metadata_review'];equal(md['raw_current_conflicts_installed'],row['lookup_conflicts_installed_lock']);drift+=bool(row['lookup_conflicts_installed_lock'])
                if row['key']['dep_name']=='@types/node' and row['lookup_conflicts_installed_lock'] and md['raw_current_observed']:conflict_example=(q,row['key']['dep_name'],row['lookup_current'])
            if old_binary is not None and scenario=='lock_and_targets':equal(raw_output(binary,prior).hex(),raw_output(old_binary,prior).hex());old_bytes+=1
    equal([prior_rows,drift],[29,7]);require(conflict_example is not None)
    base,baseline,_=bases[PI];negative=0
    for kind in ('observed_basis','trusted_basis','wrong_current','response_mismatch','extra_metadata','duplicate_raw','missing_timestamp','bad_max_age','missing_declaration','response_unobserved','latest_unobserved','source_unobserved','stale','future_response','empty_raw','invalid_label','admitted_prerelease','conflict_and_prerelease','raw_order','freshness_policy'):
        q=copy.deepcopy(base);catalog=q['source_catalog'];metadata=catalog['observed']['declarations'];legacy=q['observed']['declarations'];row=next(d for d in metadata if d['dep_name']=='@types/node');old=next(d for d in legacy if d['dep_name']=='@types/node');response=row['response'];name=row['dep_name']
        if kind=='observed_basis':catalog['observed']['basis']['base']='b'*40
        elif kind=='trusted_basis':catalog['trusted']['basis']['base']='b'*40
        elif kind=='wrong_current':row['current_version']='0.0.1'
        elif kind=='response_mismatch':response['raw_releases'][0]['published']-=1
        elif kind=='extra_metadata':metadata.append(dict(**copy.deepcopy(row)|{'dep_name':'oxlint'}))
        elif kind=='duplicate_raw':response['raw_releases'].append(copy.deepcopy(response['raw_releases'][0]))
        elif kind=='missing_timestamp':del response['raw_releases'][0]['published']
        elif kind=='bad_max_age':catalog['trusted']['max_response_age_seconds']=MAX_SECONDS+1
        elif kind=='missing_declaration':metadata.remove(row)
        elif kind=='response_unobserved':row['response']={'status':'unobserved'}
        elif kind=='latest_unobserved':response['latest']={'status':'unobserved'}
        elif kind=='source_unobserved':row['source']={'status':'unobserved'};old['source']={'status':'unobserved'}
        elif kind=='stale':response['observed_at']-=1
        elif kind=='future_response':response['observed_at']=q['observed']['now']+1
        elif kind=='empty_raw':response['raw_releases']=[]
        elif kind=='invalid_label':response['raw_releases'][0]['version']='unknown'
        elif kind in ('admitted_prerelease','conflict_and_prerelease'):
            if kind=='conflict_and_prerelease':
                q,name,current=copy.deepcopy(conflict_example);catalog=q['source_catalog'];row=next(d for d in catalog['observed']['declarations'] if d['dep_name']==name);response=row['response']
            else:current=row['current_version']
            response['latest']={'status':'observed_absent'};current_release=next(v for v in response['raw_releases'] if v['version']==current);current_release['source_stable']=False
            ma,mi,pa=map(int,current.split('.'));response['raw_releases'].append(dict(version=f'{ma}.{mi+1}.{pa}-alpha.1',published=q['observed']['now']-1000000,deprecated=None,source_stable=False))
        elif kind=='raw_order':
            q=copy.deepcopy(conflict_example[0]);catalog=q['source_catalog'];row=next(d for d in catalog['observed']['declarations'] if d['dep_name']==name);response=row['response'];before=invoke(binary,q);response['raw_releases'].reverse()
        elif kind=='freshness_policy':catalog['trusted']['max_response_age_seconds']=11
        holds={'missing_declaration':None,'response_unobserved':'held_unobserved_response','latest_unobserved':'held_unobserved_latest','source_unobserved':'held_unobserved_source','stale':'held_stale_response','future_response':'held_future_response','empty_raw':'held_empty_raw_response','invalid_label':'held_unsupported_release_label','admitted_prerelease':'held_admitted_prerelease','conflict_and_prerelease':'held_raw_current_conflict'}
        if kind in holds:
            r=invoke(binary,q);safety(r,q);target=next(d for d in r['declarations'] if d['key']['dep_name']==name);require(not r['finite_named_raw_stage_complete'] and target['pin'] is None and not target['final_ordinary_indices']);require(target['stage_status'] in ('held_explicit_source_metadata','held_unsupported_pre_lookup'))
            if holds[kind] is None:require('source_metadata_review' not in target)
            else:equal(target['source_metadata_review']['status'],holds[kind])
        elif kind=='raw_order':
            r=invoke(binary,q);safety(r,q);require(r['observation_sha256']!=before['observation_sha256']);equal([final_rows(d) for d in r['declarations']],[final_rows(d) for d in before['declarations']]);equal([d['pin'] for d in r['declarations']],[d['pin'] for d in before['declarations']])
        elif kind=='freshness_policy':
            r=invoke(binary,q);safety(r,q);equal(r['observation_sha256'],baseline['observation_sha256']);require(r['source_catalog']['freshness_policy_sha256']!=baseline['source_catalog']['freshness_policy_sha256']);equal([final_rows(d) for d in r['declarations']],[final_rows(d) for d in baseline['declarations']])
        else:invoke(binary,q,False)
        negative+=1
    return dict(revision=REVISION,source_native_differences=0,actual_caret_identities=14,joint_scenarios=10,joint=totals,prior_explicit_source_rows=prior_rows,prior_raw_current_conflicts=drift,negative_or_identity_controls=negative,legacy_exact_byte_controls=old_bytes,actual_registry_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);p.add_argument('--old-binary',type=Path);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary,capture_full(a.root,a.public,a.sources),capture_raw(a.root,a.public,a.sources),a.old_binary),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('whole original explicit raw metadata pin comparison failed')

if __name__=='__main__':main()
