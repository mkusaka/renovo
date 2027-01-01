"""Explicit synthetic ordinary result ledgers for all 69 exact source groups.

Existing fixed source metadata and ordinary pure render/refresh helpers only.
The ten unsupported source rows have display-only synthetic fixture values;
no live status, provider operation, tool, worker or issue operation.
"""
import argparse
from collections import Counter
import copy
import hashlib
import json
from pathlib import Path

from best_practices_oracle import PI, equal
from compare import require
from original_source_internal_checks_oracle import app_table, fixtures, checked
from original_combined_ordinary_lifecycle_oracle import DATA, DATA_SHA, FLAGS, derive
from original_extension_history_lifecycle_oracle import HISTORY_SHA
from original_advanced_dashboard_refresh_source_oracle import ADVANCED_SHA, body, invoke, sha
from original_source_dashboard_body_oracle import SOURCE_SHA, PROBE as BODY_PROBE
from original_source_dashboard_refresh_oracle import PROBE as REFRESH_PROBE, UTIL_SHA, marked, marker, body_readback
from original_source_dashboard_metadata_oracle import SOURCE_FILES
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import evaluate, HEADS

ROOT = Path(__file__).resolve().parents[1]
FIX = ROOT / 'fixtures/original-complete-tree-source'
TABLE = ROOT / 'src/reconcile/lifecycle/original_dashboard_combined_previous_data.json'


def data(original, source, app):
    cases = derive(original, source, app)
    raw=DATA.read_bytes(); equal(sha(raw),DATA_SHA); equal(cases,json.loads(raw))
    history = checked(FIX/'branch-history-all-app.reference.json', HISTORY_SHA)
    common = checked(FIX/'dashboard-metadata.reference.json', SOURCE_SHA)
    advanced = checked(FIX/'dashboard-advanced.reference.json', ADVANCED_SHA)
    result = []
    for c in cases:
        project, scenario, seal = (c[k] for k in ('project','scenario','source_observation_sha256'))
        h, = [h for h in history['projects'][project]['cases'] if h['scenario']==scenario]
        equal(h['observation_sha256'],seal)
        if scenario == 'common_currents':
            meta = common['common'][project]
            equal(common['source_observations'][project],seal)
        else:
            a, = [r for r in advanced['projects'][project]['cases'] if r['scenario']==scenario]
            equal(a['source_observation_sha256'],seal)
            meta = a['metadata']
        require(not meta['source_branch_results_observed'] and not meta['security_section_executed'])
        equal([r['source_branch'] for r in meta['branches']],c['source_roster_order'])
        known = {r['name']:r for r in c['roster']}
        history_rows = {r['source_branch']:r for r in h['rows']}
        ready = [r['name'] for r in c['roster'] if not r['pending']]
        closed = next((n for n in ready if not history_rows[n]['recreate_closed']),None)
        open_names = [n for n in ready if n!=closed]
        if project == PI:
            open_names = open_names[:1]
        require(open_names)
        open_numbers = {n:200+i for i,n in enumerate(open_names)}
        closed_rows = []
        if closed:
            r = history_rows[closed]
            closed_rows.append(dict(number=1001,branch=closed,pr_title=r['pr_title'],target_branch=r['base_branch'],
                state='closed',readback='closed',readback_number=1001))
        rows = []
        unknown = []
        for n in c['source_roster_order']:
            number = None
            if n not in known:
                kind = 'not-scheduled'; unknown.append(n)
            elif n==closed:
                kind = 'already-existed'; number=1001
            elif known[n]['pending']:
                kind = 'pending'
            elif n in open_numbers:
                kind = 'done'; number=open_numbers[n]
            else:
                equal(project,PI);kind='pr-limit-reached'
            rows.append(dict(source_branch=n,result=kind,pr_number=number,blocked_by=None))
        equal(unknown,[r['source_branch'] for r in c['unsupported']])
        ledger = dict(branches=rows,closed=closed_rows,open_numbers=open_numbers,
            created_last_hour=2 if project==PI else 0,synthetic_unrepresented_results=unknown)
        result.append(dict(project=project,scenario=scenario,source_observation_sha256=seal,presentation=h['presentation_sha256'],
            meta=meta,case=c,ledger=ledger))
    equal((sum(len(r['case']['roster'])for r in result),sum(len(r['ledger']['branches'])for r in result),sum(len(r['ledger']['synthetic_unrepresented_results'])for r in result)),(69,79,10))
    return result


def table(cases):
    return [dict(project=r['project'],scenario=r['scenario'],source_observation_sha256=r['source_observation_sha256'],
        known=[n for n in r['case']['source_roster_order'] if n not in r['ledger']['synthetic_unrepresented_results']],
        branches=r['ledger']['branches'])for r in cases]


def encoded(value):
    return (json.dumps(value,sort_keys=True,indent=2,ensure_ascii=False)+'\n').encode()


