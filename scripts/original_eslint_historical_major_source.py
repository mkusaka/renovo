"""Separate actual original source comparison for historically observed PR35.

The release label and manifest/lock pair come from the existing pinned public
history fixture. Registry lookup timestamp/latest is synthetic fixed evidence,
not real release observation, archive trust or execution authorization. This
never modifies the existing six-case source witness or production config.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import CATALOG_SHA, fixture
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import PROBE, TREE_SHA, replay_complete_tree_membership, verify
from public_history_npm import MAJORS
from public_yarn_graph import proposal as historical_pair

SCENARIO='historical_compare_versions_6_1_0'
NAME='compare-versions'
SOURCE_BRANCH='renovate/compare-versions-6.x'


def source_case():
    catalog=fixture('catalogs.reference.json',CATALOG_SHA)['results'][ESLINT]
    case=copy.deepcopy(next(c for c in catalog['cases']if c['name']=='common_currents'))
    case['name']=SCENARIO
    r=next(r['response']for r in case['responses']if r['key']=='npm|'+NAME)
    equal([x['version']for x in r['releases']],['3.6.0']);equal(r['tags']['latest'],'3.6.0')
    # Same fixed readiness timestamp as common current fixture. This is a
    # controlled source-candidate experiment, not a live metadata reading.
    r['releases'].append(dict(version='6.1.0',releaseTimestamp=r['releases'][0]['releaseTimestamp']))
    r['tags']['latest']='6.1.0'
    raw=json.dumps(case['responses'],ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()
    case['response_catalogs_sha256']=hashlib.sha256(raw).hexdigest()
    return catalog['now'],case


def source_capture(root,tree,public):
    verify(root)
    source,rows,files=checked(tree,public)[ESLINT]
    historical=next(c for c in MAJORS if c[0]==35);manifest,lock=historical_pair(files,historical)
    now,case=source_case()
    with tempfile.TemporaryDirectory(prefix='renovo-eslint-historical-source-') as dirname:
        d=Path(dirname)
        for filename,contents in files.items():
            target=d/filename;require(target.is_relative_to(d));target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(contents.encode())
        inp=dict(dir=dirname,config=files['renovate.json5'],allFiles=sorted(rows),captured=sorted(files),now=now,catalogCases=[{k:v for k,v in case.items()if k!='response_catalogs_sha256'}],collectArtifacts=True)
        probe=d/'.historical-probe.json';probe.write_text(json.dumps(inp))
        env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','ORIGINAL_COMPLETE_TREE_INPUT':str(probe)}
        args=['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}',f'--allow-fs-write={dirname}','--input-type=module','-e',PROBE]
        run=subprocess.run(args,cwd=root,env=env,capture_output=True,timeout=180)
        if run.returncode:raise ValueError(run.stderr.decode(errors='replace')[-2000:])
        result=load(run.stdout)
    require(not result['missing_content_matches'] and not result['actual_external_verified'] and not result['artifact_complete'] and not result['executable'])
    report,=result['branch_witness'];equal(report['scenario'],SCENARIO)
    replay_complete_tree_membership(report)
    target=next(b for b in report['branches']if b['name']==SOURCE_BRANCH)
    member,=target['members']
    equal([member['manager'],member['dep_type'],member['name'],member['current_value'],member['release'],member['value'],member['type'],member['pending'],member['new_name']],['npm','dependencies',NAME,'^3.6.0','6.1.0','^6.1.0','major',False,None])
    literal=next(b for b in report['source_literal_artifact_witness']if b['branch']==SOURCE_BRANCH)
    changed,=literal['changed_files'];equal([changed['path'],changed['after_sha256'],changed['contents']],['package.json',historical[5],manifest]);require(literal['source_literal_sequence_complete'] and not literal['artifact_complete'])
    return dict(revision=REVISION,source_tree=source['tree'],source_commit=source['commit'],tree_fixture_sha256=TREE_SHA,
                scenario=SCENARIO,public_historical_pr=historical[0],public_historical_head=historical[1],historical_target_label=historical[4],
                historical_manifest_sha256=historical[5],historical_lock_sha256=hashlib.sha256(lock.encode()).hexdigest(),
                synthetic_timestamp_and_latest=True,actual_registry_verified=False,archive_verified=False,source_literal_only=True,
                artifact_complete=False,executable=False,catalog=case,source_report=report)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('reference-root','tree-json','public-root','output'):p.add_argument('--'+arg,required=True,type=Path)
    a=p.parse_args();r=source_capture(a.reference_root.resolve(),a.tree_json.resolve(),a.public_root.resolve());a.output.write_text(json.dumps(r,indent=2)+'\n');b=r['source_report'];print(json.dumps(dict(revision=r['revision'],scenario=r['scenario'],flat=len(b['flattened']),branches=len(b['branches']),members=sum(len(x['members'])for x in b['branches']),historical_manifest_sha256=r['historical_manifest_sha256'],historical_lock_sha256=r['historical_lock_sha256'],catalog_sha256=r['catalog']['response_catalogs_sha256'],source_literal_only=True,artifact_complete=False),indent=2))


if __name__=='__main__':main()
