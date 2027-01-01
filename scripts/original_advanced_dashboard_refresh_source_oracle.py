"""Ordinary advanced dashboard refresh with fixed before/current source body ledgers."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from best_practices_oracle import PI, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import fixture
from original_source_dashboard_body_oracle import PROBE as BODY_PROBE
from original_source_dashboard_metadata_oracle import SOURCE_FILES
from original_source_dashboard_refresh_oracle import PROBE as REFRESH_PROBE, UTIL_SHA, marked, marker, body_readback

ADVANCED_SHA='9ab4f5fe8c21832e6b284e09a7b64bcde5bda40beeb1d1d812882c3c24609957'


def sha(raw):return hashlib.sha256(raw).hexdigest()


def invoke(reference,probe,cases):
    marker_text="const cases=JSON.parse(readFileSync(0,'utf8'));";require(probe.count(marker_text)==1)
    probe=probe.replace(marker_text,"const cases=JSON.parse(readFileSync(process.env.ORIGINAL_ADVANCED_REFRESH_INPUT,'utf8'));")
    with TemporaryDirectory()as d:
        path=Path(d)/'ordinary-advanced-refresh.json';path.write_text(json.dumps(cases))
        proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={d}','--input-type=module','-e',probe],cwd=reference,
            env={'PATH':os.environ['PATH'],'RENOVATE_X_IGNORE_RE2':'true','LOG_LEVEL':'fatal','ORIGINAL_ADVANCED_REFRESH_INPUT':str(path)},capture_output=True,timeout=60)
    if proc.returncode:raise ValueError('fixed ordinary advanced refresh source failed: '+proc.stderr.decode(errors='replace')[-2000:])
    return load(proc.stdout)['result']


def changed_ledger(project,case):
    previous=case['ledger'];ledger=copy.deepcopy(previous)
    if project==PI:
        changed=next(row for row in ledger['branches']if row['result']=='pr-limit-reached')
        action='unlimit';changed['result']='done'
    else:
        changed=next(row for row in ledger['branches']if row['result']=='done');action='rebase'
    branch=changed['source_branch'];changed['pr_number']=800;ledger['open_numbers'][branch]=800
    require(branch not in ledger['synthetic_unrepresented_results'])
    return ledger,action+'-branch='+branch


def body(meta,sections):
    equal([meta['dependency_warnings_markdown'],meta['abandoned_markdown']],['','']);equal(meta['config']['osv_summary'],'none');equal(meta['config']['footer'],'')
    header=meta['config']['header']
    return (header+'\n\n'if header else '')+sections['deprecations']+sections['branch_sections']+meta['detected_dependencies_markdown']


def source_cases(reference):
    for name,digest in (SOURCE_FILES|UTIL_SHA).items():equal(sha((reference/name).read_bytes()),digest)
    prior=fixture('dashboard-advanced.reference.json',ADVANCED_SHA);planned=[];specs=[]
    for project,scope in prior['projects'].items():
        for case in scope['cases']:
            old=case['ordinary_body'];equal(sha(old.encode()),case['ordinary_body_sha256'])
            prev=case['ledger'];new,target=changed_ledger(project,case);name=project+':'+case['scenario']
            require(not prior['source_branch_results_observed'] and not prior['full_live_dashboard_complete'])
            planned.append(dict(name=name,observed=case['metadata'],request=dict(source_dashboard=dict(branches=new['branches']))))
            specs.append((project,case,old,prev,new,target))
    actual=invoke(reference,BODY_PROBE,planned);equal([r['name']for r in actual],[c['name']for c in planned])
    rows=[]
    for sections,(project,case,old,prev,new,target)in zip(actual,specs,strict=True):
        current=body(case['metadata'],sections);require(current!=old)
        first='rebase-branch='+next(iter(prev['open_numbers']));closed='recreate-branch='+prev['closed'][0]['branch']
        definitions=[('noop',old,prev,[],None,[]),('new_closed_check',old,prev,[first],[first,closed],[closed]),
                     ('changed_existing_or_quota',current,new,[closed],[closed,target],[target])]
        for variant,body_now,ledger,cached_checks,fresh_checks,selected in definitions:
            cached=marked(old,cached_checks);fresh=marked(old,fresh_checks)if fresh_checks is not None else None
            carry=[comment for comment in selected if marker(comment) in body_now]
            checked=[]
            for comment in selected:
                action,branch=comment.split('-branch=',1);checked.append(dict(source_branch=branch,action=action,carried=comment in carry))
            checked.sort(key=lambda c:c['source_branch'])
            expected=dict(status='unchanged' if cached==body_now else 'would_update',issue_number=42,would_update=cached!=body_now,
                proposed_ordinary_body=None if cached==body_now else marked(body_now,carry),checked_branches=checked,
                actual_issue_operation=False,operation_authorized=False)
            rows.append(dict(name=project+':'+case['scenario']+':'+variant,project=project,scenario=case['scenario'],
                current=body_now,current_body_sha256=sha(body_now.encode()),current_ledger=ledger,cached=cached,fresh=fresh,
                expected=expected,readback=dict(complete=True,cached=body_readback(cached),fresh=body_readback(fresh)if fresh is not None else None)))
    equal(len(rows),12)
    # Source helper receives only the inert ordinary body/readback facts.
    actual=invoke(reference,REFRESH_PROBE,[{k:r[k]for k in ('name','current','cached','fresh')}for r in rows])
    equal(actual,[dict(name=r['name'],**r['expected'])for r in rows])
    return dict(schema=1,revision=REVISION,previous_advanced_source_sha256=ADVANCED_SHA,cases=rows,external_issue_operations=0,operation_authorized=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();result=source_cases(a.reference_root);raw=(json.dumps(result,indent=2,sort_keys=True,ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(json.dumps(dict(sha256=sha(raw),source_cases=len(result['cases']),external_issue_operations=0)))


if __name__=='__main__':main()
