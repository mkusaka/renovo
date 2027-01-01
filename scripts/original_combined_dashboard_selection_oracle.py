"""Exact ordinary display-only dashboard selection and capacity comparisons.

Frozen prior synthetic dashboard and observed branch-capacity roster.
Checkboxes are only presentation; no trusted approval or pending gate
change, no actual issue/provider/SCM/tool/worker operation.
"""
import argparse
from collections import Counter
import copy
import json
from pathlib import Path

from best_practices_oracle import PI,equal
from compare import require
from original_combined_dashboard_oracle import data,table,encoded,ROOT,FIX,FLAGS
from original_advanced_dashboard_refresh_source_oracle import body,invoke,sha
from original_source_dashboard_body_oracle import PROBE as BODY_PROBE
from original_source_dashboard_refresh_oracle import PROBE as REFRESH_PROBE, UTIL_SHA, marked, marker,body_readback
from original_source_dashboard_metadata_oracle import SOURCE_FILES
from original_source_auto_rebase_oracle import evaluate,HEADS
from original_source_internal_checks_oracle import app_table,fixtures,checked
from original_app_internal_checks_oracle import snapshot

PRIOR_SHA='7346c754ac7bfd95b0bc6a1a93d59869c5f45f89abe7033d15b7edffbd15d5b7'


def prepare(cases):
    old=checked(FIX/'dashboard-combined.reference.json',PRIOR_SHA)
    require(not old['source_branch_results_observed'] and not old['live_dashboard_complete'])
    result=[];probes=[]
    for r in cases:
        project,scenario=r['project'],r['scenario'];c=r['case'];name=project+':'+scenario
        prior,=[p for p in old['cases']if p['name']==name+':noop']
        current,=[p for p in old['cases']if p['name']==name+':changed_existing']
        equal(prior['current_ledger'],r['ledger'])
        ledger=copy.deepcopy(current['current_ledger'])
        base_body=prior['current'];equal(sha(base_body.encode()),prior['current_body_sha256'])
        changes=[]
        capacity=None
        if project==PI and scenario!='common_currents':
            cap,=[v for v in c['ledgers']if v['name']=='at_limit_10']
            capacity=cap['existing'];equal(len(capacity),10)
            require(all(n in capacity for n in ledger['open_numbers']))
            for row in ledger['branches']:
                if row['result']=='pr-limit-reached'and row['source_branch'] not in capacity:
                    row['result']='branch-limit-reached';changes.append(row['source_branch'])
            require(changes)
        new_body=current['current'];equal(sha(new_body.encode()),current['current_body_sha256'])
        # Both source quota types share the same ordinary rate-limited
        # section and the same display marker, independent of actual approval.
        variants=[]
        if scenario=='mixed_age':
            pending=[b['source_branch']for b in prior['current_ledger']['branches']if b['result']=='pending']
            require(pending)
            variants.append(('pending_display',['unpend-branch='+pending[0]],['unpend-branch='+pending[0]]))
        if capacity is not None:
            quota=['unlimit-branch='+b['source_branch']for b in prior['current_ledger']['branches']if b['result']=='pr-limit-reached']
            require(len(quota)>1 and all(marker(x)in base_body for x in quota))
            variants.append(('bulk_rate_limit_display',['create-all-rate-limited-prs'],quota))
        opened=list(prior['current_ledger']['open_numbers'])
        # A normal already-selected marker is consumed, not re-carried.
        rebase='rebase-branch='+opened[0]
        variants.append(('consumed_rebase_display',[rebase],[]))
        for var,fresh_checks,selected in variants:
            cached_checks=fresh_checks if var=='consumed_rebase_display'else []
            cached=marked(base_body,cached_checks);fresh=marked(base_body,fresh_checks)
            selected_rows=[];carry=[]
            for comment in selected:
                action,branch=comment.split('-branch=',1);is_carried=marker(comment)in new_body
                if is_carried:carry.append(comment)
                selected_rows.append(dict(source_branch=branch,action=action,carried=is_carried))
            selected_rows.sort(key=lambda x:x['source_branch'])
            expected=dict(status='would_update',issue_number=42,would_update=True,proposed_ordinary_body=marked(new_body,carry),
                checked_branches=selected_rows,actual_issue_operation=False,operation_authorized=False)
            result.append(dict(name=name+':'+var,project=project,scenario=scenario,current=new_body,current_body_sha256=sha(new_body.encode()),
                current_ledger=ledger,capacity=capacity,branch_quota_display=changes,cached=cached,fresh=fresh,expected=expected,
                readback=dict(complete=True,cached=body_readback(cached),fresh=body_readback(fresh))))
        probes.append(dict(name=name,observed=r['meta'],request=dict(source_dashboard=dict(branches=ledger['branches']))))
    equal(len(result),10)
    return probes,result


