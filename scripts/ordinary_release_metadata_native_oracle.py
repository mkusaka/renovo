"""Explicit source metadata mode of the same ordinary composite, old mode preserved."""
import argparse
import copy
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES,ROOT,invoke,request_for,digest
from best_practices_oracle import equal,PI
from compare import REVISION,load,require
from ordinary_release_metadata_oracle import SCENARIOS,NOW,capture,rank,stable
from public_corpus import read_files

MAX_SECONDS=253402300799


def payload(profile,files,source,recommended,scenario):
    old=[];raw=[]
    for row in source['reports']:
        case=next(c for c in row['cases'] if c['scenario']==scenario)
        identity=dict(dep_type=row['dep_type'],dep_name=row['name'],current_version=row['locked'],source=dict(status='observed',url=row['source_url']))
        old.append(dict(**identity,releases=[dict(version=r['version'],published=r['published']) for r in case['raw'] if '-' not in r['version']]))
        latest=dict(status='observed_absent') if case['latest'] is None else dict(status='present',version=case['latest'])
        raw.append(dict(**copy.deepcopy(identity),response=dict(status='observed',observed_at=NOW-10,latest=latest,raw_releases=copy.deepcopy(case['raw']))))
    basis_source=dict(rulesDigest=source['catalog_digest'],rulesText=source['raw_rules_text']);q=request_for(profile,files,basis_source,dict(declarations=old),recommended);q['scope']='ordinary_separate_buckets';basis=q['profile']['basis']
    q['source_catalog']=dict(observed=dict(basis=dict(basis),declarations=raw),trusted=dict(basis=dict(basis),max_response_age_seconds=10));return q


def sha(value):return isinstance(value,str) and len(value)==64 and all(c in '0123456789abcdef' for c in value)


def safe(report,q,metadata=True):
    equal(report['basis'],q['profile']['basis']);equal([report['scope'],report['origin'],report['now']],['ordinary_separate_buckets','synthetic_finite',NOW])
    require(not any(report[k] for k in ('full_config_supported','full_repository_plan','registry_availability_verified','artifact_complete','executable')))
    require(sha(report['observation_sha256']) and sha(report['trusted_sha256']))
    if metadata:
        info=report['source_catalog'];require(not info['actual_registry_response_verified'] and not info['executable']);equal(info['max_response_age_seconds'],q['source_catalog']['trusted']['max_response_age_seconds']);require(sha(info['observation_sha256']) and sha(info['freshness_policy_sha256']))
    else:require('source_catalog' not in report and all('source_catalog' not in row for row in report['declarations']))


def rows_of(report):return {(r['key']['dep_type'],r['key']['dep_name']):r for r in report['declarations'] if r['key']['dep_type'] in ('dependencies','devDependencies')}


def selected(row):return {r['key']['target'] for r in row['candidates'] if r['status']=='selected_in_finite_separate_buckets_scope'}


def reason(row,case,target):
    current=case['lookup_current'];c=next((r for r in case['raw'] if r['version']==current),None);v=rank(target['version']);old=rank(current);latest=case['latest'];policy=row['filter_policy'];mode=row['post_versioning']
    if v<=old:return 'current_or_older'
    if policy['ignore_deprecated'] and c is not None and c['deprecated'] is not True and target['deprecated'] is True:return 'deprecated_from_clean_current'
    if v[0]-old[0]>policy['max_major_increment']:return 'maximum_major_increment'
    if policy['respect_latest'] and latest is not None and old<=rank(latest)<v:return 'above_latest'
    if policy['ignore_unstable'] and not stable(target['version'],target['source_stable'],mode):
        if c is not None and stable(current,c['source_stable'],mode) or v[0]!=old[0] or (mode!='node' and v[:3]!=old[:3]):return 'unstable'
    return 'admitted'


