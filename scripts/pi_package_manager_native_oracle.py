"""Exact original Pi packageManager candidate/tool review, no runtime execution."""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import ROOT,digest
from best_practices_oracle import PI,equal
from compare import REVISION,load,require
from group_merge_oracle import BASE
from ordinary_release_metadata_oracle import rank,stable
from pi_package_manager_scope_oracle import CURRENT,NOW,AGE,SCENARIOS,capture
from public_corpus import read_files

MAX_SECONDS=253402300799


def seconds(value):return None if value is None else int(datetime.fromisoformat(value.replace('Z','+00:00')).timestamp())


def payload(files,source,recommended,scenario):
    lock='pnpm-lock.yaml';rules=source['raw_rules_text'];basis=dict(base=BASE,config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(rules),recommended_groups_sha256=digest(recommended))
    pm=next(l for l in scenario['lookups'] if l['dep_type']=='packageManager');latest=dict(status='observed_absent') if pm['latest'] is None else dict(status='present',version=pm['latest'])
    releases=[dict(version=r['version'],published=seconds(r.get('releaseTimestamp')),deprecated=r.get('isDeprecated'),source_stable=r.get('isStable')) for r in pm['released']]
    return dict(schema=1,profile=dict(basis=dict(basis),config=files['renovate.json5'],manifest=files['package.json'],lock=files[lock],rules=rules,recommended_groups=recommended),
        observed=dict(basis=dict(basis),origin='synthetic_finite',now=NOW,declared_runtime='pnpm@'+CURRENT,source=dict(status='observed',url=pm['source_url']),response=dict(status='observed',observed_at=NOW-10,latest=latest,raw_releases=releases)),
        trusted=dict(policy=dict(basis=dict(basis),automerge=True,runtime='pnpm',runtime_version=CURRENT,allowed_options=[],dashboard=True,approval_required=False,concurrent_limit=3,hourly_limit=1,open_prs=2,created_this_hour=0),max_response_age_seconds=10))


def invoke(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-package-manager-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=30)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    require(p.returncode==0 and not p.stderr);return load(p.stdout)


def sha(value):return isinstance(value,str) and len(value)==64 and all(c in '0123456789abcdef' for c in value)


def safe(r,q):
    equal(r['basis'],q['profile']['basis']);equal([r['scope'],r['origin'],r['now'],r['current_declaration'],r['source_extraction_locked_version']],['original_pi_package_manager_stage','synthetic_finite',NOW,'pnpm@'+CURRENT,None]);require(sha(r['identity_sha256']) and sha(r['observation_sha256']) and sha(r['trusted_sha256']))
    require(not any(r[k] for k in ('ordinary_branch_collisions_checked','actual_target_runtime_verified','actual_target_graph_verified','full_config_supported','full_repository_plan','registry_availability_verified','artifact_complete','executable')))
    for proposal in r['proposals']:
        require(not any(proposal[k] for k in ('target_runtime_verified','target_runtime_authorized','target_tool_graph_verified','target_application_graph_verified','artifact_complete','executable')))
    tool,application=q['profile']['lock'].removeprefix('---\n').split('\n---\n',1)
    equal(r['old_graphs'],dict(documents=2,tool_document_sha256=digest(tool),application_document_sha256=digest(application),tool_lock_version='9.0',application_lock_version='9.0',tool_specifier=CURRENT,tool_version=CURRENT,
        tool_package_records=17,tool_snapshot_records=17,tool_optional_platform_dependencies=16,application_tool_importer_present=False,tool_graph_checked=True,application_graph_checked=True,actual_old_runtime_execution_verified=False))


def reason(raw,response):
    current=rank(CURRENT);target=rank(raw['version']);current_row=next((r for r in response['raw_releases'] if r['version']==CURRENT),None);latest=response['latest'].get('version')
    if target<=current:return 'current_or_older'
    if current_row is not None and current_row['deprecated'] is not True and raw['deprecated'] is True:return 'deprecated_from_clean_current'
    if target[0]-current[0]>500:return 'maximum_major_increment'
    if latest is not None and current<=rank(latest)<target:return 'above_latest'
    if not stable(raw['version'],raw['source_stable'],'npm'):
        if current_row is not None and stable(CURRENT,current_row['source_stable'],'npm') or target[0]!=current[0] or target[:3]!=current[:3]:return 'unstable'
    return 'admitted'


