"""Fixed original ordinary display-only synthetic result categories.

Same previously accepted legacy ordinary dashboard metadata; not a typed
group-result or real provider observation. No authority or operation.
"""
import argparse
import copy
import json
from pathlib import Path

from best_practices_oracle import equal
from compare import require
from original_source_dashboard_body_oracle import setup,cases,branch,PROBE
from original_advanced_dashboard_refresh_source_oracle import invoke,body,sha
from original_source_auto_rebase_oracle import evaluate
from original_combined_dashboard_oracle import encoded


def prepare(reference):
    base=cases(*setup(reference))
    variants={
        'eslint_common':[
            ('approval_size_schedule',[('needs-approval',None,None),('minimum-group-size-not-met',None,None),('not-scheduled',None,None)]),
            ('ordinary_error_edit',[('error',None,None),('needs-pr-approval',31,None),('pr-edited',32,None)]),
            ('ordinary_checks_and_other',[('pending',None,None),('done',33,'branch_automerge'),('no-work',34,'other')]),
            ('all_completed',[('automerged',None,None)]*3),
        ],
        'pi_common':[
            ('bulk_approval_schedule',[('needs-approval',None,None),('needs-approval',None,None),('not-scheduled',None,None),('not-scheduled',None,None)]),
            ('ordinary_rate_types',[('pr-limit-reached',None,None),('branch-limit-reached',None,None),('commit-per-run-limit-reached',None,None),('commit-hourly-limit-reached',None,None)]),
            ('ordinary_open_other',[('done',None,None),('done',21,None),('no-work',22,None),('automerged',None,None)]),
            ('ordinary_automerged_pending',[('pending',None,'branch_automerge'),('done',23,'other'),('no-work',None,None),('done',24,None)]),
        ],
    }
    out=[]
    for parent in base:
        for name,kinds in variants.get(parent['name'],[]):
            c=copy.deepcopy(parent);c['name']=parent['name']+':'+name
            rows=c['request']['source_dashboard']['branches'];equal(len(rows),len(kinds))
            c['request']['source_dashboard']['branches']=[branch(r['source_branch'],kind,number,blocked)for r,(kind,number,blocked)in zip(rows,kinds,strict=True)]
            out.append(c)
    equal(len(out),8)
    return out


def source(reference,cases):
    actual=invoke(reference,PROBE,cases);equal([r['name']for r in actual],[c['name']for c in cases])
    out=[]
    for c,a in zip(cases,actual,strict=True):
        output=body(c['observed'],a)
        out.append(dict(name=c['name'],request=c['request'],ordinary_body=output,body_sha256=sha(output.encode())))
    return out


def native(binary,expected):
    for c in expected:
        req=c['request'];got=evaluate(binary,req);d=got.pop('source_dashboard')
        equal(d['status'],'ready_finite_ordinary');equal(d['ordinary_body'],c['ordinary_body'])
        equal(sha(d['ordinary_body'].encode()),c['body_sha256'])
        equal(d['ordinary_body_complete'],True);equal(d['full_live_dashboard_complete'],False);equal(d['actual_issue_operation'],False)
        prior=copy.deepcopy(req);prior.pop('source_dashboard');equal(got,evaluate(binary,prior))
    return len(expected)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-output',type=Path);p.add_argument('--source-reference',type=Path);p.add_argument('--binary',type=Path)
    a=p.parse_args();cases=prepare(a.reference_root)
    if a.source_output:
        out=source(a.reference_root,cases)
        raw=encoded(dict(schema=1,ordinary_source_branch_results_observed=False,external_operations=0,cases=out))
        with a.source_output.open('xb')as f:f.write(raw)
        print(json.dumps(dict(source_cases=len(out),sha256=sha(raw),external_operations=0)))
    elif a.binary:
        require(a.source_reference is not None)
        prev=json.loads(a.source_reference.read_bytes())['cases']
        equal([(c['name'],c['request'])for c in cases],[(c['name'],c['request'])for c in prev])
        print(json.dumps(dict(native_cases=native(a.binary,prev),external_operations=0)))
    else:print(json.dumps(dict(prepared=len(cases),external_operations=0)))
if __name__=='__main__':main()
