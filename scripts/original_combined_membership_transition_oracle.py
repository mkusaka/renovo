"""Fixed current/previous ordinary typed Group reconciliation transitions.

Source membership and pending data from independently pinned source
witness/combined aggregate. Previous synthetic PR is exact earlier source
Group, not an actual PR/provider observation or authorization.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_source_internal_checks_oracle import app_table,fixtures,actual_source
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_source_auto_rebase_oracle import evaluate,HEADS,sha
from original_app_internal_checks_oracle import snapshot,expected_review


def signature(row):
    return sorted((u['dep']['file'],u['dep']['manager'],u['dep']['datasource'],u['dep']['name'],u['dep']['current'],u['next'])
        for u in row['group']['updates'])


def prepare(cases):
    points=[];counts=Counter()
    for project in sorted({c['project']for c in cases}):
        old,=[c for c in cases if c['project']==project and c['scenario']=='all_ready']
        new,=[c for c in cases if c['project']==project and c['scenario']=='mixed_age']
        for scenario in (old,new):
            points.extend(dict(name=project+':'+scenario['scenario']+':'+r['name'],pending=r['pending'])for r in scenario['roster'])
        require({r['name']for r in old['roster']}=={r['name']for r in new['roster']})
        by_old={r['name']:r for r in old['roster']}
        for r in new['roster']:
            changed=signature(by_old[r['name']])!=signature(r)
            counts['pending'if r['pending']else 'update'if changed else 'unchanged']+=1
            counts['changed']+=int(changed)
    equal(len(points),66)
    equal(dict(counts),dict(pending=12,update=10,unchanged=11,changed=13))
    return points


def expected(current,previous,manual=None,complete=True):
    prev={r['name']:r for r in previous['roster']}
    return {r['name']:'hold_incomplete'if not complete else 'hold_manual'if r['name']==manual else 'hold_checks'if r['pending']
        else 'update'if signature(r)!=signature(prev[r['name']])else 'unchanged'for r in current['roster']}


def native(binary,original,app,cases):
    counts=Counter()
    for project in sorted({c['project']for c in cases}):
        scope,=[s for s in app['scopes']if s['project']==project]
        old,=[c for c in cases if c['project']==project and c['scenario']=='all_ready']
        new,=[c for c in cases if c['project']==project and c['scenario']=='mixed_age']
        prev={r['name']:r for r in old['roster']}
        manual=next(r['name']for r in new['roster']if not r['pending'] and signature(r)!=signature(prev[r['name']]))
        for tag,current,previous,edited,complete in (
            ('forward',new,old,None,True),('reverse',old,new,None,True),
            ('converged_current',new,new,None,True),('converged_prior',old,old,None,True),
            ('manual_existing',new,old,manual,True),('incomplete_readback',new,old,None,False)):
            point,=[p for p in scope['scenarios']if p['scenario']==current['scenario']]
            head=HEADS[project]
            open_rows=[dict(number=i+1,group=r['group'],head=head,bot_owned=True,manually_edited=r['name']==edited)for i,r in enumerate(previous['roster'])]
            req=snapshot(original,scope,point,[dict(group=r['group'])for r in current['roster']],open_rows)
            req.pop('pr_creation_order');req['complete']=complete
            req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
            got=evaluate(binary,req);wanted=expected(current,previous,edited,complete)
            equal(len(got['decisions']),len(wanted));equal(got['dashboard_update'],None)
            by_name={r['name']:r for r in current['roster']};open_by={p['group']['name']:p for p in open_rows}
            for item in got['decisions']:
                name=item['group'];action=wanted[name];equal(item['action'],action)
                equal((item['number'],item['expected_head']),(open_by[name]['number'],head))
                if complete and name!=edited:
                    equal(item['source_internal_checks'],expected_review(point,by_name[name]['pending']))
                else:
                    equal(item.get('source_internal_checks'),None)
                counts[tag+':'+action]+=1
            if complete:equal(got['source_internal_checks_summary']['unrepresented_source_branches'],current['unsupported'])
            else:equal(got['source_internal_checks_summary']['status'],'ordinary_internal_check_scope_incomplete')
            counts['snapshots']+=1
    equal(dict(counts),{
        'snapshots':12,'forward:update':10,'forward:unchanged':11,'forward:hold_checks':12,
        'reverse:update':13,'reverse:unchanged':20,'converged_current:unchanged':21,'converged_current:hold_checks':12,
        'converged_prior:unchanged':33,'manual_existing:hold_manual':2,'manual_existing:update':8,'manual_existing:unchanged':11,'manual_existing:hold_checks':12,
        'incomplete_readback:hold_incomplete':33})
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',required=True,type=Path)
    p.add_argument('--source-reference',action='store_true');p.add_argument('--binary',type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw));points=prepare(cases)
    print(json.dumps(dict(source_groups=66,source_cases=actual_source(a.reference_root,points)if a.source_reference else None,
        native=native(a.binary,original,app,cases)if a.binary else None,external_operations=0)))
if __name__=='__main__':main()
