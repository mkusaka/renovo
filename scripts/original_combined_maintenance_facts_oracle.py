"""Same-candidate held maintenance facts for all six fixed ordinary scopes.

Only the pinned source pure branch/schedule helper is used, with the
source-verified complete-tree roster kept separately. No lock refresh,
package manager, real worker, provider, PR, workflow or authority.
"""
import argparse
import copy
from datetime import datetime,timezone
import json
import os
from pathlib import Path
import subprocess

from best_practices_oracle import PI,equal
from compare import load,require
from groups_oracle import verify
from original_source_internal_checks_oracle import app_table,fixtures
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_source_auto_rebase_oracle import evaluate,sha
from original_app_internal_checks_oracle import snapshot
from maintenance_branch_intent_oracle import PROBE,LOCKS
from maintenance_branch_native_oracle import invoke,compare
from original_combined_dashboard_oracle import encoded

MAINTENANCE='renovate/lock-file-maintenance'


def prepare(original,source,app,cases):
    rows=[]
    for c in cases:
        project=c['project'];scenario=c['scenario']
        branch_case,=[r for r in source['results'][project]['branch_witness']if r['scenario']==scenario]
        b,=[b for b in branch_case['branches']if b['name']==MAINTENANCE]
        h,=[r for r in c['unsupported']if r['source_branch']==MAINTENANCE]
        equal(h['reason'],'maintenance_worker');equal(h['source_pending'],False)
        files=[m['file']for m in b['members']]
        equal(files,['pnpm-workspace.yaml','package.json']if project==PI else ['package.json'])
        equal(len(files),h['member_count'])
        for m in b['members']:
            equal((m['type'],m['manager'],m['name'],m['datasource'],m['value'],m['pending']),('lockFileMaintenance','npm',None,None,None,False))
        p=original['projects'][project]
        observed,=[r['observed']for r in p['cases']if r['name']==scenario]
        rows.append(dict(project=project,scenario=scenario,source_observation_sha256=c['source_observation_sha256'],
            source_member_files=files,source_pending=False,source_branch=MAINTENANCE,lock_owner=p['profile']['basis']['lock_path'],
            now=observed['now'],source_automerge=b['auto'],source_platform_automerge=b['platform'],source_automerge_type=b['mode']))
    equal(len(rows),6);equal(sum(len(r['source_member_files'])for r in rows),9)
    return rows


def source_reference(reference,original,rows):
    verify(reference)
    instants=sorted({r['now']for r in rows});equal(len(instants),1)
    samples=[]
    for project,p in original['projects'].items():
        profile=p['profile'];lock=profile['basis']['lock_path']
        samples.append(dict(id=project,raw=profile['config'],manifest=json.loads(profile['manifest']),locks={LOCKS[lock]:lock}))
    payload=dict(samples=samples,instants=[datetime.fromtimestamp(x,timezone.utc).isoformat()for x in instants])
    proc=subprocess.run(['node','--permission','--allow-fs-read=.','--input-type=module','-e',PROBE],cwd=reference,
        env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=json.dumps(payload).encode(),
        capture_output=True,timeout=60)
    if proc.returncode:raise ValueError('fixed ordinary maintenance source helper failed: '+proc.stderr.decode(errors='replace')[-2000:])
    measured=load(proc.stdout)['rows'];equal(len(measured),2)
    by_project={}
    for row in measured:
        project=row['id'];equal(sha(row.pop('catalog_text').encode()),original['projects'][project]['profile']['basis']['rules_sha256'])
        b,=row['branches'];equal(b['branch'],MAINTENANCE);equal(b['scheduled'],[False])
        equal(b['schedule'],['* 0-3 * * 1']);equal(b['timezone'],'UTC')
        require(b['maintenance'] if 'maintenance'in b else b['upgrades']==1)
        by_project[project]=row
    for r in rows:
        b,=by_project[r['project']]['branches']
        equal((r['source_automerge'],r['source_platform_automerge'],r['source_automerge_type']),(b['automerge'],b['platform'],b['type']))
    return dict(schema=1,instants=instants,source_profiles=by_project,source_roster=rows,external_operations=0)


def native(binary,original,app,cases,rows,reference):
    equal(reference['source_roster'],rows)
    for c,r in zip(cases,rows,strict=True):
        project=r['project'];scenario=r['scenario'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==scenario]
        req=snapshot(original,scope,point,[dict(group=x['group'])for x in c['roster']]);req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        legacy=evaluate(binary,req)
        req['source_internal_checks']['include_original_maintenance_facts']=True
        got=evaluate(binary,req);summary=got['source_internal_checks_summary'];maintenance=summary.pop('source_maintenance')
        equal(got,legacy)
        equal(summary['unrepresented_source_branches'],c['unsupported'])
        equal(maintenance['status'],'reviewed_source_maintenance_facts')
        facts=maintenance['facts'];policy=facts.pop('source_policy_review')
        equal(facts,dict(source_observation_sha256=r['source_observation_sha256'],source_branch=MAINTENANCE,
            source_member_files=r['source_member_files'],source_pending=False,lock_owner=r['lock_owner'],lock_owner_count=1))
        equal({k:v for k,v in maintenance.items()if k not in ('facts','status')},dict(represented_as_ordinary_group=False,maintenance_worker_verified=False,local_artifact_equivalent=False,executable=False))
        cand=req['source_internal_checks']['candidate_request']
        profile=cand['extraction']['profile']
        request=dict(schema=1,profile=profile,observed=dict(basis=profile['basis'],origin=cand['observed']['origin'],now=cand['observed']['now']),
            trusted=cand['trusted']['policy'])
        standalone=invoke(binary,request);equal(policy,standalone)
        compare(project,reference['source_profiles'][project],policy,request,0)
    return dict(native_cases=len(rows),source_members=sum(len(r['source_member_files'])for r in rows),ordinary_groups=sum(len(c['roster'])for c in cases),unknown_groups=sum(len(c['unsupported'])for c in cases),external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-output',type=Path);p.add_argument('--source-reference',type=Path);p.add_argument('--binary',type=Path)
    a=p.parse_args();original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw));rows=prepare(original,source,app,cases)
    if a.source_output:
        out=source_reference(a.reference_root,original,rows);raw=encoded(out)
        with a.source_output.open('xb')as stream:stream.write(raw)
        print(json.dumps(dict(source_profiles=2,source_cases=6,source_members=9,sha256=sha(raw),external_operations=0)))
    elif a.binary:
        require(a.source_reference is not None)
        print(json.dumps(native(a.binary,original,app,cases,rows,json.loads(a.source_reference.read_bytes()))))
    else:print(json.dumps(dict(scopes=len(rows),source_members=9,external_operations=0)))
if __name__=='__main__':main()
