"""Freeze deduplicated exact source inputs and independent source expectations.

No Renovate/GitHub/registry/native execution. The same previously verified raw
source fixtures, actual branch/literal witness and original pin graph expected
receipts provide a self-contained ordinary Cargo integration test input set.
Shared profile/config/rules/catalog/tree bytes are stored once rather than six
large repeated request snapshots; no runtime decompression dependency.
"""
import argparse
import copy
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import read_prior, TREE_SHA
from original_complete_tree_candidates_native_oracle import ROOT, CATALOG_SHA, fixture, payload, expected_drops
from original_complete_tree_literals_native_oracle import SOURCE_SHA
from original_eslint_historical_major_native import SOURCE_SHA as HISTORICAL_SHA
from original_tree_pin_lifecycle_oracle import expected as pi_expected, payload_for as pi_payload, expected_tree as pi_tree
from original_eslint_tree_pin_lifecycle_oracle import expected as eslint_expected, payload_for as eslint_payload, expected_tree as eslint_tree


def canonical_hash(value):
    return hashlib.sha256(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def fields(row,keys):return {k:row[k]for k in keys}


def expected_case(source):
    flat_keys=list(source['flattened'][0]);member_keys=list(source['branches'][0]['members'][0]);branch_keys=[k for k in source['branches'][0]if k!='members'];literal_keys=list(source['source_literal_artifact_witness'][0]);
    occurrence_keys=('manager','file','ordinal','name','source_current','source_skip_reason')
    update_keys=('type','bucket','release','value','digest','pending','pending_versions','lockfile_update','source_is_bump','new_name')
    observed=[]
    for row in source['observed']:
        r=dict(row);r['source_skip_reason']=r.pop('skip_reason');expected=fields(r,occurrence_keys);expected['proposals']=[fields(p,update_keys)for p in row['updates']];observed.append(expected)
    return dict(flat_keys=flat_keys,member_keys=member_keys,branch_keys=branch_keys,literal_keys=literal_keys,occurrence_keys=occurrence_keys,update_keys=update_keys,
                flattened_sha256=canonical_hash(source['flattened']),branches_sha256=canonical_hash(source['branches']),occurrences_sha256=canonical_hash(observed),drops_sha256=canonical_hash(expected_drops(source['flattened'],source['branches'])),literals_sha256=canonical_hash(source['source_literal_artifact_witness']),
                flattened=len(source['flattened']),branches=len(source['branches']),members=sum(len(b['members'])for b in source['branches']),responses=source['common_response_count'],all_literal_sequences_complete=all(b['source_literal_sequence_complete']for b in source['source_literal_artifact_witness']))


def expected_extraction(source):
    inventory_keys=list(source['inventory'][0]);match_keys=list(source['matched'][0]);file_keys=('manager','path','dependency_count','lock_files')
    return dict(inventory_keys=inventory_keys,match_keys=match_keys,file_keys=file_keys,
                inventory_sha256=canonical_hash(source['inventory']),matches_sha256=canonical_hash(source['matched']),package_files_sha256=canonical_hash([fields(r,file_keys)for r in source['files']]),
                declarations=source['metrics']['declarations'],lookup_eligible=source['metrics']['lookup_eligible'],skip_count=sum(source['metrics']['source_extraction_skips'].values()))


def freeze(root,tree,public,prior_path,dedupe):
    prior=read_prior(prior_path);tree_bytes=tree.read_bytes();equal(hashlib.sha256(tree_bytes).hexdigest(),TREE_SHA)
    recommended=(root/'lib/data/monorepo.json').read_text();catalog=fixture('catalogs.reference.json',CATALOG_SHA);source=fixture('literal-artifacts.reference.json',SOURCE_SHA)
    historical_raw=gzip.decompress((ROOT/'fixtures/original-complete-tree-source/historical-eslint-compare-versions.reference.json.gz').read_bytes());equal(hashlib.sha256(historical_raw).hexdigest(),HISTORICAL_SHA);historical=load(historical_raw)
    projects={}
    for project,(_,rows,files) in checked(tree,public).items():
        profile_source=source['results'][project];cases=catalog['results'][project];expected={r['scenario']:r for r in profile_source['branch_witness']}
        additional=[historical['catalog']]if project==ESLINT else []
        if additional:expected[historical['scenario']]=historical['source_report']
        raw_cases=[];profile=None;workflow=None;trusted=None
        for case in cases['cases']+additional:
            q=payload(project,files,tree_bytes.decode(),prior,recommended,case,cases['now']);extraction=q['extraction'];current_profile=copy.deepcopy(extraction['profile']);equal(current_profile.pop('recommended_groups'),recommended)
            if profile is None:profile=current_profile;workflow=extraction['workflow'];trusted=q['trusted']
            else:equal([profile,workflow,trusted],[current_profile,extraction['workflow'],q['trusted']])
            raw_cases.append(dict(name=case['name'],observed=q['observed'],expected=expected_case(expected[case['name']])))
        if project==PI:
            q=pi_payload(files,root,tree,prior,'common_currents');receipt,changes=pi_expected(files,q);target_tree=pi_tree(rows,changes)
        else:
            q=eslint_payload(files,root,tree,prior,'common_currents');receipt,changes=eslint_expected(files,q,dedupe);target_tree=eslint_tree(rows,changes)
        projects[project]=dict(profile=profile,workflow=workflow,trusted=trusted,expected_extraction=expected_extraction(profile_source),cases=raw_cases,expected_pin_receipt=receipt,expected_pin_target_tree=target_tree)
    return dict(schema=1,revision=REVISION,tree_fixture_sha256=TREE_SHA,source_literal_witness_sha256=SOURCE_SHA,historical_source_witness_sha256=HISTORICAL_SHA,tree_fixture=tree_bytes.decode(),recommended_groups=recommended,projects=projects)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('reference-root','tree-json','public-root','supplied-source-json','dedupe-reference','output'):p.add_argument('--'+arg,required=True,type=Path)
    a=p.parse_args();value=freeze(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.dedupe_reference);raw=(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(',',':'))+'\n').encode();a.output.write_bytes(raw);print(json.dumps(dict(bytes=len(raw),sha256=hashlib.sha256(raw).hexdigest(),cases=sum(len(p['cases'])for p in value['projects'].values())),indent=2))


if __name__=='__main__':main()