def source(reference,probes,rows):
    for name,digest in (SOURCE_FILES|UTIL_SHA).items():equal(sha((reference/name).read_bytes()),digest)
    actual=invoke(reference,BODY_PROBE,probes)
    equal([x['name']for x in actual],[x['name']for x in probes])
    by_name={x['name']:body(p['observed'],x)for p,x in zip(probes,actual,strict=True)}
    for row in rows:equal(row['current'],by_name[row['project']+':'+row['scenario']])
    actual=invoke(reference,REFRESH_PROBE,[{k:r[k]for k in ('name','current','cached','fresh')}for r in rows])
    equal(actual,[dict(name=r['name'],**r['expected'])for r in rows])
    return len(rows)


def native(binary,original,app,cases,expected):
    counts=Counter()
    for row in expected:
        r,=[r for r in cases if (r['project'],r['scenario'])==(row['project'],row['scenario'])]
        c=r['case'];project=r['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==r['scenario']]
        groups={g['name']:g['group']for g in c['roster']};ledger=row['current_ledger']
        opened=[dict(number=number,group=groups[name],head=HEADS[project],bot_owned=True,manually_edited=False)for name,number in ledger['open_numbers'].items()]
        req=snapshot(original,scope,point,[dict(group=g)for g in groups.values()],opened);req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        req['created_last_hour']=ledger['created_last_hour']
        req['source_closed_history']=dict(base=req['base'],target_branch='main',source_observation_sha256=r['source_observation_sha256'],
            source_presentation_sha256=r['presentation'],complete=True,closed=ledger['closed'])
        if row['capacity'] is not None:
            req['source_branch_capacity']=dict(base=req['base'],source_observation_sha256=r['source_observation_sha256'],complete=True,
                ordinary_dashboard_request_absent=True,branches=[dict(source_branch=n,exists=n in row['capacity'])for n in c['source_roster_order']])
        req['source_dashboard']=dict(project=project,scenario=r['scenario'],base=req['base'],source_observation_sha256=r['source_observation_sha256'],
            complete=True,ordinary_repo_problems_absent=True,ordinary_config_migration_absent=True,include_original_extensions=True,
            branches=ledger['branches'],refresh=dict(previous_branches=r['ledger']['branches'],readback=row['readback']))
        got=evaluate(binary,req);dashboard=got.pop('source_dashboard')
        equal(dashboard['status'],'ready_finite_ordinary');equal(dashboard['ordinary_body'],row['current']);equal(dashboard['refresh'],row['expected'])
        equal(dashboard['actual_issue_operation'],False);equal(dashboard['full_live_dashboard_complete'],False);equal(got['dashboard_update'],None)
        equal(got['source_internal_checks_summary']['unrepresented_source_branches'],c['unsupported'])
        expected_rows={b['source_branch']:b['result']for b in ledger['branches']}
        for item in got['decisions']:
            kind=expected_rows[item['group']]
            equal(item['action'],dict(done='unchanged',pending='hold_checks',**{'already-existed':'hold_closed','pr-limit-reached':'hold_quota','branch-limit-reached':'hold_quota'})[kind])
            if kind=='branch-limit-reached':equal(item['source_branch_capacity']['status'],'branch_limit_reached');counts['branch_limit_rows']+=1
        counts.update(cases=1,known=len(groups),unknown=len(c['unsupported']))
        counts['carried']+=sum(x['carried']for x in row['expected']['checked_branches'])
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-output',type=Path);p.add_argument('--source-reference',type=Path);p.add_argument('--binary',type=Path)
    a=p.parse_args();original,_,src=fixtures(a.reference_root);app=app_table();cases=data(original,src,app);probes,rows=prepare(cases)
    if a.source_output:
        count=source(a.reference_root,probes,rows)
        raw=encoded(dict(schema=1,previous_sha256=PRIOR_SHA,source_branch_results_observed=False,external_operations=0,cases=rows))
        with a.source_output.open('xb')as f:f.write(raw)
        print(json.dumps(dict(source_cases=count,source_body_cases=len(probes),sha256=sha(raw),external_operations=0)))
    elif a.binary:
        require(a.source_reference is not None)
        old=json.loads(a.source_reference.read_bytes());equal(rows,old['cases'])
        print(json.dumps(native(a.binary,original,app,cases,rows)))
    else:print(json.dumps(dict(prepared=len(rows),body_cases=len(probes),branch_limit_rows=sum(len(r['branch_quota_display'])for r in rows),external_operations=0)))
if __name__=='__main__':main()
