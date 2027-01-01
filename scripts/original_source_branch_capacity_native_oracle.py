"""Ordinary source branch capacity intent and independent planned roster comparison."""
import argparse
import copy
import json
from collections import Counter
from pathlib import Path
from best_practices_oracle import equal, PI
from freeze_original_source_branch_capacity import freeze
from original_app_internal_checks_oracle import snapshot
from original_complete_tree_candidates_native_oracle import fixture
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table, fixtures

PRIORITY_SHA='63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd'


def native(binary,original,source):
    app=app_table();priority=fixture('branch-priority.reference.json',PRIORITY_SHA);counts=Counter()
    source_states={c['name']:c for c in source['ordinary_source_conditions']}
    for scope in app['scopes']:
        project=scope['project']
        for point in scope['scenarios']:
            name=project+':'+point['scenario']+':'
            ordered,=[p for p in priority['projects'][project]['cases']if p['scenario']==point['scenario']]
            groups={g['group']['name']:g for g in point['groups']}
            for label,condition in source_states.items():
                if not label.startswith(name):continue
                exact={r['source_branch']:r for r in condition['decisions']}
                equal(condition['observed'],point['source_roster_order'])
                observed=[dict(source_branch=n,exists=exact[n]['existing'])for n in point['source_roster_order']]
                count=sum(r['exists']for r in observed);equal(count,condition['count'])
                req=snapshot(original,scope,point,point['groups']);req.pop('pr_creation_order')
                req['source_branch_capacity']=dict(base=req['base'],source_observation_sha256=point['observation_sha256'],complete=True,
                    ordinary_dashboard_request_absent=True,branches=observed)
                got=evaluate(binary,req);expected={};reserved=0;pr_available=2 if project==PI else 10000
                for branch in ordered['represented_order']:
                    g=groups[branch];row=exact[branch];exists=row['existing'];limit=row['branch_limit']
                    status='existing_branch' if exists else 'branch_limit_reached' if limit and count+reserved>=limit else 'opening_fits'
                    review=dict(status=status,source_observation_sha256=point['observation_sha256'],source_branch_exists=exists,
                        source_branch_limit=limit,observed_existing_branches=count,reserved_before=reserved,new_branch_reserved=False,executable=False)
                    if g['pending']:
                        action='hold_checks';counts['pending']+=1
                    elif status=='branch_limit_reached':
                        action='hold_quota';counts['branch_held']+=1
                    elif pr_available==0:
                        action='hold_quota';counts['pr_held']+=1
                    else:
                        action='create';pr_available-=1;counts['create']+=1
                        if not exists:
                            reserved+=1;review['new_branch_reserved']=True;counts['reserved_new']+=1
                        else:counts['existing_create']+=1
                    expected[branch]=(action,review)
                for item in got['decisions']:
                    action,review=expected[item['group']];equal(item['action'],action);equal(item['source_branch_capacity'],review)
                equal(got['source_branch_capacity_summary'],dict(status='reviewed_finite_ordinary',source_observation_sha256=point['observation_sha256'],
                    source_branch_count=point['source_branch_count'],observed_existing_branches=count,reserved_new_branch_intents=reserved,
                    whole_repository_capacity_verified=False,executable=False))
                equal(got['dashboard_update'],None);counts['snapshots']+=1
                if count==0:
                    legacy=copy.deepcopy(req);legacy.pop('source_branch_capacity');got.pop('source_branch_capacity_summary')
                    for item in got['decisions']:item.pop('source_branch_capacity')
                    equal(got,evaluate(binary,legacy));counts['legacy_unconstrained_equal']+=1
    equal(counts['snapshots'],20);equal(counts['legacy_unconstrained_equal'],6)
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','source-reference','binary'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    raw=a.source_reference.read_bytes();freeze(raw)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,json.loads(raw)),external_operations=0),indent=2))

if __name__=='__main__':main()
