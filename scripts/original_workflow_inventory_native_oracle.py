"""Opt-in original workflow extraction inventory; preserve legacy action bytes."""
import argparse
import copy
import json
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import PI,ROOT,equal
from compare import REVISION,load,require
from original_workflow_inventory_oracle import capture
from pi_action_candidate_scope_oracle import capture as capture_actions
from pi_action_stage_native_oracle import request,compare
from public_corpus import read_files


def raw_invoke(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-action-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=30)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    require(p.returncode==0 and not p.stderr);return p.stdout


def old_shape(report):
    r=copy.deepcopy(report);r.pop('source_extraction_skips',None);r.pop('finite_workflow_extraction_inventory_checked',None);r['outside_review'][0]='custom_regex_and_other_workflow_inventory';r.pop('identity_sha256');
    for b in r['source_branch_reviews']:b.pop('identity_sha256')
    return r


def native(root,public,binary,inventory_source,action_source,old_binary=None):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());files=read_files(public/PI,inv[PI]['files']);recommended=(root/'lib/data/monorepo.json').read_text();expected=[{k:r[k] for k in ('dep_type','name','package_name','datasource','current_value','source_versioning','extract_version','skip_reason','skip_stage','lookup_eligible')}|{'executable':False} for r in inventory_source['rows'] if not r['lookup_eligible']];rows=negative=byte_controls=0
    for scenario in action_source['reports']:
        q=request(files,action_source,scenario,recommended);legacy=raw_invoke(binary,q);out=load(legacy);compare(out,q,scenario);require('source_extraction_skips' not in out and 'finite_workflow_extraction_inventory_checked' not in out)
        explicit=copy.deepcopy(q);explicit['include_extraction_skips']=False;equal(raw_invoke(binary,explicit).hex(),legacy.hex());byte_controls+=1
        if old_binary is not None:equal(raw_invoke(old_binary,q).hex(),legacy.hex());byte_controls+=1
        explicit['include_extraction_skips']=True;new=load(raw_invoke(binary,explicit));compare(new,explicit,scenario);require(new['finite_workflow_extraction_inventory_checked']);equal(new['source_extraction_skips'],expected);equal(new['workflow_sha256'],inventory_source['workflow_sha256']);equal(old_shape(new),old_shape(out));require(new['identity_sha256']!=out['identity_sha256']);equal(new['observation_sha256'],out['observation_sha256']);equal(new['trusted_sha256'],out['trusted_sha256'])
        for old,now in zip(out['source_branch_reviews'],new['source_branch_reviews'],strict=True):require(now['identity_sha256']!=old['identity_sha256'])
        rows+=len(new['source_extraction_skips'])
    base=request(files,action_source,action_source['reports'][0],recommended)
    for kind in ('wrong_flag_type','caller_skip_claim','tampered_workflow_literal'):
        q=copy.deepcopy(base);q['include_extraction_skips']=True
        if kind=='wrong_flag_type':q['include_extraction_skips']='true'
        elif kind=='caller_skip_claim':q['observed']['source_extraction_skips']=expected
        else:
            import hashlib
            q['workflow']['contents']=q['workflow']['contents'].replace('ubuntu-latest','ubuntu-24.04');h=hashlib.sha256(q['workflow']['contents'].encode()).hexdigest();q['workflow']['sha256']=h;q['observed']['workflow_sha256']=h;q['trusted']['workflow_sha256']=h
        raw_invoke(binary,q,False);negative+=1
    equal(rows,22);return dict(revision=REVISION,actual_workflow_inventory_rows=5,source_explicit_skips=2,native_compared_skip_rows=rows,scenarios=len(action_source['reports']),legacy_exact_byte_controls=byte_controls,negative_controls=negative,source_native_differences=0,actual_target_runtime_verified=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--binary',type=Path,required=True);p.add_argument('--old-binary',type=Path);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary,capture(a.root,a.public),capture_actions(a.root,a.public),a.old_binary),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original native workflow extraction inventory comparison failed')

if __name__=='__main__':main()
