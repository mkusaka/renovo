"""Joint original raw-pin and nonpin ordinary npm source branch evidence."""
import argparse
import copy
import json
from pathlib import Path
import subprocess
import sys
from collections import Counter

from best_practices_composite_oracle import PROFILES,ROOT,digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from group_merge_oracle import BASE
from original_full_lifecycle_scope_oracle import capture,validate,member_key
from original_full_raw_pin_native_oracle import metadata_record
from public_corpus import read_files


def payload(project,files,source,recommended,case):
    lock=PROFILES[project]['lock'];rules=source['raw_rules_text'];basis=dict(base=BASE,config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(rules),recommended_groups_sha256=digest(recommended));catalogs={r['key']:r for r in case['response_catalogs']};old=[];raw=[]
    for row in case['lookups']:
        if row['dep_type'] not in ('dependencies','devDependencies'):continue
        response=catalogs['npm|'+row['package_name']]['response'];identity=dict(dep_type=row['dep_type'],dep_name=row['name'],current_version=row['locked'] or row['current_value'],source=dict(status='observed',url=row['source_url']));record=metadata_record(identity,response,case['now']);raw.append(record);old.append(dict(**identity,releases=[dict(version=r['version'],published=r['published']) for r in record['response']['raw_releases'] if '-' not in r['version']]))
    return dict(schema=1,profile=dict(basis=dict(basis),config=files['renovate.json5'],manifest=files['package.json'],lock=files[lock],rules=rules,recommended_groups=recommended),observed=dict(basis=dict(basis),origin='synthetic_finite',now=case['now'],declarations=old),source_catalog=dict(observed=dict(basis=dict(basis),declarations=raw),trusted=dict(basis=dict(basis),max_response_age_seconds=10)),trusted=dict(basis=dict(basis),automerge=True,runtime=PROFILES[project]['runtime'],runtime_version=PROFILES[project]['runtime_version'],allowed_options=['yarnDedupeHighest'] if project==ESLINT else [],dashboard=True,approval_required=False,concurrent_limit=3,hourly_limit=1,open_prs=2,created_this_hour=0))


def invoke(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-original-npm-branch-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=90)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f'native original npm branch rejected input: {p.stderr.decode(errors="replace")}')
    return load(p.stdout)


def safe(r,q):
    equal(r['basis'],q['profile']['basis']);equal([r['origin'],r['now'],r['scope']],[q['observed']['origin'],q['observed']['now'],'original_ordinary_npm_source_branch_stage']);require(not any(r[k] for k in ('actual_registry_verified','full_config_supported','full_repository_plan','artifact_complete','executable')))
    require(not r['source_catalog']['actual_registry_response_verified'] and not r['source_catalog']['executable']);require(all(not p['executable'] for p in r['flattened']));require(all(not b['merge_authorized'] and not b['executable'] for b in r['branches']))


def source_shape(native,source):return {k:native[k] for k in source}


def compare_case(r,q,case):
    safe(r,q);actual_rows=r['declarations'];expected_decls=[u for u in case['lookups'] if u['dep_type'] in ('dependencies','devDependencies')];equal([(d['key']['dep_type'],d['key']['dep_name']) for d in actual_rows],[(d['dep_type'],d['name']) for d in expected_decls]);
    if not r['finite_ordinary_source_branch_scope_complete']:
        raise ValueError(f"native ordinary holds: {[(d['key']['dep_name'],d['status']) for d in actual_rows if d['status']!='reviewed']}")
    expected_flat=[u for u in case['isolated']['ordinary']['flat'] if u['type']!='lockFileMaintenance'];actual=r['flattened'];equal(len(actual),len(expected_flat));effects={(d['dep_type'],d['name'],e['type']):e for d in expected_decls for e in d['effective']}
    for i,(p,u) in enumerate(zip(actual,expected_flat,strict=True)):
        try:equal(source_shape(p,u),u);e=effects[(p['dep_type'],p['name'],p['type'])];equal([p['lookup_effective_age_seconds'],p['emitted_effective_age_seconds'],p['source_is_bump']],[e['lookup_age_seconds'],e['age_seconds'],e['source_is_bump']]);equal(p['emitted_candidate_coverage'] is not None,p['source_is_bump']);equal(p['pin_age_exempt'],p['type']=='pin');require(p['candidate_coverage']['candidate_complete'])
        except Exception as e:
            diff={k:(p.get(k),v) for k,v in u.items() if json.dumps(p.get(k),sort_keys=True)!=json.dumps(v,sort_keys=True)}
            raise ValueError(f"flattened {i}: native {p['name']} {p['type']} {p['source_branch_name']} vs source {u['name']} {u['type']} {u['source_branch_name']}: {diff or e}") from e
    equal([index for d in actual_rows for index in d['flattened_indices']],list(range(len(actual))))
    for d in actual_rows:
        require(d['status']=='reviewed');raw=d['raw_pin_review'];md=d['source_metadata_review'];require((raw is None)!=(md is None))
        if raw is not None:require(raw['stage_status']=='complete_source_stage_review' and raw['source_metadata_review'] is not None)
        else:equal(md['status'],'reviewed')
    expected_branches=[b for b in case['isolated']['ordinary']['branches'] if b['name']!='renovate/lock-file-maintenance'];equal(len(r['branches']),len(expected_branches))
    for b,s in zip(r['branches'],expected_branches,strict=True):
        equal([b[k] for k in ('name','group','slug','pending','auto','platform','mode','minimum_group_size')],[s[k] for k in ('name','group','slug','pending','auto','platform','mode','minimum_group_size')]);require(b['finite_membership_complete']);equal([source_shape(actual[i],member) for i,member in zip(b['member_indices'],s['members'],strict=True)],s['members'])
    actual_drops=[dict(branch=d['branch'],reason=d['reason'],winner=None if d['winner_index'] is None else list(member_key(actual[d['winner_index']])),discard=list(member_key(actual[d['discard_index']]))) for d in r['membership_drops']];equal(actual_drops,case['ordinary_membership_drops']);drop_types=Counter(d['reason'] for d in actual_drops)
    return dict(flattened=len(actual),branches=len(r['branches']),members=sum(len(b['member_indices']) for b in r['branches']),pin_collisions=drop_types['first_declaration_value_collision'],pending_drops=drop_types['pending_member_in_ready_branch'])


