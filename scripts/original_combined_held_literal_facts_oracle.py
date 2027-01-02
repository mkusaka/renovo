"""Exact four still-held original ordinary source literal facts.

Same fixed source candidate, only inert source literal replay in scratch;
no runtime/tool/workflow execution, real tree edit, worker or authority.
Only changed-file hashes, not changed contents, are reported.
"""
import argparse
import copy
import json
from pathlib import Path
from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import app_table,fixtures
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_source_auto_rebase_oracle import evaluate,sha
from original_app_internal_checks_oracle import snapshot
from original_complete_tree_candidates_native_oracle import fixture
from original_complete_tree_literals_native_oracle import SOURCE_SHA,invoke
import original_complete_tree_source_oracle as common
from original_combined_dashboard_oracle import encoded,ROOT

REPLACEMENT='renovate/jdx-jactionlint-replacement'
DOCKER='renovate/github-actions-non-major-updates'


def selected(project,scenario):
    if project!=PI:return []
    return [DOCKER,REPLACEMENT]if scenario=='common_currents'else [REPLACEMENT]


def redacted(branch):
    result=copy.deepcopy(branch);result['source_branch']=result.pop('branch')
    for f in result['changed_files']:f.pop('contents')
    return result


def prepare(cases):
    literal=fixture('literal-artifacts.reference.json',SOURCE_SHA);out=[]
    for c in cases:
        project,scenario=c['project'],c['scenario']
        expected=selected(project,scenario)
        branch_case,=[r for r in literal['results'][project]['branch_witness']if r['scenario']==scenario]
        results=[r for r in branch_case['source_literal_artifact_witness']if r['branch']in expected]
        equal([r['branch']for r in results],expected)
        rows=[]
        for r in results:
            step,=r['steps'];held,=[h for h in c['unsupported']if h['source_branch']==r['branch']]
            equal(held['member_count'],1);equal(held['source_pending'],False)
            if r['branch']==REPLACEMENT:
                equal(held['reason'],'replacement_worker');equal(step['status'],'changed')
                equal((step['name'],step['new_name'],step['new_value']),('jdx/jactionlint','jdx/arbitre','v3.0.0'))
                equal(r['source_literal_sequence_complete'],True);equal(len(r['changed_files']),1)
            else:
                equal(held['reason'],'non_npm_worker');equal(step['status'],'held_source_literal_edit_failed')
                equal((step['type'],step['error_kind']),('pinDigest','Error'));equal(r['changed_files'],[])
                equal(r['source_literal_sequence_complete'],False)
            rows.append(redacted(r))
        out.append(dict(project=project,scenario=scenario,source_observation_sha256=c['source_observation_sha256'],facts=rows))
    equal(sum(len(r['facts'])for r in out),4)
    return literal,out


def source_reference(reference,tree,public,supplied,literal,rows):
    # Reuse the actual pinned source capture and original checks. Only the
    # set of inert literal calls is narrowed to the exact four held records.
    original=common.PROBE
    old='for(const b of planned.branches)report.source_literal_artifact_witness.push(await sourceArtifactBranch(b));'
    new='''for(const b of planned.branches)if(b.branchName==='renovate/jdx-jactionlint-replacement'||(scenario.name==='common_currents'&&b.branchName==='renovate/github-actions-non-major-updates'))report.source_literal_artifact_witness.push(await sourceArtifactBranch(b));'''
    require(original.count(old)==1)
    common.PROBE=original.replace(old,new)
    try:actual=common.capture(reference,tree,public,common.read_prior(supplied),collect_artifacts=True)
    finally:common.PROBE=original
    expected=copy.deepcopy(literal)
    for project,r in expected['results'].items():
        for c in r['branch_witness']:
            c['source_literal_artifact_witness']=[b for b in c['source_literal_artifact_witness']if b['branch']in selected(project,c['scenario'])]
    equal(actual,expected)
    return dict(schema=1,source_literal_sha256=SOURCE_SHA,source_roster=rows,source_cases=4,external_operations=0)


def native(binary,original,app,cases,rows,source):
    equal(source['source_roster'],rows)
    for c,r in zip(cases,rows,strict=True):
        project=r['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==r['scenario']]
        req=snapshot(original,scope,point,[dict(group=x['group'])for x in c['roster']]);req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        req['source_internal_checks']['include_original_maintenance_facts']=True
        before=evaluate(binary,req)
        req['source_internal_checks']['include_original_held_literal_facts']=True
        got=evaluate(binary,req);summary=got['source_internal_checks_summary'];held=summary.pop('source_held_literal_facts')
        equal(got,before);equal(summary['unrepresented_source_branches'],c['unsupported'])
        equal(held['source_observation_sha256'],r['source_observation_sha256'])
        equal(held['status'],'reviewed_source_held_literal_facts'if r['facts']else 'no_fixed_held_literal_facts')
        equal({k:v for k,v in held.items()if k not in ('status','source_observation_sha256','facts')},dict(represented_as_ordinary_groups=False,worker_verified=False,local_artifact_equivalent=False,executable=False))
        standalone=invoke(binary,req['source_internal_checks']['candidate_request'])
        expected=[redacted(b)for b in standalone['source_literal_artifact_witness']if b['branch']in selected(project,r['scenario'])]
        equal(held['facts'],expected)
        equal([{k:v for k,v in f.items()if k!='operational_holds'}for f in held['facts']],r['facts'])
        for f in held['facts']:
            holds=f['operational_holds']
            require(('held_regex_renamed_directive_but_old_tool_commands'if f['source_branch']==REPLACEMENT else 'held_source_literal_edit_failed')in holds)
            require(all('contents'not in x for x in f['changed_files']))
    return dict(native_cases=6,held_literal_records=4,replacements=3,docker_literal_failure=1,ordinary_groups=69,unknown_groups=10,external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--tree-json',type=Path,default=ROOT/'fixtures/original-complete-tree.reference.json')
    p.add_argument('--public-root',type=Path);p.add_argument('--supplied-source-json',type=Path)
    p.add_argument('--source-output',type=Path);p.add_argument('--source-reference',type=Path);p.add_argument('--binary',type=Path)
    a=p.parse_args();original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw));literal,rows=prepare(cases)
    if a.source_output:
        require(a.public_root is not None and a.supplied_source_json is not None)
        out=source_reference(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,literal,rows);raw=encoded(out)
        with a.source_output.open('xb')as stream:stream.write(raw)
        print(json.dumps(dict(source_cases=4,sha256=sha(raw),external_operations=0)))
    elif a.binary:
        require(a.source_reference is not None)
        print(json.dumps(native(a.binary,original,app,cases,rows,json.loads(a.source_reference.read_bytes()))))
    else:print(json.dumps(dict(prepared=4,scopes=6,external_operations=0)))
if __name__=='__main__':main()
