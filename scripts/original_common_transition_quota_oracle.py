"""Fixed common-current→expanded source Group reconciliation with quota.

Prior ordinary source Group identities and existing PR/branch observations
are inert synthetic ledger facts. No actual PR/SCM, tool or worker operation.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import app_table,fixtures,actual_source,checked
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_source_auto_rebase_oracle import evaluate,HEADS,sha
from original_app_internal_checks_oracle import snapshot,expected_review
from original_combined_membership_transition_oracle import signature
from original_source_branch_capacity_oracle import SOURCE_FILES,source_conditions

ROOT=Path(__file__).resolve().parents[1]
CAP_SHA='6dff134c1c46ffc6b9a40ee4445ca4aee5b66a122aee1e090d3fec2fbfb01cca'


def prepare(cases):
    transitions=[];points=[];source_capacity=[]
    cap=checked(ROOT/'fixtures/original-complete-tree-source/branch-capacity.reference.json',CAP_SHA)
    for c in cases:
        points.extend(dict(name=c['project']+':'+c['scenario']+':'+r['name'],pending=r['pending'])for r in c['roster'])
    for project in sorted({c['project']for c in cases}):
        prior,=[c for c in cases if c['project']==project and c['scenario']=='common_currents']
        old={r['name']:r for r in prior['roster']}
        for scenario in ('all_ready','mixed_age'):
            c,=[c for c in cases if c['project']==project and c['scenario']==scenario]
            current={r['name']:r for r in c['roster']};require(set(old)<=set(current))
            existing=[n for n in c['source_roster_order']if n in old]
            src,=[r for r in cap['projects'][project]['cases']if r['scenario']==scenario]
            equal(src['source_observation_sha256'],c['source_observation_sha256'])
            equal([r['source_branch']for r in src['rows']],c['source_roster_order'])
            source_capacity.append(dict(name=project+':'+scenario+':common-existing',existing=existing,rows=src['rows']))
            transitions.append(dict(project=project,current=c,prior=prior,existing=existing))
    equal(len(points),69);equal(len(transitions),4)
    return transitions,points,source_capacity


def decisions(t,hourly):
    c=t['current'];current={r['name']:r for r in c['roster']}
    old={r['name']:r for r in t['prior']['roster']}
    available=max(0,2-hourly)if c['project']==PI else len(current)
    rows={};reserved=0
    for n in c['known_order']:
        row=current[n]
        if row['pending']:action='hold_checks'
        elif n in old:action='unchanged'if signature(old[n])==signature(row)else 'update'
        elif available==0:action='hold_quota'
        else:action='create';available-=1
        row_reserved=action=='create'
        rows[n]=dict(action=action,reserved_before=reserved,new_branch_reserved=row_reserved,existing=n in old)
        reserved+=int(row_reserved)
    return rows,reserved


def native(binary,original,app,transitions):
    counts=Counter()
    for t in transitions:
        c=t['current'];project=c['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==c['scenario']]
        head=HEADS[project];opened=[dict(number=i+1,group=r['group'],head=head,bot_owned=True,manually_edited=False)for i,r in enumerate(t['prior']['roster'])]
        for hourly in (0,2):
            req=snapshot(original,scope,point,[dict(group=r['group'])for r in c['roster']],opened)
            req.pop('pr_creation_order');req['created_last_hour']=hourly
            req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
            req['source_branch_capacity']=dict(base=req['base'],source_observation_sha256=c['source_observation_sha256'],complete=True,
                ordinary_dashboard_request_absent=True,branches=[dict(source_branch=n,exists=n in t['existing'])for n in c['source_roster_order']])
            wanted,reserved=decisions(t,hourly);got=evaluate(binary,req)
            equal(got['dashboard_update'],None)
            equal(got['source_internal_checks_summary']['unrepresented_source_branches'],c['unsupported'])
            summary=got['source_branch_capacity_summary'];equal(summary['observed_existing_branches'],len(opened));equal(summary['reserved_new_branch_intents'],reserved)
            by_name={r['name']:r for r in c['roster']};open_by={r['group']['name']:r for r in opened}
            equal(len(got['decisions']),len(wanted))
            for item in got['decisions']:
                n=item['group'];w=wanted[n];equal(item['action'],w['action'])
                equal(item['source_internal_checks'],expected_review(point,by_name[n]['pending']))
                if w['existing']:
                    equal((item['number'],item['expected_head']),(open_by[n]['number'],head));equal(item.get('source_branch_capacity'),None)
                else:
                    b=item['source_branch_capacity']
                    equal((b['status'],b['source_branch_exists'],b['reserved_before'],b['new_branch_reserved']),('opening_fits',False,w['reserved_before'],w['new_branch_reserved']))
                counts[w['action']]+=1
            counts['snapshots']+=1
    equal(dict(counts),dict(snapshots=8,create=46,hold_checks=24,hold_quota=50,unchanged=8,update=4))
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-reference',action='store_true');p.add_argument('--binary',type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw));transitions,points,capacity=prepare(cases)
    result=dict(source_cases=None,source_capacity_cases=None,source_capacity_rows=None,native=None,external_operations=0)
    if a.source_reference:
        for path,digest in SOURCE_FILES.items():equal(sha((a.reference_root/path).read_bytes()),digest)
        result['source_cases']=actual_source(a.reference_root,points)
        got=source_conditions(a.reference_root,capacity)
        result['source_capacity_cases']=len(got);result['source_capacity_rows']=sum(len(r['decisions'])for r in got)
    if a.binary:result['native']=native(a.binary,original,app,transitions)
    print(json.dumps(result))
if __name__=='__main__':main()