def native(root,public,binary,reference):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();totals=Counter();base=None
    for project,source in reference['results'].items():
        validate(project,source);files=read_files(public/project,inv[project]['files'])
        for case in source['reports']:
            q=payload(project,files,source,recommended,case);r=invoke(binary,q);metrics=compare_case(r,q,case);totals.update(metrics)
            if project==PI and case['scenario']=='mixed_ready_pending':base=(q,r,case)
    equal(dict(totals),dict(flattened=166,branches=68,members=153,pin_collisions=7,pending_drops=6));require(base is not None)
    q0,r0,case=base;negative=0
    for kind in ('observed_basis','metadata_basis','trusted_basis','raw_response_projection_mismatch','wrong_current','extra_observation','missing_metadata','missing_legacy','stale','future','unobserved_source','unobserved_latest','wrong_trusted_runtime','raw_order','trusted_deny'):
        q=copy.deepcopy(q0);old=q['observed']['declarations'];raw=q['source_catalog']['observed']['declarations'];row=next(d for d in raw if d['dep_name']=='@types/node');obs=next(d for d in old if d['dep_name']=='@types/node');response=row['response']
        if kind=='observed_basis':q['observed']['basis']['base']='b'*40
        elif kind=='metadata_basis':q['source_catalog']['observed']['basis']['base']='b'*40
        elif kind=='trusted_basis':q['trusted']['basis']['base']='b'*40
        elif kind=='raw_response_projection_mismatch':response['raw_releases'][0]['published']-=1
        elif kind=='wrong_current':obs['current_version']='0.0.1'
        elif kind=='extra_observation':old.append(dict(**copy.deepcopy(obs)|{'dep_name':'not-original'}))
        elif kind=='missing_metadata':raw.remove(row)
        elif kind=='missing_legacy':old.remove(obs)
        elif kind=='stale':response['observed_at']-=1
        elif kind=='future':response['observed_at']=q['observed']['now']+1
        elif kind=='unobserved_source':row['source']={'status':'unobserved'};obs['source']={'status':'unobserved'}
        elif kind=='unobserved_latest':response['latest']={'status':'unobserved'}
        elif kind=='wrong_trusted_runtime':q['trusted']['runtime_version']='13.0.0'
        elif kind=='raw_order':response['raw_releases'].reverse()
        elif kind=='trusted_deny':q['trusted']['automerge']=False
        holds={'missing_metadata','missing_legacy','stale','future','unobserved_source','unobserved_latest'}
        if kind in holds:
            r=invoke(binary,q);safe(r,q);require(not r['finite_ordinary_source_branch_scope_complete']);require(all(not b['finite_membership_complete'] for b in r['branches']));target=next(d for d in r['declarations'] if d['key']['dep_name']=='@types/node');require(not target['flattened_indices'])
        elif kind in ('raw_order','trusted_deny'):
            r=invoke(binary,q);safe(r,q);compare_case(r,q,case);equal(r['flattened'],r0['flattened']);equal(r['branches'],r0['branches']);require(r['identity_sha256']!=r0['identity_sha256'])
        else:invoke(binary,q,False)
        negative+=1
    return dict(revision=REVISION,source_native_differences=0,actual_ordinary_declarations=19,scenarios=10,negative_or_identity_controls=negative,**totals,actual_registry_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary,capture(a.root,a.public,a.sources)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original ordinary npm source branch comparison failed')

if __name__=='__main__':main()