def compare(r,q,scenario):
    safe(r,q);require(r['finite_source_package_manager_scope_complete']);equal([r['status'],r['source_status'],r['source_url'],r['source_lookup_current'],r['response_observed_at'],r['response_age_seconds']],['reviewed','observed_present','https://github.com/pnpm/pnpm',CURRENT,NOW-10,10])
    response=q['observed']['response'];equal([r['latest_status'],r['latest_version']],[response['latest']['status'],response['latest'].get('version')]);equal(r['current_release_observed'],any(raw['version']==CURRENT for raw in response['raw_releases']))
    policy=r['policy'];equal([policy['versioning'],policy['configured_range_strategy'],policy['source_range_strategy'],policy['respect_latest'],policy['ignore_deprecated'],policy['ignore_unstable'],policy['max_major_increment'],policy['manager_release_age_sync'],policy['synchronized_manager_age_seconds']],['npm','auto','update-lockfile',True,True,True,500,False,None])
    require('pre_lookup_coverage' in policy and 'post_source_coverage' in policy);require({f['kind'] for f in policy['candidates']}=={'patch','minor','major'})
    for f in policy['candidates']:equal([f['effective_age_seconds'],f['source_automerge'],f['source_platform_automerge'],f['source_automerge_type'],f['group_name']],[AGE,True,False,'pr',None])
    expected=[];current=rank(CURRENT)
    for raw in response['raw_releases']:
        status=reason(raw,response);target=rank(raw['version']);kind=None;age=None;pending=None
        if status=='admitted':
            require('-' not in raw['version']);kind='major' if target[0]!=current[0] else 'minor' if target[1]!=current[1] else 'patch';age=AGE;pending=raw['published'] is None or NOW-raw['published']<AGE
        expected.append(dict(**raw,filter_status=status,kind=kind,age_seconds=age,pending=pending))
    equal(r['candidates'],expected)
    branches=[b for b in scenario['branches'] if b['package_manager_preview'] is not None];equal(len(r['proposals']),len(branches))
    expected_merge=dict(status='requested' if q['trusted']['policy']['automerge'] else 'disabled_by_trusted_policy',mode='renovo_managed_pr')
    for proposal,branch in zip(r['proposals'],branches,strict=True):
        member,=branch['members'];equal([proposal['kind'],proposal['bucket'],proposal['source_branch_name'],proposal['group_name'],proposal['group_slug'],proposal['current_value'],proposal['target_version'],proposal['source_new_value'],proposal['source_lockfile_update'],proposal['pending'],proposal['pending_versions']],
            [member['type'],member['bucket'],branch['name'],branch['group'],branch['slug'],CURRENT,member['release'],member['new_value'],member['lockfile_update'],branch['pending'],member['pending_versions']])
        equal([proposal['source_automerge'],proposal['source_platform_automerge'],proposal['source_automerge_type'],proposal['minimum_group_size'],proposal['merge_preview']],[branch['auto'],branch['platform'],branch['mode'],branch['minimum_group_size'],None if branch['pending'] else expected_merge]);equal([proposal['manifest_preview'],proposal['manifest_preview_sha256']],[branch['package_manager_preview'],digest(branch['package_manager_preview'])]);equal([proposal['lock_path'],proposal['source_target_runtime_constraint']],[branch['lock_paths'][0],proposal['target_version']])
    return len(branches)


def rehash(q,key,text):
    q['profile'][key]=text;field=dict(config='config_sha256',manifest='manifest_sha256',lock='lock_sha256',rules='rules_sha256')[key]
    for part in (q['profile'],q['observed'],q['trusted']['policy']):part['basis'][field]=digest(text)


