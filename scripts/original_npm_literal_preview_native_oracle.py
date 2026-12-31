"""Original source branch literal in-memory preview exact bytes, no artifact grant."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import ROOT,digest
from best_practices_oracle import PI,equal
from compare import REVISION,load,require
from original_full_lifecycle_scope_oracle import capture,validate
from original_npm_source_branch_native_oracle import payload,compare_case,safe
from public_corpus import read_files


def invoke(binary,q,valid=True):
    p=subprocess.run([binary,'inspect-best-practices-original-npm-branch-stage'],input=json.dumps(q).encode(),env={},capture_output=True,timeout=90)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    if p.returncode or p.stderr:raise ValueError(f'native literal preview request rejected: {p.stderr.decode(errors="replace")}')
    return p.stdout


def without_preview(r):
    r=copy.deepcopy(r);r.pop('identity_sha256');r.pop('literal_preview_scope_complete',None)
    for b in r['branches']:
        for k in ('literal_preview_status','literal_manifest_preview','literal_manifest_preview_sha256','literal_manifest_edit_count'):b.pop(k,None)
    return r


def native(root,public,binary,reference,old_binary=None):
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();branches=edits=byte_controls=negative=0;base=None
    for project,source in reference['results'].items():
        files=read_files(public/project,inv[project]['files']);validate(project,source,files['package.json'])
        for case in source['reports']:
            q=payload(project,files,source,recommended,case);default=invoke(binary,q);r0=load(default);compare_case(r0,q,case);require('literal_preview_scope_complete' not in r0);require(all('literal_preview_status' not in b for b in r0['branches']))
            opt=copy.deepcopy(q);opt['include_literal_previews']=False;equal(invoke(binary,opt).hex(),default.hex());byte_controls+=1
            if old_binary is not None:equal(invoke(old_binary,q).hex(),default.hex());byte_controls+=1
            opt['include_literal_previews']=True;r=load(invoke(binary,opt));compare_case(r,opt,case);require(r['literal_preview_scope_complete'] and r['identity_sha256']!=r0['identity_sha256']);equal(without_preview(r),without_preview(r0));previews={x['branch']:x for x in case['previews']}
            for b in r['branches']:
                equal(b['literal_preview_status'],'reviewed_source_literal_preview');require(not b['merge_authorized'] and not b['executable']);text=b['literal_manifest_preview'];expected=json.loads(q['profile']['manifest']);source_preview=previews[b['name']]
                for i in b['member_indices']:
                    p=r['flattened'][i];equal(expected[p['dep_type']][p['name']],p['current_value']);expected[p['dep_type']][p['name']]=p['value']
                equal(json.loads(text),expected);require(text!=q['profile']['manifest']);equal([b['literal_manifest_preview_sha256'],digest(text),b['literal_manifest_edit_count']],[source_preview['manifest_preview_sha256'],source_preview['manifest_preview_sha256'],len(b['member_indices'])]);branches+=1;edits+=len(b['member_indices'])
            if project==PI and case['scenario']=='mixed_ready_pending':base=opt
    equal([branches,edits],[68,153]);require(base is not None)
    for kind in ('missing_metadata','wrong_opt_in','caller_supplied_edit','tampered_manifest'):
        q=copy.deepcopy(base)
        if kind=='missing_metadata':q['source_catalog']['observed']['declarations'].pop(0);r=load(invoke(binary,q));safe(r,q);require(not r['finite_ordinary_source_branch_scope_complete'] and not r['literal_preview_scope_complete']);require(all(b['literal_preview_status']=='held_incomplete_source_membership' and 'literal_manifest_preview' not in b and 'literal_manifest_preview_sha256' not in b for b in r['branches']))
        elif kind=='wrong_opt_in':q['include_literal_previews']='true';invoke(binary,q,False)
        elif kind=='caller_supplied_edit':q['literal_edits']=[{'section':'dependencies','name':'foo','old':'1.0.0','new':'2.0.0'}];invoke(binary,q,False)
        else:
            q['profile']['manifest']+='\n';h=digest(q['profile']['manifest'])
            for section in (q['profile'],q['observed'],q['trusted'],q['source_catalog']['observed'],q['source_catalog']['trusted']):section['basis']['manifest_sha256']=h
            invoke(binary,q,False)
        negative+=1
    return dict(revision=REVISION,source_native_differences=0,manifest_preview_branches=branches,retained_literal_edits=edits,legacy_exact_byte_controls=byte_controls,negative_controls=negative,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);p.add_argument('--old-binary',type=Path);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary,capture(a.root,a.public,a.sources),a.old_binary),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original source literal manifest preview comparison failed')

if __name__=='__main__':main()
