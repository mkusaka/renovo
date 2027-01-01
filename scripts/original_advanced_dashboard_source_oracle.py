"""Fixed advanced original ordinary dashboard data and pure body comparison.

Only known ordinary metadata and pure rendering helpers run. The result
roster is explicitly synthetic; no source worker, issue or security section
is executed and no unknown branch is claimed to have actually run.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
import original_complete_tree_source_oracle as common
from original_source_dashboard_metadata_oracle import MARKER, INSERTION, SOURCE_FILES, validate_metadata
from original_source_dashboard_body_oracle import PROBE as BODY_PROBE
from original_source_internal_checks_oracle import app_table

HISTORY_SHA='716461cd2558a6c37314006cb45cfda03ef1f554e69df2530e3f01e96bf84af2'


def actual_metadata(reference,tree,public,supplied):
    for filename,digest in SOURCE_FILES.items():equal(hashlib.sha256((reference/filename).read_bytes()).hexdigest(),digest)
    original=fixture('branch-witness.reference.json',SOURCE_SHA)
    history=fixture('branch-history-all-app.reference.json',HISTORY_SHA)
    old_probe=common.PROBE
    marker="scenario.name==='common_currents'||scenario.name==='historical_compare_versions_6_1_0'"
    require(INSERTION.count(marker)==1 and common.PROBE.count(MARKER)==1)
    probe=INSERTION.replace(marker,"scenario.name==='all_ready'||scenario.name==='mixed_age'")
    common.PROBE=old_probe.replace(MARKER,probe+MARKER)
    try:actual=common.capture(reference,tree,public,common.read_prior(supplied))
    finally:common.PROBE=old_probe
    projects={};scope_data=app_table()['scopes']
    for project in (ESLINT,PI):
        before=original['results'][project];after=actual['results'][project]
        scope,=[s for s in scope_data if s['project']==project];cases=[]
        for row,expected,h,point in zip(after['branch_witness'],before['branch_witness'],history['projects'][project]['cases'],scope['scenarios'],strict=True):
            if row['scenario']=='common_currents':continue
            equal(row['scenario'],h['scenario']);equal(row['scenario'],point['scenario'])
            observed=row.pop('source_dashboard_metadata');equal(row,expected)
            meta=validate_metadata(observed,expected,h['rows'])
            equal(sum(len(f['deps'])for f in meta['package_files']),len(before['inventory']))
            equal(meta['config']['osv_summary'],'none');equal([meta['dependency_warnings_markdown'],meta['abandoned_markdown']],['',''])
            require(meta['config']['enabled'] and not meta['config']['autoclose'] and not meta['config']['group_by_base'])
            cases.append(dict(scenario=row['scenario'],source_observation_sha256=point['observation_sha256'],
                source_presentation_sha256=h['presentation_sha256'],metadata=meta))
        projects[project]=dict(commit=after['commit'],tree=after['tree'],cases=cases)
    equal(actual,original)
    equal(sum(len(c['metadata']['branches'])for p in projects.values()for c in p['cases']),72)
    equal(sum(sum(len(f['deps'])for f in c['metadata']['package_files'])for p in projects.values()for c in p['cases']),100)
    return projects


def ledger(project,point,case,history):
    groups={g['group']['name']:g for g in point['groups']};rows={r['source_branch']:r for r in history['rows']}
    ready=[name for name,g in groups.items()if not g['pending']]
    closed_name=next(name for name in ready if not rows[name]['recreate_closed'])
    open_names=[name for name in ready if name!=closed_name] if project==ESLINT else [next(name for name in ready if name!=closed_name and rows[name]['recreate_closed'])]
    open_numbers={name:200+i for i,name in enumerate(open_names)}
    closed_number=1001;closed=rows[closed_name]
    closed_observation=[dict(number=closed_number,branch=closed_name,pr_title=closed['pr_title'],target_branch=closed['base_branch'],state='closed',readback='closed',readback_number=closed_number)]
    branch_results=[];unknown=[]
    for branch in case['metadata']['branches']:
        name=branch['source_branch'];number=None
        if name not in groups:
            # Explicit independent synthetic display fixture only. The typed
            # source lifecycle does not infer a real result for this row.
            result='not-scheduled';unknown.append(name)
        elif name==closed_name:result='already-existed';number=closed_number
        elif groups[name]['pending']:result='pending'
        elif name in open_numbers:result='done';number=open_numbers[name]
        else:
            equal(project,PI);result='pr-limit-reached'
        branch_results.append(dict(source_branch=name,result=result,pr_number=number,blocked_by=None))
    return dict(branches=branch_results,closed=closed_observation,open_numbers=open_numbers,
                created_last_hour=2 if project==PI else 0,synthetic_unrepresented_results=unknown)


def source_bodies(reference,projects):
    history=fixture('branch-history-all-app.reference.json',HISTORY_SHA);app=app_table();cases=[]
    for scope in app['scopes']:
        project=scope['project']
        for case in projects[project]['cases']:
            point,=[p for p in scope['scenarios']if p['scenario']==case['scenario']]
            h,=[p for p in history['projects'][project]['cases']if p['scenario']==case['scenario']]
            state=ledger(project,point,case,h);case['ledger']=state
            cases.append(dict(name=project+':'+case['scenario'],observed=case['metadata'],request=dict(source_dashboard=dict(branches=state['branches']))))
    # The ordinary source helper is unchanged. Only input transport uses a
    # fixed local temp file to avoid the known large-stdin EAGAIN.
    marker="const cases=JSON.parse(readFileSync(0,'utf8'));";require(BODY_PROBE.count(marker)==1)
    probe=BODY_PROBE.replace(marker,"const cases=JSON.parse(readFileSync(process.env.ORIGINAL_ADVANCED_DASHBOARD_INPUT,'utf8'));")
    with TemporaryDirectory()as d:
        path=Path(d)/'ordinary-dashboard-input.json';path.write_text(json.dumps(cases))
        proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={d}','--input-type=module','-e',probe],cwd=reference,
            env={'PATH':os.environ['PATH'],'RENOVATE_X_IGNORE_RE2':'true','LOG_LEVEL':'fatal','ORIGINAL_ADVANCED_DASHBOARD_INPUT':str(path)},capture_output=True,timeout=60)
    if proc.returncode:raise ValueError('fixed ordinary advanced source sections failed: '+proc.stderr.decode(errors='replace')[-2000:])
    actual=load(proc.stdout)['result'];equal([r['name']for r in actual],[r['name']for r in cases])
    by_case={r['name']:r for r in actual}
    for project,scope in projects.items():
        for case in scope['cases']:
            obs=case['metadata'];sections=by_case[project+':'+case['scenario']]
            header=obs['config']['header'];equal(obs['config']['footer'],'')
            body=(header+'\n\n' if header else '')+sections['deprecations']+sections['branch_sections']+obs['detected_dependencies_markdown']
            case['ordinary_body']=body;case['ordinary_body_sha256']=hashlib.sha256(body.encode()).hexdigest()
    return projects


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json'):p.add_argument('--'+name,type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();projects=source_bodies(a.reference_root,actual_metadata(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json))
    result=dict(schema=1,revision=REVISION,branch_witness_sha256=SOURCE_SHA,history_sha256=HISTORY_SHA,
                projects=projects,source_branch_results_observed=False,full_live_dashboard_complete=False,external_issue_operations=0)
    raw=(json.dumps(result,indent=2,sort_keys=True,ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(),source_branches=72,source_occurrences=100,bodies=4,external_operations=0)))


if __name__=='__main__':main()