def native(root,public,binary,source):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());files=read_files(public/PI,inv[PI]['files']);recommended=(root/'lib/data/monorepo.json').read_text();branches=negative=0;identities=set()
    for scenario in source['source_rows']:
        q=payload(files,source,recommended,scenario);r=invoke(binary,q);branches+=compare(r,q,scenario);identities.add(r['observation_sha256'])
    ready=next(s for s in source['source_rows'] if s['scenario']=='highest_pending_minor');base=payload(files,source,recommended,ready);original=invoke(binary,base)
    for kind in ('observed_basis','trusted_basis','config','manifest_runtime','tool_prefix','app_graph','no_tool_document','wrong_declared','wrong_source','target_runtime_as_trusted','duplicate_release','future_timestamp','missing_stability','unknown_field','bad_max_age','response_unobserved','latest_unobserved','source_unobserved','source_absent','stale','future_response','empty_raw','invalid_latest','build_label','trusted_deny','freshness_change','observed_now','raw_order'):
        q=copy.deepcopy(base);response=q['observed']['response']
        if kind=='observed_basis':q['observed']['basis']['base']='b'*40
        elif kind=='trusted_basis':q['trusted']['policy']['basis']['base']='b'*40
        elif kind=='config':rehash(q,'config',q['profile']['config']+'\n')
        elif kind=='manifest_runtime':rehash(q,'manifest',q['profile']['manifest'].replace('pnpm@'+CURRENT,'pnpm@13.0.0'))
        elif kind=='tool_prefix':rehash(q,'lock',q['profile']['lock'].replace('specifier: '+CURRENT,'specifier: 13.0.0',1))
        elif kind=='app_graph':rehash(q,'lock',q['profile']['lock'].replace('autoInstallPeers: true','autoInstallPeers: false'))
        elif kind=='no_tool_document':rehash(q,'lock',q['profile']['lock'].removeprefix('---\n').split('\n---\n',1)[1])
        elif kind=='wrong_declared':q['observed']['declared_runtime']='pnpm@13.0.0'
        elif kind=='wrong_source':q['observed']['source']['url']='https://example.invalid/pnpm'
        elif kind=='target_runtime_as_trusted':q['trusted']['policy']['runtime_version']='13.0.0'
        elif kind=='duplicate_release':response['raw_releases'].append(copy.deepcopy(response['raw_releases'][0]))
        elif kind=='future_timestamp':response['raw_releases'][0]['published']=MAX_SECONDS+1
        elif kind=='missing_stability':del response['raw_releases'][0]['source_stable']
        elif kind=='unknown_field':response['raw_releases'][0]['unexpected']=True
        elif kind=='bad_max_age':q['trusted']['max_response_age_seconds']=MAX_SECONDS+1
        elif kind=='response_unobserved':q['observed']['response']={'status':'unobserved'}
        elif kind=='latest_unobserved':response['latest']={'status':'unobserved'}
        elif kind=='source_unobserved':q['observed']['source']={'status':'unobserved'}
        elif kind=='source_absent':q['observed']['source']={'status':'observed','url':None}
        elif kind=='stale':response['observed_at']=NOW-11
        elif kind=='future_response':response['observed_at']=NOW+1
        elif kind=='empty_raw':response['raw_releases']=[]
        elif kind=='invalid_latest':response['latest']['version']='latest'
        elif kind=='build_label':response['raw_releases'][0]['version']=CURRENT+'+build'
        elif kind=='trusted_deny':q['trusted']['policy']['automerge']=False
        elif kind=='freshness_change':q['trusted']['max_response_age_seconds']=11
        elif kind=='observed_now':response['observed_at']=NOW
        elif kind=='raw_order':response['raw_releases'].reverse()
        holds={'response_unobserved':'held_unobserved_response','latest_unobserved':'held_unobserved_latest','source_unobserved':'held_unobserved_source','source_absent':'held_unobserved_source','stale':'held_stale_response','future_response':'held_future_response','empty_raw':'held_empty_raw_response','invalid_latest':'held_unsupported_release_label','build_label':'held_unsupported_release_label'}
        if kind in holds:
            r=invoke(binary,q);safe(r,q);equal(r['status'],holds[kind]);require(not r['finite_source_package_manager_scope_complete'] and not r['proposals'])
        elif kind in ('trusted_deny','freshness_change','observed_now','raw_order'):
            r=invoke(binary,q);safe(r,q);require(r['finite_source_package_manager_scope_complete']);equal(r['status'],'reviewed');equal([p['target_version'] for p in r['proposals']],[p['target_version'] for p in original['proposals']]);require(r['identity_sha256']!=original['identity_sha256'])
            if kind=='trusted_deny':compare(r,q,ready);require(r['trusted_sha256']!=original['trusted_sha256'])
            elif kind=='freshness_change':require(r['trusted_sha256']!=original['trusted_sha256'])
            elif kind=='observed_now':equal(r['response_age_seconds'],0);require(r['observation_sha256']!=original['observation_sha256'])
            else:require(r['observation_sha256']!=original['observation_sha256']);equal([p['manifest_preview_sha256'] for p in r['proposals']],[p['manifest_preview_sha256'] for p in original['proposals']])
        else:invoke(binary,q,valid=False)
        negative+=1
    equal(branches,28);return dict(revision=REVISION,source_native_differences=0,source_scenarios=len(SCENARIOS),native_package_manager_proposals=branches,negative_or_identity_controls=negative,distinct_observations=len(identities),old_tool_and_application_graph_checked=True,actual_target_runtime_verified=False,actual_target_graph_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public,a.sources)),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):sys.exit('fixed original Pi packageManager source/native comparison failed')

if __name__=='__main__':main()