def compare(report,q,source,scenario):
    safe(report,q);rows=rows_of(report);require(set(rows)=={(r['dep_type'],r['name']) for r in source['reports']});counts=dict(metadata=0,filtered=0,drift=0,admitted_prerelease_hold=0,ordinary_source_members=0)
    for s in source['reports']:
        case=next(c for c in s['cases'] if c['scenario']==scenario);row=rows[(s['dep_type'],s['name'])];f=row['source_catalog'];mode=s['post_versioning'];counts['metadata']+=1
        require(not f['executable'] and sha(f['input_sha256']));equal([f['response_observed_at'],f['response_age_seconds']],[NOW-10,10]);equal([f['latest_status'],f['latest_version']],["observed_absent" if case['latest'] is None else 'present',case['latest']])
        policy=f['policy'];equal([policy['versioning'],policy['range_strategy'],policy['respect_latest'],policy['ignore_deprecated'],policy['ignore_unstable'],policy['max_major_increment']],[mode,s['strategy'],True,True,True,500]);require('pre_lookup_coverage' in policy and 'post_source_coverage' in policy)
        current=case['lookup_current'];conflict=current!=s['locked'];current_row=next((r for r in case['raw'] if r['version']==current),None)
        equal([f['raw_lookup_current'],f['raw_current_conflicts_installed'],f['raw_current_observed'],f['raw_current_deprecated'],f['raw_current_stable']],
             [current,conflict,current_row is not None,None if current_row is None else current_row['deprecated'] is True,None if current_row is None else stable(current,current_row['source_stable'],mode)])
        expected=[dict(**r,stable_under_source_versioning=stable(r['version'],r['source_stable'],mode),status=reason(s,case,r)) for r in case['raw']];equal(f['filtered_rows'],expected)
        admitted=[r['version'] for r in f['filtered_rows'] if r['status']=='admitted'];equal(admitted,case['source_filter']);counts['filtered']+=len(admitted)
        pre=any('-' in v for v in admitted)
        status='held_raw_current_conflict' if conflict else 'held_admitted_prerelease' if pre else 'reviewed';equal(f['status'],status)
        counts['drift']+=conflict;counts['admitted_prerelease_hold']+=pre and not conflict
        if conflict or pre:
            equal(row['status'],'held_source_catalog_metadata');require(not row['candidates']);continue
        require(set(c['key']['target'] for c in row['candidates'])==set(admitted))
        if s['strategy']=='bump' or s['declared']==s['locked']:
            expected_members={u['release'] for u in case['lookup_updates'] if u['type'] in ('patch','minor','major') and not u['pending']}
            require(selected(row)==expected_members);counts['ordinary_source_members']+=len(expected_members)
    return counts


def select_declaration(q,key,metadata=True):
    rows=q['source_catalog']['observed']['declarations'] if metadata else q['observed']['declarations'];return next(r for r in rows if (r['dep_type'],r['dep_name'])==key)


