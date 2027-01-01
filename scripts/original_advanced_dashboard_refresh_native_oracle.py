"""Compare the existing ordinary refresh path on exact advanced source ledgers."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from original_advanced_dashboard_refresh_source_oracle import ADVANCED_SHA
from original_advanced_dashboard_native_oracle import request
from original_complete_tree_candidates_native_oracle import fixture
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table, fixtures

SOURCE_SHA="5ada668dbe044bd4c5283fa24664b6d01173b09eacb9c81408129b302de25d06"


def native(binary,original,source):
    previous=fixture('dashboard-advanced.reference.json',ADVANCED_SHA);app=app_table()
    counts=dict(cases=0,unchanged=0,would_update=0,carried=0,not_carried=0)
    equal(source['previous_advanced_source_sha256'],ADVANCED_SHA)
    for case in source['cases']:
        project=case['project'];scenario=case['scenario'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==scenario]
        prior,=[p for p in previous['projects'][project]['cases']if p['scenario']==scenario]
        current=copy.deepcopy(prior);current['ledger']=case['current_ledger'];req=request(original,scope,point,current)
        req['source_dashboard']['refresh']=dict(previous_branches=prior['ledger']['branches'],readback=case['readback'])
        got=evaluate(binary,req);dashboard=got['source_dashboard'];equal(dashboard['status'],'ready_finite_ordinary')
        equal(dashboard['ordinary_body'],case['current']);equal(hashlib.sha256(dashboard['ordinary_body'].encode()).hexdigest(),case['current_body_sha256'])
        equal(dashboard['full_live_dashboard_complete'],False);equal(dashboard['actual_issue_operation'],False)
        refresh=dashboard.pop('refresh');equal(refresh,case['expected'])
        prior_req=copy.deepcopy(req);prior_req['source_dashboard'].pop('refresh');equal(got,evaluate(binary,prior_req))
        counts['cases']+=1;counts[refresh['status']]+=1
        counts['carried']+=sum(x['carried']for x in refresh['checked_branches']);counts['not_carried']+=sum(not x['carried']for x in refresh['checked_branches'])
    equal(counts,dict(cases=12,unchanged=4,would_update=8,carried=6,not_carried=2));return counts


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','source-reference','binary'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    raw=a.source_reference.read_bytes();equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,json.loads(raw)),external_issue_operations=0),indent=2))

if __name__=='__main__':main()
