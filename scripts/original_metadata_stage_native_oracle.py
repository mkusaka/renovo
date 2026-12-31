"""Compare the original current-bound raw metadata stage, never artifact work."""
import argparse
import copy
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES, ROOT, digest
from best_practices_oracle import PI, equal
from compare import REVISION, load, require
from group_merge_oracle import BASE
from groups_oracle import verify
from most_recent_timestamp_oracle import NOW,YEAR,DAY,MILLENNIUM,PROBE,release,cases as generic_cases
from original_metadata_stage_oracle import SCENARIOS,capture
from public_corpus import read_files

MAX_MS=253402300799999


def version_controls():
    old=NOW-YEAR-10;new=NOW-1
    return [
        ('v_prefix', 'npm',[release('v2.0.0',new),release('1.0.0',old)],None,new,False),
        ('ascii_outer_trim', 'npm',[release(' 2.0.0 \t',new),release('1.0.0',old)],None,new,False),
        ('build_metadata_first_tie', 'npm',[release('v2.0.0+first',old),release('2.0.0+second',new)],None,None,None),
        ('numeric_prerelease', 'npm',[release('2.0.0-alpha.2',old),release('2.0.0-alpha.10',new)],None,new,False),
        ('nonnumeric_prerelease_beats_numeric', 'npm',[release('2.0.0-10',old),release('2.0.0-alpha',new)],None,new,False),
        ('leading_zero_invalid_timestamp_still_counts', 'npm',[release('01.0.0',new),release('1.0.0',old)],None,None,None),
        ('equals_prefix_invalid_timestamp_still_counts', 'npm',[release('=2.0.0',new),release('1.0.0',old)],None,None,None),
        ('numeric_prerelease_leading_zero_invalid', 'npm',[release('2.0.0-01',new),release('1.0.0',old)],None,None,None),
        ('max_safe_core_valid', 'npm',[release('9007199254740991.0.0',new),release('1.0.0',old)],None,new,False),
        ('above_safe_core_invalid', 'npm',[release('9007199254740992.0.0',new),release('1.0.0',old)],None,None,None),
        ('node_uses_same_build_ignored_order', 'node',[release('v27.0.0+first',old),release('27.0.0+second',new)],None,None,None),
    ]


def capture_controls(root):
    verify(root);cases=generic_cases()+version_controls()
    p=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],cwd=root,
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},input=json.dumps(dict(now=NOW,cases=cases)).encode(),capture_output=True,check=True,timeout=90)
    rows=load(p.stdout)["rows"]
    equal(rows,[dict(id=case[0],most_recent_ms=case[-2],abandoned=case[-1]) for case in cases]);return dict(revision=REVISION,cases=cases,rows=rows)


def raw_release(row):
    timestamp=row['timestamp'];return dict(version=row['version'],timestamp_ms=timestamp if isinstance(timestamp,int) else None,deprecated=row.get('isDeprecated',row.get('deprecated',False)))


def request(project,files,source,recommended,scenario):
    lock=PROFILES[project]['lock'];raw=source['raw_rules_text']
    basis=dict(base=BASE,config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_path=lock,
        lock_sha256=digest(files[lock]),rules_sha256=digest(raw),recommended_groups_sha256=digest(recommended))
    declarations=[]
    for row in source['reports']:
        case=next(c for c in row['cases'] if c['scenario']==scenario)
        declarations.append(dict(dep_type=row['dep_type'],dep_name=row['name'],current_version=row['current'],source=dict(status='observed',url=row['source_url']),
            provided_most_recent_ms=case['provided_most_recent_ms'],raw_releases=[raw_release(r) for r in case['releases']]))
    return dict(schema=1,profile=dict(basis=dict(basis),config=files['renovate.json5'],manifest=files['package.json'],lock=files[lock],rules=raw,recommended_groups=recommended),
        observed=dict(basis=dict(basis),origin='synthetic_finite',now_ms=NOW,declarations=declarations))