def raw_output(binary,q):
    p=subprocess.run([binary,'inspect-best-practices-composite'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=45,check=True);require(not p.stderr);return p.stdout


def rehash_profile(q,key,text):
    q['profile'][key]=text;field=dict(config='config_sha256',manifest='manifest_sha256',lock='lock_sha256',rules='rules_sha256')[key]
    for part in (q['profile'],q['observed'],q['trusted'],q['source_catalog']['observed'],q['source_catalog']['trusted']):part['basis'][field]=digest(text)


def native(root,public,binary,reference,old_binary=None):
    inventory=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();totals=dict(metadata=0,filtered=0,drift=0,admitted_prerelease_hold=0,ordinary_source_members=0);bases={};identities=set();legacy=0
    for project,source in reference['results'].items():
        files=read_files(public/project,inventory[project]['files']);profile=PROFILES[project]
        for scenario in SCENARIOS:
            q=payload(profile,files,source,recommended,scenario);r=invoke(binary,q);metrics=compare(r,q,source,scenario)
            for k,value in metrics.items():totals[k]+=value
            identity=r['observation_sha256']
            # Different scenario labels can intentionally produce identical
            # response bytes (e.g. baseline and known-absent tag with another
            # control), so compare their bound metadata instead of labels.
            identities.add(identity)
            if scenario=='base':bases[project]=q
            if old_binary is not None and scenario in ('base','latest_lower','deprecated_target_current_clean'):
                old=copy.deepcopy(q);del old['source_catalog'];a=raw_output(old_binary,old);b=raw_output(binary,old);equal(a.decode(),b.decode());safe(load(b),old,False);legacy+=1
    base=bases[PI];original=invoke(binary,base);key=('devDependencies','oxlint');old=copy.deepcopy(base);del old['source_catalog'];old_out=invoke(binary,old);safe(old_out,old,False);require(original['observation_sha256']!=old_out['observation_sha256'] and original['trusted_sha256']!=old_out['trusted_sha256'])
    negative=0
    for kind in ('observed_basis','trusted_basis','old_basis','bad_lock','wrong_current','wrong_source','duplicate_declaration','duplicate_raw','foreign_declaration','projection_omission','projection_timestamp','missing_source_field','unknown_release_field','bad_max_age','missing_evidence','unobserved_response','unobserved_latest','unobserved_source','stale_response','future_response','invalid_latest','invalid_release','huge_prerelease','empty_raw_response','observed_at_boundary','trusted_freshness_change','declaration_order','latest_lower_identity'):
        q=copy.deepcopy(base);raw=select_declaration(q,key);basic=select_declaration(q,key,False);response=raw['response']
        if kind=='observed_basis':q['source_catalog']['observed']['basis']['base']='b'*40
        elif kind=='trusted_basis':q['source_catalog']['trusted']['basis']['base']='b'*40
        elif kind=='old_basis':q['observed']['basis']['base']='b'*40
        elif kind=='bad_lock':rehash_profile(q,'lock','invalid lock\n')
        elif kind=='wrong_current':raw['current_version']='1.0.0'
        elif kind=='wrong_source':raw['source']['url']='https://example.invalid/other'
        elif kind=='duplicate_declaration':q['source_catalog']['observed']['declarations'].append(copy.deepcopy(raw))
        elif kind=='duplicate_raw':response['raw_releases'].append(copy.deepcopy(response['raw_releases'][0]))
        elif kind=='foreign_declaration':raw['dep_name']='foreign'
        elif kind=='projection_omission':basic['releases'].pop()
        elif kind=='projection_timestamp':basic['releases'][0]['published']-=1
        elif kind=='missing_source_field':del response['raw_releases'][0]['source_stable']
        elif kind=='unknown_release_field':response['raw_releases'][0]['unexpected']=True
        elif kind=='bad_max_age':q['source_catalog']['trusted']['max_response_age_seconds']=MAX_SECONDS+1
        elif kind=='missing_evidence':q['source_catalog']['observed']['declarations'].remove(raw)
        elif kind=='unobserved_response':raw['response']={'status':'unobserved'}
        elif kind=='unobserved_latest':response['latest']={'status':'unobserved'}
        elif kind=='unobserved_source':raw['source']={'status':'unobserved'};basic['source']={'status':'unobserved'}
        elif kind=='stale_response':response['observed_at']=NOW-11
        elif kind=='future_response':response['observed_at']=NOW+1
        elif kind=='invalid_latest':response['latest']['version']='latest'
        elif kind=='invalid_release':response['raw_releases'].append(dict(version='invalid-version',published=NOW-1000,deprecated=None,source_stable=None))
        elif kind=='huge_prerelease':response['raw_releases'].append(dict(version='2.0.0-9007199254740992',published=NOW-1000,deprecated=None,source_stable=None))
        elif kind=='empty_raw_response':response['raw_releases']=[];basic['releases']=[]
        elif kind=='observed_at_boundary':response['observed_at']=NOW
        elif kind=='trusted_freshness_change':q['source_catalog']['trusted']['max_response_age_seconds']=11
        elif kind=='declaration_order':q['source_catalog']['observed']['declarations'].reverse();q['observed']['declarations'].reverse()
        elif kind=='latest_lower_identity':response['latest']['version']=response['raw_releases'][1]['version']
        holds={'unobserved_response':'held_unobserved_response','unobserved_latest':'held_unobserved_latest','unobserved_source':'held_unobserved_source','stale_response':'held_stale_response','future_response':'held_future_response','invalid_latest':'held_unsupported_release_label','invalid_release':'held_unsupported_release_label','huge_prerelease':'held_unsupported_release_label','empty_raw_response':'held_empty_raw_response'}
        if kind=='missing_evidence' or kind in holds:
            r=invoke(binary,q);safe(r,q);row=rows_of(r)[key];require(not r['finite_scope_complete'] and not row['candidates']);equal(row['status'],'held_missing_source_catalog' if kind=='missing_evidence' else 'held_source_catalog_metadata')
            if kind in holds:equal(row['source_catalog']['status'],holds[kind])
            require(all(g['merge_preview'] is None and not g['finite_membership_complete'] for g in r['groups']))
        elif kind in ('observed_at_boundary','trusted_freshness_change','declaration_order','latest_lower_identity'):
            r=invoke(binary,q);safe(r,q);row=rows_of(r)[key];before=rows_of(original)[key];require(row['source_catalog']['status']=='reviewed')
            if kind=='observed_at_boundary':equal(row['source_catalog']['response_age_seconds'],0);require(r['observation_sha256']!=original['observation_sha256'] and selected(row)==selected(before))
            elif kind=='trusted_freshness_change':require(r['trusted_sha256']!=original['trusted_sha256'] and selected(row)==selected(before))
            elif kind=='declaration_order':equal(r,original)
            else:require(r['observation_sha256']!=original['observation_sha256'] and selected(row)!=selected(before))
        else:invoke(binary,q,valid=False)
        negative+=1
    require(totals['metadata']==247 and totals['filtered']==428 and totals['drift']==35 and totals['admitted_prerelease_hold']==1 and totals['ordinary_source_members']==87)
    return dict(revision=REVISION,source_metadata_native_checked=True,**totals,negative_or_identity_controls=negative,old_mode_exact_byte_controls=legacy,distinct_observation_identities=len(identities),actual_registry_response_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);p.add_argument('--old-binary',type=Path);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public,a.sources),a.old_binary.resolve(strict=True) if a.old_binary else None),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):sys.exit('explicit source release metadata native comparison failed')

if __name__=='__main__':main()
