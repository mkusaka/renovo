"""Compare the independent source presentation to the existing typed lifecycle.

Native output only, never a live PR or actual badge lookup. Verify all retained
member identities and separate ordinals, old output equality and held roster.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

from best_practices_oracle import equal
from compare import require
from original_app_internal_checks_oracle import snapshot
from original_combined_ordinary_lifecycle_oracle import DATA, DATA_SHA, FLAGS, derive
from original_complete_tree_candidates_native_oracle import invoke
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table, checked, fixtures

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT/'fixtures/original-complete-tree-source/combined-branch-presentation.reference.json'
SOURCE_SHA = 'd307de8efe642070c21327208f8e4c3f58de12c013a5dec00e23ed70a704302b'


def native(binary, original, app, cases, reference):
    scopes = {(r['project'],r['scenario']): r for r in reference['scopes']}
    counts = [0,0,0,0]
    for c in cases:
        project=c['project']; scope,=[s for s in app['scopes'] if s['project']==project]
        point,=[p for p in scope['scenarios'] if p['scenario']==c['scenario']]
        source=scopes.pop((project,c['scenario']))
        req=snapshot(original,scope,point,[dict(group=x['group']) for x in c['roster']]); req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        req['source_internal_checks']['include_original_maintenance_facts']=True
        req['source_internal_checks']['include_original_held_literal_facts']=True
        before=evaluate(binary,req)
        req['source_internal_checks']['include_original_branch_presentation']=True
        got=evaluate(binary,req);summary=got['source_internal_checks_summary']; display=summary.pop('source_presentation')
        equal(got,before); equal(summary['unrepresented_source_branches'],c['unsupported'])
        equal(display['source_observation_sha256'],source['observation_sha256'])
        equal(display['status'],'reviewed_ordinary_source_presentation')
        equal(display['ordinary_presentations'],len(c['roster']))
        equal({k:v for k,v in display.items() if k not in ('status','source_observation_sha256','ordinary_presentations','rows')},dict(full_pr_body_checked=False,actual_badges_checked=False,remote_stage=False,executable=False))
        candidate=invoke(binary,req['source_internal_checks']['candidate_request'])
        for row,expected,branch in zip(display['rows'],source['rows'],candidate['branches'],strict=True):
            expected=copy.deepcopy(expected); metadata=expected['presentation']
            equal(row['source_branch'],metadata['source_branch']);equal(row['source_branch'],branch['name'])
            equal(row['member_count'],len(metadata['members']))
            if expected['ordinary_group_represented']:
                equal(row['status'],'observed_source_metadata')
                for member,i in zip(row['metadata']['members'],branch['member_indices'],strict=True):
                    equal(member.pop('occurrence_ordinal'),candidate['flattened'][i]['occurrence_ordinal'])
                equal(row['metadata'],metadata)
                counts[0]+=1;counts[1]+=row['member_count']
            else:
                equal(row['status'],'held_unrepresented_source_presentation');require('metadata' not in row)
                counts[2]+=1;counts[3]+=row['member_count']
    equal(scopes,{});equal(counts,[69,155,10,13])
    return dict(native_cases=6,ordinary_presentations=counts[0],ordinary_members=counts[1],held_branches=counts[2],held_members=counts[3],external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True);p.add_argument('--binary',type=Path,required=True)
    a=p.parse_args();original,_,previous=fixtures(a.reference_root);app=app_table();cases=derive(original,previous,app)
    raw=DATA.read_bytes();equal(hashlib.sha256(raw).hexdigest(),DATA_SHA)
    equal(cases,json.loads(raw));source=checked(SOURCE,SOURCE_SHA)
    print(json.dumps(native(a.binary,original,app,cases,source)))


if __name__=='__main__':main()