def source_reference(reference,cases):
    for name,digest in (SOURCE_FILES|UTIL_SHA).items():equal(sha((reference/name).read_bytes()),digest)
    specs=[];probes=[]
    for r in cases:
        prior=r['ledger'];current=copy.deepcopy(prior)
        changed=next(row for row in current['branches']if row['result']=='done')
        n=changed['source_branch'];changed['pr_number']=800;current['open_numbers'][n]=800
        name=r['project']+':'+r['scenario']
        specs.append((r,prior,current,'rebase-branch='+n))
        for suffix,ledger in (('old',prior),('new',current)):
            probes.append(dict(name=name+':'+suffix,observed=r['meta'],request=dict(source_dashboard=dict(branches=ledger['branches']))))
    actual=invoke(reference,BODY_PROBE,probes)
    equal([r['name'] for r in actual],[p['name'] for p in probes])
    by_name={a['name']:a for a in actual}
    out=[]
    for r,prior,current,target in specs:
        name=r['project']+':'+r['scenario'];old=body(r['meta'],by_name[name+':old']);new=body(r['meta'],by_name[name+':new'])
        require(old!=new and marker(target) in new)
        for variant,body_now,ledger,cached_checks,fresh_checks,selected in (
            ('noop',old,prior,[],None,[]),('consumed_check',old,prior,[target],[target],[]),('changed_existing',new,current,[],[target],[target])):
            cached=marked(old,cached_checks);fresh=marked(old,fresh_checks)if fresh_checks is not None else None
            carry=[c for c in selected if marker(c) in body_now]
            checked_rows=[dict(source_branch=c.split('-branch=',1)[1],action=c.split('-branch=',1)[0],carried=c in carry)for c in selected]
            expected=dict(status='unchanged'if cached==body_now else 'would_update',issue_number=42,would_update=cached!=body_now,
                proposed_ordinary_body=None if cached==body_now else marked(body_now,carry),checked_branches=checked_rows,
                actual_issue_operation=False,operation_authorized=False)
            out.append(dict(name=name+':'+variant,project=r['project'],scenario=r['scenario'],current=body_now,
                current_body_sha256=sha(body_now.encode()),current_ledger=ledger,cached=cached,fresh=fresh,expected=expected,
                readback=dict(complete=True,cached=body_readback(cached),fresh=body_readback(fresh)if fresh is not None else None)))
    actual=invoke(reference,REFRESH_PROBE,[{k:r[k] for k in ('name','current','cached','fresh')}for r in out])
    equal(actual,[dict(name=r['name'],**r['expected'])for r in out])
    equal(len(out),18)
    return dict(schema=1,source_branch_results_observed=False,live_dashboard_complete=False,external_operations=0,cases=out)


def native(binary,original,app,cases,expected):
    counts=Counter()
    for row in expected['cases']:
        r,=[r for r in cases if (r['project'],r['scenario'])==(row['project'],row['scenario'])]
        c=r['case'];project=r['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==r['scenario']]
        groups={g['name']:g['group']for g in c['roster']};ledger=row['current_ledger']
        opened=[dict(number=number,group=groups[name],head=HEADS[project],bot_owned=True,manually_edited=False)for name,number in ledger['open_numbers'].items()]
        req=snapshot(original,scope,point,[dict(group=g) for g in groups.values()],opened);req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        req['created_last_hour']=ledger['created_last_hour']
        req['source_closed_history']=dict(base=req['base'],target_branch='main',source_observation_sha256=r['source_observation_sha256'],
            source_presentation_sha256=r['presentation'],complete=True,closed=ledger['closed'])
        req['source_dashboard']=dict(project=project,scenario=r['scenario'],base=req['base'],
            source_observation_sha256=r['source_observation_sha256'],complete=True,ordinary_repo_problems_absent=True,
            ordinary_config_migration_absent=True,include_original_extensions=True,branches=ledger['branches'],
            refresh=dict(previous_branches=r['ledger']['branches'],readback=row['readback']))
        got=evaluate(binary,req);dashboard=got.pop('source_dashboard')
        equal(dashboard['status'],'ready_finite_ordinary');equal(dashboard['ordinary_body'],row['current'])
        equal(dashboard['refresh'],row['expected']);equal(dashboard['full_live_dashboard_complete'],False);equal(dashboard['actual_issue_operation'],False)
        equal(got['dashboard_update'],None)
        expected_rows={x['source_branch']:x for x in ledger['branches']}
        equal(len(got['decisions']),len(groups))
        for item in got['decisions']:
            expected_row=expected_rows[item['group']];kind=expected_row['result']
            equal(item['action'],dict(done='unchanged',pending='hold_checks',**{'already-existed':'hold_closed','pr-limit-reached':'hold_quota'})[kind])
        counts.update(cases=1,known=len(groups),unknown=len(c['unsupported']))
        counts[dashboard['refresh']['status']]+=1
    equal(dict(counts),dict(cases=18,known=207,unknown=30,unchanged=6,would_update=12))
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--freeze-table',action='store_true');p.add_argument('--source-output',type=Path);p.add_argument('--source-reference',type=Path)
    p.add_argument('--binary',type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();cases=data(original,source,app)
    raw=encoded(table(cases))
    if a.freeze_table:
        with TABLE.open('xb')as f:f.write(raw)
    require(TABLE.read_bytes()==raw)
    if a.source_output:
        result=source_reference(a.reference_root,cases)
        with a.source_output.open('xb')as f:f.write(encoded(result))
        print(json.dumps(dict(body_cases=12,refresh_cases=18,sha256=sha(encoded(result)),external_operations=0)))
    elif a.binary:
        require(a.source_reference is not None)
        print(json.dumps(native(a.binary,original,app,cases,json.loads(a.source_reference.read_bytes()))))
    else:
        print(json.dumps(dict(table_sha256=sha(raw),known=69,unknown=10,external_operations=0)))

if __name__=='__main__':main()
