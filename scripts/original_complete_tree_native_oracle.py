"""Exact fixed original complete-tree native extraction, not candidate parity."""
import argparse
import copy
import hashlib
import gzip
import json
from pathlib import Path
import subprocess
from best_practices_composite_oracle import ROOT,digest
from best_practices_oracle import PI,equal
from compare import REVISION,load,require
from original_complete_tree_source_oracle import TREE_SHA,inputs,read_prior
from original_npm_source_branch_native_oracle import payload as supplied_payload

COMMAND='inspect-best-practices-original-complete-tree'
SOURCE_SHA='271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859'

def request_for(project,files,tree,prior,recommended):
    source=prior['results'][project]
    old=supplied_payload(project,files,source,recommended,source['reports'][0])
    profile=old['profile'];workflow=None
    if project==PI:
        path='.github/workflows/ci.yml';workflow=dict(basis=dict(profile['basis']),path=path,contents=files[path],sha256=digest(files[path]))
    return dict(schema=1,profile=profile,workflow=workflow,project=project,tree_fixture=tree)

def invoke(binary,q,valid=True):
    p=subprocess.run([binary,COMMAND],input=json.dumps(q).encode(),env={},capture_output=True,timeout=60)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f'native complete tree rejected input: {p.stderr.decode(errors="replace")}')
    return load(p.stdout)

def subset(r,s):return {k:r[k] for k in s}

def compare(r,q,expected):
    equal([r['basis'],r['project'],r['tree_fixture_sha256'],r['commit'],r['tree'],r['actual_blob_count'],r['captured_file_count']],[q['profile']['basis'],q['project'],TREE_SHA,expected['commit'],expected['tree'],expected['blob_count'],expected['captured_count']])
    equal([r['source_declaration_count'],r['source_lookup_eligible_count'],r['source_extraction_skip_count']],[expected['metrics']['declarations'],expected['metrics']['lookup_eligible'],sum(expected['metrics']['source_extraction_skips'].values())])
    require(r['finite_fixed_tree_extraction_complete']);require(not any(r[k] for k in ('generalized_manager_discovery_complete','full_tree_candidate_scope_complete','actual_registry_verified','artifact_complete','executable')))
    equal([subset(m,s) for m,s in zip(r['manager_matches'],expected['matched'],strict=True)],expected['matched'])
    equal(r['unmatched_uncaptured_paths'],expected['unmatched_uncaptured_paths'])
    keys=('manager','path','dependency_count','lock_files')
    equal([{k:p[k] for k in keys}for p in r['package_files']],[{k:p[k] for k in keys}for p in expected['files']])
    for a,b in zip(r['inventory'],expected['inventory'],strict=True):
        if subset(a,b)!=b:raise ValueError(f'row diff {b["manager"]}/{b["file"]}/{b["ordinal"]} { {k:(a.get(k),v) for k,v in b.items()if a.get(k)!=v} }')
        require(not a['executable']);equal(a['lookup_eligible'],a['extraction_skip'] is None)
        equal(a['candidate_boundary'],'held_complete_tree_candidate_scope_not_verified' if a['lookup_eligible']else 'observed_source_extraction_skip')
    if q['project']==PI:
        duplicates=[x for x in r['inventory'] if x['file']=='.github/workflows/workflow-lint.yml' and x['name']=='actions/checkout']
        equal(len(duplicates),4);equal([x['ordinal']for x in duplicates],[0,1,2,4]);require(len({x['native_literal_offset'] for x in duplicates})==4);require(all(x['file_replace_position']is None for x in duplicates))
    return dict(declarations=len(r['inventory']),lookup_eligible=r['source_lookup_eligible_count'],skips=r['source_extraction_skip_count'],manager_matches=len(r['manager_matches']))

def native(root,tree,public,prior_path,binary):
    prior=read_prior(prior_path);tree_text=tree.read_text();source_path=ROOT/'fixtures/original-complete-tree-source/branch-witness.reference.json';raw=source_path.read_bytes() if source_path.exists() else gzip.decompress(source_path.with_suffix('.json.gz').read_bytes());equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA);source=load(raw);equal(source['revision'],REVISION)
    metrics={};base=None;recommended=(root/'lib/data/monorepo.json').read_text()
    for project,(_,_,files) in inputs(tree,public).items():
        q=request_for(project,files,tree_text,prior,recommended);r=invoke(binary,q);metrics[project]=compare(r,q,source['results'][project])
        if project==PI:base=q
    require(base is not None)
    for kind in ('tree_byte','tree_reformatted','project','workflow_missing','workflow_tampered','profile_lock','profile_config','rules','schema','unknown_field'):
        q=copy.deepcopy(base)
        if kind=='tree_byte':q['tree_fixture']+='\n'
        elif kind=='tree_reformatted':q['tree_fixture']=json.dumps(json.loads(q['tree_fixture']),indent=2)
        elif kind=='project':q['project']='not-original'
        elif kind=='workflow_missing':q['workflow']=None
        elif kind=='workflow_tampered':q['workflow']['contents']+='\n'
        elif kind=='profile_lock':q['profile']['lock']+='\n'
        elif kind=='profile_config':q['profile']['config']+='\n'
        elif kind=='rules':q['profile']['rules']+='\n'
        elif kind=='schema':q['schema']=2
        elif kind=='unknown_field':q['execute']=True
        invoke(binary,q,False)
    return dict(revision=REVISION,source_native_differences=0,profiles=metrics,negative_controls=10,artifact_complete=False,full_tree_candidate_scope_complete=False,executable=False)

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',required=True,type=Path);p.add_argument('--tree-json',required=True,type=Path);p.add_argument('--public-root',required=True,type=Path);p.add_argument('--supplied-source-json',required=True,type=Path);p.add_argument('--binary',required=True,type=Path);a=p.parse_args();print(json.dumps(native(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.binary),indent=2))
if __name__=='__main__':main()
