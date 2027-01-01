"""Compare exact ordinary advanced dashboard body with the independent source helper."""
import argparse
import copy
import json
from pathlib import Path
from best_practices_oracle import equal
from freeze_original_advanced_dashboard import freeze
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import evaluate, HEADS
from original_source_internal_checks_oracle import app_table, fixtures


def request(original,scope,point,case):
    ledger=case['ledger'];groups={g['group']['name']:g['group']for g in point['groups']}
    project=scope['project'];head=HEADS[project]
    opened=[dict(number=number,group=groups[name],head=head,bot_owned=True,manually_edited=False)for name,number in ledger['open_numbers'].items()]
    req=snapshot(original,scope,point,point['groups'],opened);req.pop('pr_creation_order')
    req['created_last_hour']=ledger['created_last_hour'];base=req['base']
    req['source_closed_history']=dict(base=base,target_branch=ledger['closed'][0]['target_branch'],
        source_observation_sha256=point['observation_sha256'],source_presentation_sha256=case['source_presentation_sha256'],complete=True,closed=ledger['closed'])
    req['source_dashboard']=dict(project=project,scenario=point['scenario'],base=base,source_observation_sha256=point['observation_sha256'],
        complete=True,ordinary_repo_problems_absent=True,ordinary_config_migration_absent=True,branches=ledger['branches'])
    return req


def native(binary,original,source):
    counts=dict(bodies=0,source_branches=0,source_occurrences=0,represented_groups=0,synthetic_unrepresented=0,
        pending=0,closed=0,quota=0,existing=0)
    for scope in app_table()['scopes']:
        project=scope['project']
        for case in source['projects'][project]['cases']:
            point,=[p for p in scope['scenarios']if p['scenario']==case['scenario']]
            equal(point['observation_sha256'],case['source_observation_sha256']);req=request(original,scope,point,case)
            got=evaluate(binary,req);meta=case['metadata'];ledger=case['ledger'];rows={r['source_branch']:r for r in ledger['branches']}
            n=len(meta['branches']);occurrences=sum(len(f['deps'])for f in meta['package_files'])
            expected=dict(status='ready_finite_ordinary',source_observation_sha256=point['observation_sha256'],source_branch_count=n,
                source_occurrence_count=occurrences,title=meta['config']['title'],ordinary_body=case['ordinary_body'],ordinary_body_complete=True,
                full_live_dashboard_complete=False,actual_issue_operation=False)
            equal(got.pop('source_dashboard'),expected)
            for item in got['decisions']:
                row=rows[item['group']];kind=row['result']
                action={'done':'unchanged','pending':'hold_checks','pr-limit-reached':'hold_quota','already-existed':'hold_closed'}[kind]
                equal(item['action'],action)
                if kind=='done':equal(item['number'],row['pr_number']);counts['existing']+=1
                elif kind=='pending':equal(item['source_internal_checks']['status'],'pending');counts['pending']+=1
                elif kind=='already-existed':equal(item['source_closed_history']['matched_closed_number'],row['pr_number']);counts['closed']+=1
                else:counts['quota']+=1
                counts['represented_groups']+=1
            equal(got['dashboard_update'],None)
            equal(sorted(ledger['synthetic_unrepresented_results']),sorted(b['source_branch']for b in point['unrepresented']))
            legacy=copy.deepcopy(req);legacy.pop('source_dashboard');equal(got,evaluate(binary,legacy))
            counts['bodies']+=1;counts['source_branches']+=n;counts['source_occurrences']+=occurrences
            counts['synthetic_unrepresented']+=len(ledger['synthetic_unrepresented_results'])
    equal([counts[k]for k in ('bodies','source_branches','source_occurrences','represented_groups','synthetic_unrepresented','closed')],[4,72,100,36,36,4])
    return counts


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','source-reference','binary'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    raw=a.source_reference.read_bytes();freeze(raw)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,json.loads(raw)),external_operations=0),indent=2))


if __name__=='__main__':main()
