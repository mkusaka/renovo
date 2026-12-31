"""Native differential against separate pinned historical ordinary source case."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import read_prior
from original_complete_tree_candidates_native_oracle import ROOT, payload, compare
from original_complete_tree_literals_native_oracle import invoke, compare_literal

SOURCE_SHA = 'c933b53986a39e3e7d356aea8fa77796528bac1c40fcc5c5097e218acf92ad53'


def native(root,tree,public,prior_path,binary):
    source = ROOT/'fixtures/original-complete-tree-source/historical-eslint-compare-versions.reference.json.gz'
    raw = gzip.decompress(source.read_bytes());equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA)
    witness=load(raw);equal(witness['revision'],REVISION)
    require(witness['synthetic_timestamp_and_latest'] and not witness['actual_registry_verified'] and not witness['artifact_complete'])
    _,_,files=checked(tree,public)[ESLINT]
    request=payload(ESLINT,files,tree.read_text(),read_prior(prior_path),(root/'lib/data/monorepo.json').read_text(),witness['catalog'],witness['source_report']['now'])
    actual=invoke(binary,request)
    candidates=compare(actual['candidates'],request,witness['source_report'])
    literals=compare_literal(actual,witness['source_report'])
    equal(candidates,dict(flattened=14,branches=4,members=14,first_drops=0,pending_drops=0,equal_occurrences=0))
    equal(dict(literals),dict(branches=4,steps=14,changed_files=4,source_literal_complete=4,changed=13,held_lock_worker_not_invoked=1))
    return dict(revision=REVISION,source_witness_sha256=SOURCE_SHA,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),candidate=candidates,literal=dict(literals),source_native_differences=0,actual_registry_verified=False,artifact_complete=False)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json','binary'):
        p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args();print(json.dumps(native(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.binary.resolve()),indent=2))


if __name__=='__main__':main()
