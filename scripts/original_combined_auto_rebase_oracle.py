"""Fixed ordinary source-auto rebase across all 69 reviewed source Groups.

Existing pinned reuse helper with inert branch/PR facts only. No actual Git
rebase, tool, source project, workflow, registry, provider or PR operation.
"""
import argparse
from collections import Counter
import copy
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from best_practices_oracle import equal
from compare import require, load
from original_source_internal_checks_oracle import app_table, fixtures
from original_combined_ordinary_lifecycle_oracle import DATA, DATA_SHA, FLAGS, derive
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import PROBE, HEADS, evaluate, sha, source_inputs

VARIANTS = {
    'behind': (True,False,False,False,False,False,False),
    'conflict': (False,False,False,False,True,False,False),
    'queue': (True,False,True,True,False,False,False),
    'keep': (True,True,True,False,False,False,False),
    'modified': (True,False,False,True,True,True,False),
    'duplicate_pending': (True,False,False,True,True,False,True),
}


def rows(cases):
    result=[]
    for c in cases:
        for r in c['roster']:
            for name,(behind,keep,queue,force,conflict,modified,duplicate) in VARIANTS.items():
                auto=r['automerge']
                if keep:mode,reason='behind-base-branch','keep_updated'
                elif queue:mode,reason='conflicted','merge_queue'
                elif auto:mode,reason='behind-base-branch','source_automerge'
                elif force:mode,reason='behind-base-branch','force_up_to_date'
                else:mode,reason='conflicted','default_conflicted'
                needs=(mode=='behind-base-branch' and behind)or conflict
                action='unchanged'if modified or duplicate or not needs else 'rebase'
                result.append(dict(name=c['project']+':'+c['scenario']+':'+r['name']+':'+name,
                    project=c['project'],scenario=c['scenario'],variant=name,
                    group=r['group'],source_pending=r['pending'],source_automerge=auto,
                    behind=behind,observation=dict(source_mode='auto',keep_updated=keep,merge_queue=queue,
                    force_up_to_date=force,conflicted=conflict,branch_modified=modified),
                    expected=dict(effective_mode=mode,reason=reason,source_automerge=auto,
                    source_rebase_needed=needs,branch_modified=modified,pending=duplicate),
                    source_action=action,native_action='hold_checks'if r['pending']else action))
    equal(len(result),414)
    return result


def source_reference(reference,profiles,cases):
    probe=PROBE
    for old,new in (
        ("const {profiles,cases}=JSON.parse(readFileSync(0,'utf8'));","const {profiles,cases}=JSON.parse(readFileSync(process.env.ORIGINAL_AUTO_INPUT,'utf8'));"),
        ("branchName:p.group.name,","branchName:c.group.name,"),
        ("automerge:p.source_automerge,","automerge:c.source_automerge,"),
        ("upgrades:p.members.map(m=>({packageFile:m.file,rangeStrategy:'replace'}))","upgrades:c.group.updates.map(m=>({packageFile:m.dep.file,rangeStrategy:'replace'}))"),
        ("sourceBranch:p.group.name,","sourceBranch:c.group.name,"),
    ):
        require(probe.count(old)==1);probe=probe.replace(old,new)
    with TemporaryDirectory()as d:
        path=Path(d)/'ordinary-auto.json';path.write_text(json.dumps(dict(profiles=profiles,cases=cases)))
        p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={d}','--input-type=module','-e',probe],
            cwd=reference,env={'PATH':os.environ['PATH'],'RENOVATE_X_IGNORE_RE2':'true','LOG_LEVEL':'fatal','ORIGINAL_AUTO_INPUT':str(path)},
            capture_output=True,timeout=60)
        if p.returncode:raise ValueError('fixed ordinary auto source failed: '+p.stderr.decode(errors='replace')[-2000:])
    actual=load(p.stdout)['results']
    expected=[dict(name=r['name'],effective_mode=r['expected']['effective_mode'],reuse=r['source_action']!='rebase')for r in cases if not r['expected']['pending']]
    equal(actual,expected);equal(len(actual),345)
    return len(actual)


def native(binary,original,app,cases,all_rows):
    counts=Counter()
    for c in cases:
        project=c['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==c['scenario']]
        all_groups=[dict(group=r['group'])for r in c['roster']]
        head=HEADS[project]
        opened=[dict(number=i+1,group=r['group'],head=head,bot_owned=True,manually_edited=False)for i,r in enumerate(c['roster'])]
        for variant in VARIANTS:
            selected=[r for r in all_rows if (r['project'],r['scenario'],r['variant'])==(project,c['scenario'],variant)]
            equal([r['group']for r in selected],[r['group']for r in c['roster']])
            req=snapshot(original,scope,point,all_groups,opened);req.pop('pr_creation_order')
            req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
            req['source_group_merge_intents']=True;req['policy']['sourceAutoRebase']=True
            req['checks']=[dict(number=i+1,head=head,base=req['base'],behind=r['behind'],required_checks_passed=True,
                mergeable=not r['observation']['conflicted'],reviews_satisfied=True,draft=False,
                rebase_pending=r['expected']['pending'],source_auto_rebase=r['observation'])for i,r in enumerate(selected)]
            by_name={r['group']['name']:r for r in selected}
            got=evaluate(binary,req);equal(len(got['decisions']),len(selected));equal(got['dashboard_update'],None)
            equal(got['source_internal_checks_summary']['unrepresented_source_branches'],c['unsupported'])
            for item in got['decisions']:
                r=by_name[item['group']]
                equal(item['action'],r['native_action'])
                equal(item.get('source_auto_rebase'),None if r['source_pending'] else r['expected'])
                counts[item['action']]+=1
            counts['snapshots']+=1
    equal(sum(v for k,v in counts.items()if k!='snapshots'),414)
    equal(counts['hold_checks'],72)
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--reference-root',type=Path,required=True)
    p.add_argument('--source-reference',action='store_true');p.add_argument('--binary',type=Path)
    a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(sha(raw),DATA_SHA);equal(cases,json.loads(raw))
    all_rows=rows(cases);profiles=source_inputs(a.reference_root)
    print(json.dumps(dict(known_groups=69,source_cases=source_reference(a.reference_root,profiles,all_rows)if a.source_reference else None,
        native=native(a.binary,original,app,cases,all_rows)if a.binary else None,external_operations=0)))

if __name__=='__main__':main()
