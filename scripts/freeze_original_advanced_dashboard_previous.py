"""Freeze only the exact previously measured synthetic ordinary result rosters."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_advanced_dashboard_refresh_source_oracle import ADVANCED_SHA


def freeze(raw):
    equal(hashlib.sha256(raw).hexdigest(),ADVANCED_SHA);source=json.loads(raw)
    require(not source['source_branch_results_observed'] and not source['full_live_dashboard_complete'])
    points=[]
    for project,scope in source['projects'].items():
        for case in scope['cases']:
            branches=case['ledger']['branches']
            equal([b['source_branch']for b in branches],[b['source_branch']for b in case['metadata']['branches']])
            points.append(dict(project=project,scenario=case['scenario'],source_observation_sha256=case['source_observation_sha256'],branches=branches))
    equal(len(points),4);equal(sum(len(p['branches'])for p in points),72)
    return points


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();raw=(json.dumps(freeze(a.source.read_bytes()),sort_keys=True,indent=2)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(hashlib.sha256(raw).hexdigest())

if __name__=='__main__':main()
