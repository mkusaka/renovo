"""Bind one observed public checkout v1 commit to the ordinary original source branch.

The other response rows and their time model remain the fixed synthetic
current-only catalog. This is not a real artifact/registry or publication grant.
"""
import argparse
import copy
import gzip
import hashlib
import json
from pathlib import Path

from compare import load, require
from original_complete_tree_source_oracle import capture, inputs, read_prior
from original_complete_tree_candidates_native_oracle import CATALOG_SHA, fixture, payload, compare
from original_complete_tree_literals_native_oracle import SOURCE_SHA, invoke, compare_literal

ROOT=Path(__file__).resolve().parents[1]
PROJECT='eslint-plugin-with-tsc-error'
OLD='4872ff9c7d0242e5bcaff23042860de7b90a9c5f'
OBSERVATION_SHA='80cfff7c59ab9f9a03d940947631d058b757d77ef3f5ee6b7593772f3241d7a8'
BRANCH='renovate/pin-dependencies'
WORKFLOW='.github/workflows/build.yml'


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def observed():
    raw=(ROOT/'fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json').read_bytes()
    require(digest(raw)==OBSERVATION_SHA)
    row=load(raw)
    require(row['repository']=='actions/checkout' and row['git_ref']=='v1'
            and row['resolved_commit']==row['exact_commit_readback']
            and row['source_read_only'] and not any(row[k] for k in
                ('archive_verified','runtime_verified','publication_authorized')))
    return row['resolved_commit']


def expected(actual_digest):
    fixed=gzip.decompress((ROOT/'fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz').read_bytes())
    require(digest(fixed)==SOURCE_SHA and fixed.count(OLD.encode())==5)
    # These five known occurrences are the observed update, flattened
    # member, retained member, literal step digest, and changed workflow.
    result=load(fixed.replace(OLD.encode(),actual_digest.encode()))
    case=result['results'][PROJECT]['branch_witness'][0]
    require(case['scenario']=='common_currents')
    branch=next(x for x in case['branches'] if x['name']==BRANCH)
    selected=[m for m in branch['members'] if m['manager']=='github-actions']
    require(len(selected)==1 and selected[0]['name']=='actions/checkout'
            and selected[0]['type']=='pinDigest' and selected[0]['digest']==actual_digest)
    literal=next(x for x in case['source_literal_artifact_witness'] if x['branch']==BRANCH)
    workflow=next(f for f in literal['changed_files'] if f['path']==WORKFLOW)
    original_after=workflow['after_sha256']
    workflow['after_sha256']=digest(workflow['contents'].encode())
    require(workflow['after_sha256']!=original_after
            and f'uses: actions/checkout@{actual_digest} # v1\n' in workflow['contents'])
    step=next(s for s in literal['steps'] if s['file']==WORKFLOW)
    require(step['new_digest']==actual_digest and step['after_sha256']==original_after)
    step['after_sha256']=workflow['after_sha256']
    return result,case,workflow['after_sha256']


def actual(root,tree,public,prior_path,binary):
    checkout=observed()
    wanted,case,workflow_sha=expected(checkout)
    prior=read_prior(prior_path)
    source=capture(root,tree,public,prior,collect_artifacts=True,checkout_v1_digest=checkout)
    require(source==wanted)
    catalog=fixture('catalogs.reference.json',CATALOG_SHA)['results'][PROJECT]
    row=copy.deepcopy(next(c for c in catalog['cases'] if c['name']=='common_currents'))
    response=next(r for r in row['responses'] if r['key']=='github-tags|actions/checkout')
    release,=response['response']['releases']
    require(release['version']=='v1' and release['newDigest']==OLD)
    release['newDigest']=checkout
    row['response_catalogs_sha256']=digest(json.dumps(row['responses'],ensure_ascii=False,sort_keys=True,separators=(',',':')).encode())
    _,_,files=inputs(tree,public)[PROJECT]
    request=payload(PROJECT,files,tree.read_text(),prior,(root/'lib/data/monorepo.json').read_text(),row,catalog['now'])
    require(request['observed']['origin']=='synthetic_finite')
    native=invoke(binary,request)
    compare(native['candidates'],request,case)
    totals=compare_literal(native,case)
    return dict(observed_checkout=checkout,observed_tag='v1',
                synthetic_remaining_catalog=True,source_branch=BRANCH,
                full_source_literal_witness_sha256=digest((json.dumps(source,indent=2)+'\n').encode()),
                candidate_workflow_sha256=workflow_sha,source_native_differences=0,
                literal_counts=dict(totals),archive_verified=False,runtime_verified=False,
                publication_authorized=False)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json','binary'):
        p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args()
    print(json.dumps(actual(a.reference_root.resolve(),a.tree_json.resolve(),a.public_root.resolve(),
                            a.supplied_source_json.resolve(),a.binary.resolve()),indent=2))


if __name__=='__main__':
    main()
