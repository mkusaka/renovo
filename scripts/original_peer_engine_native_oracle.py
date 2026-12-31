"""Review original wildcard peers and Node engine using fixed source evidence, no writes."""
import argparse
import copy
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES,ROOT,digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from group_merge_oracle import BASE
from original_peer_engine_scope_oracle import PEER_CASES,ENGINE_CASES,capture
from public_corpus import read_files

MAX_SECONDS=253402300799


def declaration(dep,case):
    latest={'status':'observed_absent'} if case['latest'] is None else {'status':'present','version':case['latest']}
    return dict(dep_type=dep['dep_type'],dep_name=dep['name'],declared_value=dep['declared'],sibling_source_current=dep['exact_sibling_current_metadata'],source=dict(status='observed',url=dep['source_url']),now=case['now'],response=dict(status='observed',observed_at=case['now']-10,latest=latest,raw_releases=case['raw']))


def payload(project,files,source,recommended,selected):
    profile=PROFILES[project];lock=profile['lock'];rules=source['raw_rules_text'];basis=dict(base=BASE,config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(rules),recommended_groups_sha256=digest(recommended))
    return dict(schema=1,profile=dict(basis=dict(basis),config=files['renovate.json5'],manifest=files['package.json'],lock=files[lock],rules=rules,recommended_groups=recommended),observed=dict(basis=dict(basis),origin='synthetic_finite',declarations=[declaration(dep,case) for dep,case in selected]),trusted=dict(policy=dict(basis=dict(basis),automerge=True,runtime=profile['runtime'],runtime_version=profile['runtime_version'],allowed_options=['yarnDedupeHighest'] if project==ESLINT else [],dashboard=True,approval_required=False,concurrent_limit=3,hourly_limit=1,open_prs=2,created_this_hour=0),max_response_age_seconds=10))


def invoke(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-peer-engine-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=30)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f"native peer/engine rejected valid input: {p.stderr.decode(errors='replace')}")
    return load(p.stdout)


def safe(r,q):
    equal(r['basis'],q['profile']['basis']);equal([r['scope'],r['origin']],['original_wildcard_peer_and_node_engine_stage','synthetic_finite']);require(all(len(r[k])==64 for k in ('identity_sha256','observation_sha256','trusted_sha256')))
    require(r['old_graph_checked'] and r['independent_declaration_observation_clocks']);require(not any(r[k] for k in ('sibling_is_peer_runtime_version','actual_runtime_version_verified','actual_target_graph_verified','ordinary_branch_collisions_checked','full_config_supported','full_repository_plan','registry_availability_verified','artifact_complete','executable')))
    for row in r['rows']:
        equal(row['extracted_locked_version'],None)
        for p in row['proposals']:require(not any(p[k] for k in ('actual_target_runtime_verified','target_runtime_authorized','artifact_complete','executable')))


def compare_row(row,dep,c,automerge=True):
    equal([row['dep_type'],row['dep_name'],row['declared_value'],row['datasource'],row['sibling_source_current'],row['source_status'],row['source_url'],row['now'],row['response_observed_at'],row['response_age_seconds'],row['latest_status'],row['latest_version'],row['source_lookup_current'],row['source_skip_reason']],
          [dep['dep_type'],dep['name'],dep['declared'],dep['datasource'],dep['exact_sibling_current_metadata'],'observed_present',dep['source_url'],c['now'],c['now']-10,10,'observed_absent' if c['latest'] is None else 'present',c['latest'],c['raw_current'],c['skip']]);equal(row['status'],'reviewed_source_skip' if c['skip'] else 'reviewed')
    p=row['policy'];equal([p['versioning'],p['range_strategy'],p['respect_latest'],p['ignore_deprecated'],p['ignore_unstable'],p['max_major_increment']],[dep['versioning'],dep['strategy'],True,True,True,500]);equal(p['configured_range_strategy'],'bump' if dep['strategy']=='bump' else 'auto');require('pre_lookup_coverage' in p and 'post_source_coverage' in p)
    if c['raw_current'] is None:equal(row['candidates'],[])
    else:
        equal([{k:raw[k] for k in ('version','published','deprecated','source_stable')} for raw in row['candidates']],c['raw']);filtered=[raw for raw in row['candidates'] if raw['filter_status']=='admitted'];equal([raw['version'] for raw in filtered],c['source_filtered']);equal([dict(version=raw['version'],value=raw['source_new_value']) for raw in filtered],c['direct_candidate_values'])
    equal(len(row['proposals']),len(c['updates']));equal(len(row['proposals']),len(c['branches']))
    merge=dict(status='requested' if automerge else 'disabled_by_trusted_policy',mode='renovo_managed_pr')
    for p,u,b in zip(row['proposals'],c['updates'],c['branches'],strict=True):
        equal([p['kind'],p['bucket'],p['source_branch_name'],p['current_value'],p['target_version'],p['source_new_value'],p['source_lockfile_update'],p['pending'],p['pending_versions'],p['effective_age_seconds'],p['source_automerge'],p['source_platform_automerge'],p['source_automerge_type'],p['manifest_preview'],p['manifest_preview_sha256'],p['source_target_runtime_constraint'],p['merge_preview']],
              [u['type'],u['bucket'],b['name'],c['raw_current'],u['release'],u['value'],u['lockfile_update'],b['pending'],u['pending_versions'],u['effective_age_seconds'],b['auto'],b['platform'],b['mode'],u['manifest_preview'],digest(u['manifest_preview']),c['runtime_update_constraint'],None if u['pending'] else merge])
        equal([p['lock_path'],p['group_name'],p['group_slug'],p['minimum_group_size']],['pnpm-lock.yaml',b['group'],b['slug'],1]);require('candidate_coverage' in p)


