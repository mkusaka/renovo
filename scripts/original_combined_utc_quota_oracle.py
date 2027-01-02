"""Compose fixed prior-common source groups, UTC-hour events, and branch count.

Same ordinary typed source roster, fixed time/positive event rows, observed
source count from inert source helpers. No real operation or authority.
"""
import argparse
from collections import Counter
import copy
import json
from pathlib import Path

from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import app_table,fixtures,checked
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_source_auto_rebase_oracle import evaluate,HEADS,sha
from original_app_internal_checks_oracle import snapshot,expected_review
from original_common_transition_quota_oracle import prepare as prior_prepare,CAP_SHA
from original_combined_membership_transition_oracle import signature
from original_source_branch_capacity_oracle import SOURCE_FILES,source_conditions
from original_source_utc_hour_lifecycle_oracle import SOURCE_COUNTS
from pr_limits_oracle import OBSERVATIONS,HOUR_START,NOW,capture

ROOT=Path(__file__).resolve().parents[1]


def prepare(cases):
    transitions,_,_=prior_prepare(cases)
    cap=checked(ROOT/'fixtures/original-complete-tree-source/branch-capacity.reference.json',CAP_SHA)
    out=[];capacity=[]
    for t in transitions:
        c=t['current'];project=c['project']
        src,=[r for r in cap['projects'][project]['cases']if r['scenario']==c['scenario']]
        equal(src['source_observation_sha256'],c['source_observation_sha256'])
        observed=[('common',t['existing'])]if project!=PI else [(e['name'],e['existing'])for e in c['ledgers']if e['name']in ('before_limit_10','at_limit_10')]
        for name,existing in observed:
            require(set(t['existing'])<=set(existing))
            out.append(dict(t,capacity_name=name,all_existing=existing))
            capacity.append(dict(name=project+':'+c['scenario']+':'+name,rows=src['rows'],existing=existing))
    equal(len(out),6);equal(sum(len(r['rows'])for r in capacity),112)
    return out,capacity


def decisions(t,num):
    c=t['current'];current={r['name']:r for r in c['roster']}
    prior={r['name']:r for r in t['prior']['roster']};existing=set(t['all_existing'])
    available=max(0,2-num)if c['project']==PI else len(current)
    rows={};reserved=0
    for name in c['known_order']:
        row=current[name];old=prior.get(name);present=name in existing
        status='existing_branch'if present else 'branch_limit_reached'if c['project']==PI and len(existing)+reserved>=10 else 'opening_fits'
        if row['pending']:action='hold_checks'
        elif old:action='unchanged'if signature(old)==signature(row)else 'update'
        elif status=='branch_limit_reached'or not available:action='hold_quota'
        else:action='create';available-=1
        take=action=='create'and not present
        rows[name]=dict(action=action,branch_status=status,reserved_before=reserved,reserved=take,present=present,existing_pr=old is not None)
        reserved+=int(take)
    return rows,reserved


def source(reference,original,capacity):
    for path,digest in SOURCE_FILES.items():equal(sha((reference/path).read_bytes()),digest)
    got=source_conditions(reference,capacity)
    equal(len(got),6)
    ref=capture(reference,{n:r['profile']['config']for n,r in original['projects'].items()})
    for rows in ref['projects'].values():equal([r['created_this_hour']for r in rows],list(SOURCE_COUNTS))
    return dict(capacity_cases=len(got),capacity_rows=sum(len(r['decisions'])for r in got),utc_cases=sum(len(v)for v in ref['projects'].values()))


def native(binary,original,app,transitions):
    counts=Counter()
    for t in transitions:
        c=t['current'];project=c['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==c['scenario']]
        opened=[dict(number=i+1,group=r['group'],head=HEADS[project],bot_owned=True,manually_edited=False)for i,r in enumerate(t['prior']['roster'])]
        for (_,events),count in zip(OBSERVATIONS,SOURCE_COUNTS,strict=True):
            equal(sum(HOUR_START<t<=NOW for t in events),count)
            req=snapshot(original,scope,point,[dict(group=r['group'])for r in c['roster']],opened)
            req.pop('pr_creation_order');req.pop('created_last_hour')
            req['source_utc_hour_observation']=dict(now=NOW,created_prs=list(events))
            req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
            req['source_branch_capacity']=dict(base=req['base'],source_observation_sha256=c['source_observation_sha256'],complete=True,
                ordinary_dashboard_request_absent=True,branches=[dict(source_branch=n,exists=n in t['all_existing'])for n in c['source_roster_order']])
            expected,reserved=decisions(t,count);got=evaluate(binary,req)
            equal(got.pop('source_utc_hour_usage'),dict(now=NOW,hour_start=HOUR_START,created_this_hour=count))
            legacy=copy.deepcopy(req);legacy.pop('source_utc_hour_observation');legacy['created_last_hour']=count
            equal(got,evaluate(binary,legacy))
            equal(got['dashboard_update'],None)
            equal(got['source_internal_checks_summary']['unrepresented_source_branches'],c['unsupported'])
            cap=got['source_branch_capacity_summary'];equal((cap['observed_existing_branches'],cap['reserved_new_branch_intents']),(len(t['all_existing']),reserved))
            by_name={r['name']:r for r in c['roster']}
            for item in got['decisions']:
                n=item['group'];r=expected[n];equal(item['action'],r['action'])
                equal(item['source_internal_checks'],expected_review(point,by_name[n]['pending']))
                if r['existing_pr']:equal(item.get('source_branch_capacity'),None)
                else:
                    b=item['source_branch_capacity'];equal((b['status'],b['source_branch_exists'],b['reserved_before'],b['new_branch_reserved']),
                        (r['branch_status'],r['present'],r['reserved_before'],r['reserved']))
                    if r['branch_status']=='branch_limit_reached':counts['branch_limited']+=1
                    if r['action']=='create'and r['present']:counts['existing_branch_create']+=1
                counts[r['action']]+=1
            counts['snapshots']+=1
    equal(counts['snapshots'],30)
    equal(sum(counts[k]for k in ('create','hold_checks','hold_quota','unchanged','update')),510)
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-reference',action='store_true');p.add_argument('--binary',type=Path);a=p.parse_args()
    original,_,src=fixtures(a.reference_root);app=app_table();cases=derive(original,src,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw));transitions,capacity=prepare(cases)
    counts=Counter()
    for t in transitions:
        for count in SOURCE_COUNTS:
            rows,_=decisions(t,count)
            for r in rows.values():counts[r['action']]+=1
    print(json.dumps(dict(expected_decisions=dict(counts),source=source(a.reference_root,original,capacity)if a.source_reference else None,
        native=native(a.binary,original,app,transitions)if a.binary else None,external_operations=0)))
if __name__=='__main__':main()