def invoke(binary,payload,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-metadata-stage'],input=json.dumps(payload).encode(),env={},capture_output=True,timeout=20)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    require(p.returncode==0 and not p.stderr);return load(p.stdout)


def sha(s):return isinstance(s,str) and len(s)==64 and all(c in '0123456789abcdef' for c in s)


def safe(report,payload):
    equal(report['basis'],payload['profile']['basis']);equal([report['scope'],report['origin'],report['now_ms']],['original_npm_raw_metadata_stage','synthetic_finite',NOW]);require(report['old_lock_graph_checked'] and sha(report['identity_sha256']) and sha(report['observation_sha256']))
    require(not any(report[key] for key in ('actual_release_history_verified','full_config_supported','full_repository_plan','registry_availability_verified','candidate_selection_verified','artifact_complete','dashboard_write','executable')))
    require(all(row['decision'] is None or not row['decision']['executable'] for row in report['declarations']))


def key_of(row):return row['key']['dep_type'],row['key']['dep_name']


def decisions(report):return {key_of(row):row for row in report['declarations'] if row['status']!='outside_original_metadata_scope'}


def compare(report,payload,source,scenario):
    safe(report,payload);require(report['finite_raw_metadata_scope_complete']);rows=decisions(report);require(set(rows)=={(r['dep_type'],r['name']) for r in source['reports']})
    outside={key_of(r) for r in report['declarations'] if r['status']=='outside_original_metadata_scope'};require(outside=={(r['dep_type'],r['name']) for r in source['outside'] if r['dep_type']!='engines'})
    require(set(report['outside_engine_keys'])=={r['name'] for r in source['outside'] if r['dep_type']=='engines'})
    for key,row in rows.items():
        s=next(x for x in source['reports'] if (x['dep_type'],x['name'])==key);case=next(c for c in s['cases'] if c['scenario']==scenario)
        equal(row['key']['dependency'],dict(manager='npm',datasource='npm',file='package.json',name=s['package_name'],current=s['current_value']))
        equal([row['actual_current_version'],row['source_status'],row['source_url'],row['status']],[s['current'],'observed_present',s['source_url'],'finite_raw_metadata_complete']);require(sha(row['source_sha256']) and sha(row['raw_input_sha256']))
        for stage,field in (('pre','pre_lookup_policy'),('post','post_source_policy')):
            policy=row[field];require(policy['supported']);equal([policy['versioning'],policy['abandonment_threshold_ms']],[s[stage+'_versioning'],s[stage+'_threshold_ms']])
        d=row['decision'];equal([d['most_recent_ms'],d['is_abandoned']],[case['most_recent_ms'],case['abandoned']]);equal(d['supplied_most_recent_ms'],case['provided_most_recent_ms']);equal(d['raw_release_count'],len(case['releases']))
        index=1 if scenario in ('lower_newer','invalid_label_newer','provided_old_fallback','raw_highest_beyond_stable_candidates') else 0
        equal([d['raw_highest_index'],d['raw_highest_version']],[index,case['releases'][index]['version']]);valid=[r['timestamp'] for r in case['releases'] if isinstance(r['timestamp'],int) and MILLENNIUM<r['timestamp']<NOW+DAY]
        equal(d['greatest_valid_raw_timestamp_ms'],max(valid,default=None))
        reason={'lower_newer':'another_raw_timestamp_newer','invalid_label_newer':'another_raw_timestamp_newer','provided_old_fallback':'another_raw_timestamp_newer','duplicate_first_old':'another_raw_timestamp_newer',
            'deprecated_highest_provided_recent':'highest_deprecated','invalid_old_boundary':'highest_timestamp_invalid_or_missing','invalid_future_boundary':'highest_timestamp_invalid_or_missing'}.get(scenario)
        equal(d['derivation_skip'],reason);equal(d['timestamp_origin'],'derived_highest_release' if reason is None else 'provided_retained' if case['provided_most_recent_ms'] is not None else 'missing');equal(d['future_timestamp'],case['most_recent_ms'] is not None and case['most_recent_ms']>NOW)
    return len(rows)


def rehash_profile(q,key,text):
    q['profile'][key]=text;field=dict(config='config_sha256',manifest='manifest_sha256',lock='lock_sha256',rules='rules_sha256')[key]
    for part in (q['profile'],q['observed']):part['basis'][field]=digest(text)


def replace_raw(q,key,rows,provided):
    item=next(r for r in q['observed']['declarations'] if (r['dep_type'],r['dep_name'])==key)
    item['raw_releases']=[raw_release(r) for r in rows];item['provided_most_recent_ms']=provided


def native(root,public,binary,reference,controls):
    equal(reference['revision'],REVISION);equal(controls['revision'],REVISION)
    inventory=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();bases={};identities=set();metrics=negative=extra=0
    for project,source in reference['results'].items():
        files=read_files(public/project,inventory[project]['files'])
        for scenario in SCENARIOS:
            payload=request(project,files,source,recommended,scenario);report=invoke(binary,payload);metrics+=compare(report,payload,source,scenario)
            require(report['identity_sha256'] not in identities);identities.add(report['identity_sha256'])
            if scenario=='duplicate_first_old':bases[project]=payload
    base=bases[PI];original=invoke(binary,base);safe(original,base)
    npm=('packageManager','pnpm');node=('devDependencies','@types/node')
    for case in controls['cases']:
        label,mode,rows,provided,expected_ms,expected_abandonment=case;q=copy.deepcopy(base);key=node if mode=='node' else npm
        replace_raw(q,key,rows,provided);report=invoke(binary,q);safe(report,q);require(report['finite_raw_metadata_scope_complete']);d=decisions(report)[key]['decision']
        # The generic source used an explicit one-year threshold even for
        # Node; the exact original Pi @types/node threshold is disabled.
        equal([d['most_recent_ms'],d['is_abandoned']],[expected_ms,expected_abandonment if mode=='npm' else None]);extra+=1
    for kind in ('basis','bad_lock','config','rules','wrong_current','duplicate_declaration','extra_declaration','wrong_dep_type','missing_timestamp_field','future_out_of_domain','now_out_of_domain','unknown_field','missing_observation','unobserved_source','unsupported_unicode_version','unsupported_huge_prerelease','observed_absent_source','raw_duplicate_order_reversed','declarations_reordered'):
        q=copy.deepcopy(base);target=next(r for r in q['observed']['declarations'] if (r['dep_type'],r['dep_name'])==npm)
        if kind=='basis':q['observed']['basis']['base']='b'*40
        elif kind=='bad_lock':rehash_profile(q,'lock','invalid lock\n')
        elif kind=='config':rehash_profile(q,'config',q['profile']['config']+'\n')
        elif kind=='rules':rehash_profile(q,'rules',q['profile']['rules']+' ')
        elif kind=='wrong_current':target['current_version']='1.0.0'
        elif kind=='duplicate_declaration':q['observed']['declarations'].append(copy.deepcopy(target))
        elif kind=='extra_declaration':target['dep_name']='npm'
        elif kind=='wrong_dep_type':target['dep_type']='peerDependencies'
        elif kind=='missing_timestamp_field':del target['raw_releases'][0]['timestamp_ms']
        elif kind=='future_out_of_domain':target['raw_releases'][0]['timestamp_ms']=MAX_MS+1
        elif kind=='now_out_of_domain':q['observed']['now_ms']=MAX_MS+1
        elif kind=='unknown_field':target['raw_releases'][0]['unexpected']=True
        elif kind=='missing_observation':q['observed']['declarations'].remove(target)
        elif kind=='unobserved_source':target['source']={'status':'unobserved'}
        elif kind=='unsupported_unicode_version':target['raw_releases'][0]['version']='\ufeff2.3.4'
        elif kind=='unsupported_huge_prerelease':target['raw_releases'][0]['version']='2.3.4-9007199254740992'
        elif kind=='observed_absent_source':target['source']={'status':'observed','url':None}
        elif kind=='raw_duplicate_order_reversed':target['raw_releases'].reverse()
        elif kind=='declarations_reordered':q['observed']['declarations'].reverse()
        holds={'missing_observation':'held_missing_observation','unobserved_source':'held_unobserved_source','unsupported_unicode_version':'held_unsupported_raw_version_order','unsupported_huge_prerelease':'held_unsupported_raw_version_order'}
        if kind in holds:
            report=invoke(binary,q);safe(report,q);require(not report['finite_raw_metadata_scope_complete']);row=decisions(report)[npm];equal(row['status'],holds[kind]);require(row['decision'] is None)
        elif kind in ('observed_absent_source','raw_duplicate_order_reversed','declarations_reordered'):
            report=invoke(binary,q);safe(report,q);require(report['finite_raw_metadata_scope_complete']);row=decisions(report)[npm];old=decisions(original)[npm]
            if kind=='observed_absent_source':
                equal(row['source_status'],'observed_absent');equal(row['decision'],old['decision']);require(report['identity_sha256']!=original['identity_sha256'])
            elif kind=='raw_duplicate_order_reversed':
                require(row['decision']['most_recent_ms'] is not None and old['decision']['most_recent_ms'] is None);require(report['identity_sha256']!=original['identity_sha256'] and row['raw_input_sha256']!=old['raw_input_sha256'])
            else:equal(report,original)
        else:invoke(binary,q,valid=False)
        negative+=1
    return dict(revision=REVISION,exact_original_metadata_decisions=metrics,source_generic_and_ordering_controls=extra,negative_or_identity_controls=negative,source_native_differences=0,actual_release_history_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public,a.sources),capture_controls(a.root)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('fixed original raw metadata source/native comparison failed')

if __name__=='__main__':main()