def compare_report(r,q,selected):
    safe(r,q);require(r['finite_source_peer_engine_scope_complete']);equal(len(r['rows']),len(selected));lookup={(dep['dep_type'],dep['name']):(dep,c) for dep,c in selected}
    for row in r['rows']:
        dep,c=lookup[(row['dep_type'],row['dep_name'])]
        try:compare_row(row,dep,c,q['trusted']['policy']['automerge'])
        except (ValueError,AssertionError) as e:raise ValueError(f"{dep['name']} {c['scenario']}: {row['status']} {row['source_lookup_current']}: {e}") from e


def rehash(q,key,text):
    q['profile'][key]=text;field=dict(config='config_sha256',manifest='manifest_sha256',lock='lock_sha256')[key]
    for section in (q['profile'],q['observed'],q['trusted']['policy']):section['basis'][field]=digest(text)


def native(root,public,binary,source):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();seen={};identities=set();baseline=None
    for project,source_project in source['results'].items():
        files=read_files(public/project,inv[project]['files']);deps=source_project['reports'];case_by_dep=[{c['scenario']:c for c in dep['rows']} for dep in deps]
        scenarios=[(s,None) for s in PEER_CASES] if project==ESLINT else [(s,'lts_catalog') for s in PEER_CASES]+[('base',s) for s in ENGINE_CASES]
        for peer,engine in scenarios:
            selected=[(dep,rows[engine if dep['dep_type']=='engines' else peer]) for dep,rows in zip(deps,case_by_dep,strict=True)];q=payload(project,files,source_project,recommended,selected);r=invoke(binary,q);compare_report(r,q,selected);identities.add(r['identity_sha256'])
            for dep,c in selected:seen[(project,dep['name'],c['scenario'])]=[len(c['source_filtered']),len(c['updates']),int(c['skip']=='invalid-value')]
            if project==PI and peer=='base' and engine=='same_major_exact_age':baseline=(q,r,selected)
    equal(len(seen),43);equal([sum(v[i] for v in seen.values()) for i in range(3)],[50,5,5]);require(baseline is not None)
    base,old,selected=baseline;negative=0
    for kind in ('observed_basis','trusted_basis','config','manifest','lock','wrong_sibling','wrong_source','wrong_declared','duplicate_declaration','unknown_declaration','target_runtime_as_trusted','duplicate_release','future_timestamp','missing_stability','unknown_field','bad_max_age','missing_peer','response_unobserved','latest_unobserved','source_unobserved','source_absent','stale','future_response','empty_raw','unprefixed_node','node_stability_absent','node_deprecated','node_latest','trusted_deny','freshness_change','observation_clock','raw_order','declaration_order'):
        q=copy.deepcopy(base);declarations=q['observed']['declarations'];engine=next(d for d in declarations if d['dep_type']=='engines');peer=next(d for d in declarations if d['dep_type']=='peerDependencies');res=engine['response']
        if kind=='observed_basis':q['observed']['basis']['base']='b'*40
        elif kind=='trusted_basis':q['trusted']['policy']['basis']['base']='b'*40
        elif kind=='config':rehash(q,'config',q['profile']['config']+'\n')
        elif kind=='manifest':rehash(q,'manifest',q['profile']['manifest'].replace('>=22.18.0','>=20.0.0'))
        elif kind=='lock':rehash(q,'lock',q['profile']['lock']+'\n')
        elif kind=='wrong_sibling':peer['sibling_source_current']='1.8.0'
        elif kind=='wrong_source':engine['source']['url']='https://example.invalid/node'
        elif kind=='wrong_declared':engine['declared_value']='>=20.0.0'
        elif kind=='duplicate_declaration':declarations.append(copy.deepcopy(peer))
        elif kind=='unknown_declaration':peer['dep_name']='not-the-peer'
        elif kind=='target_runtime_as_trusted':q['trusted']['policy']['runtime_version']='13.0.0'
        elif kind=='duplicate_release':res['raw_releases'].append(copy.deepcopy(res['raw_releases'][0]))
        elif kind=='future_timestamp':res['raw_releases'][0]['published']=MAX_SECONDS+1
        elif kind=='missing_stability':del res['raw_releases'][0]['source_stable']
        elif kind=='unknown_field':res['raw_releases'][0]['unexpected']=True
        elif kind=='bad_max_age':q['trusted']['max_response_age_seconds']=MAX_SECONDS+1
        elif kind=='missing_peer':declarations.remove(peer)
        elif kind=='response_unobserved':engine['response']={'status':'unobserved'}
        elif kind=='latest_unobserved':res['latest']={'status':'unobserved'}
        elif kind=='source_unobserved':engine['source']={'status':'unobserved'}
        elif kind=='source_absent':engine['source']={'status':'observed','url':None}
        elif kind=='stale':res['observed_at']-=1
        elif kind=='future_response':res['observed_at']=engine['now']+1
        elif kind=='empty_raw':res['raw_releases']=[]
        elif kind=='unprefixed_node':res['raw_releases'][0]['version']=res['raw_releases'][0]['version'].removeprefix('v')
        elif kind=='node_stability_absent':res['raw_releases'][0]['source_stable']=None
        elif kind=='node_deprecated':res['raw_releases'][0]['deprecated']=False
        elif kind=='node_latest':res['latest']={'status':'present','version':'v26.0.0'}
        elif kind=='trusted_deny':q['trusted']['policy']['automerge']=False
        elif kind=='freshness_change':q['trusted']['max_response_age_seconds']=11
        elif kind=='observation_clock':res['observed_at']+=1
        elif kind=='raw_order':res['raw_releases'].reverse()
        elif kind=='declaration_order':declarations.reverse()
        holds={'missing_peer':'held_missing_declaration','response_unobserved':'held_unobserved_response','latest_unobserved':'held_unobserved_latest','source_unobserved':'held_unobserved_source','source_absent':'held_unobserved_source','stale':'held_stale_response','future_response':'held_future_response','empty_raw':'held_empty_raw_response','unprefixed_node':'held_unsupported_release_label','node_stability_absent':'held_unsupported_source_metadata','node_deprecated':'held_unsupported_source_metadata','node_latest':'held_unsupported_source_metadata'}
        if kind in holds:
            r=invoke(binary,q);safe(r,q);held=next(x for x in r['rows'] if x['dep_type']==('peerDependencies' if kind=='missing_peer' else 'engines'));equal(held['status'],holds[kind]);require(not r['finite_source_peer_engine_scope_complete']);require(all(p['merge_preview'] is None for row in r['rows'] for p in row['proposals']))
        elif kind in ('trusted_deny','freshness_change','observation_clock','raw_order','declaration_order'):
            r=invoke(binary,q);safe(r,q);require(r['finite_source_peer_engine_scope_complete']);expect_same=kind=='declaration_order';equal(r['identity_sha256']==old['identity_sha256'],expect_same)
            if kind=='trusted_deny':compare_report(r,q,selected)
            elif kind=='observation_clock':equal(next(x for x in r['rows'] if x['dep_type']=='engines')['response_age_seconds'],9)
            elif kind=='raw_order':equal(next(x for x in r['rows'] if x['dep_type']=='engines')['proposals'],next(x for x in old['rows'] if x['dep_type']=='engines')['proposals'])
            elif expect_same:equal(r,old)
        else:invoke(binary,q,valid=False)
        negative+=1
    return dict(revision=REVISION,source_native_differences=0,source_lookup_rows=len(seen),source_filtered_candidates=50,native_engine_proposals=5,source_invalid_skips=5,negative_or_identity_controls=negative,distinct_observations=len(identities),actual_runtime_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary,capture(a.root,a.public,a.sources)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original peer/engine source/native comparison failed')

if __name__=='__main__':main()
