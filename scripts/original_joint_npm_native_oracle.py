"""Compare the verified native raw pin, ordinary branch and literal preview stages against
one exact pinned source capture; retain the independent older raw controls."""
import argparse
import json
import gzip
import hashlib
import tempfile
from pathlib import Path
import subprocess
import sys
from best_practices_composite_oracle import ROOT
from best_practices_oracle import ESLINT, PI
from original_full_raw_pin_native_oracle import native as raw_native, capture_raw
from original_full_lifecycle_scope_oracle import capture
from original_npm_source_branch_native_oracle import native as branch_native
from original_npm_literal_preview_native_oracle import native as preview_native
from original_joint_source_native_oracle import native as source_joint_native
from original_complete_tree_source_oracle import capture as tree_capture, SUPPLIED_SOURCE_SHA
from original_complete_tree_native_oracle import native as tree_native, SOURCE_SHA
from original_complete_tree_candidates_native_oracle import native as tree_candidates
from original_complete_tree_literals_native_oracle import native as tree_literals, SOURCE_SHA as LITERAL_SHA
from original_tree_pin_lifecycle_oracle import actual as tree_pin_lifecycle
from original_eslint_tree_pin_lifecycle_oracle import actual as eslint_pin_lifecycle
from original_eslint_mixed_tree_pin_lifecycle_oracle import actual as mixed_pin_lifecycle
from original_pi_lifecycle_operations import observe as original_pi_operations
from original_eslint_historical_major_native import native as historical_eslint
from original_eslint_historical_tree_range_oracle import actual as historical_local
from original_whole_lifecycle_oracle import actual as whole_lifecycle
from original_pi_node24_local import actual as pi_node24_local
from original_node_index_native import native as node_index_native

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path);p.add_argument("public",type=Path)
    p.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json")
    p.add_argument("--binary",type=Path,required=True)
    p.add_argument("--legacy-node-binary",type=Path,help="optional immutable preceding ordinary candidate for exact normalized-output comparison")
    a=p.parse_args()
    try:
        # The typed local lifecycle child runs in a disposable Git cwd.
        # Resolve the caller's approved executable before changing cwd.
        a.binary=a.binary.resolve(strict=True)
        a.root=a.root.resolve(strict=True)
        a.public=a.public.resolve(strict=True)
        shared=capture(a.root,a.public,a.sources)
        raw=raw_native(a.root,a.public,a.binary,shared,capture_raw(a.root,a.public,a.sources))
        print(json.dumps({"raw_pin":raw},sort_keys=True),flush=True)
        branch=branch_native(a.root,a.public,a.binary,shared)
        print(json.dumps({"ordinary_branch":branch},sort_keys=True),flush=True)
        preview=preview_native(a.root,a.public,a.binary,shared)
        print(json.dumps({"literal_preview":preview},sort_keys=True),flush=True)
        joint=source_joint_native(a.root,a.public,a.binary,shared)
        print(json.dumps({"supplied_source_joint":joint},sort_keys=True),flush=True)
        tree=ROOT/"fixtures/original-complete-tree.reference.json"
        shared_bytes=json.dumps(shared).encode()
        if hashlib.sha256(shared_bytes).hexdigest()!=SUPPLIED_SOURCE_SHA:
            raise ValueError("supplied source digest differs")
        full=tree_capture(a.root,tree,a.public,shared,collect_artifacts=True)
        raw=(json.dumps(full,indent=2)+"\n").encode()
        literal_fixed=gzip.decompress((ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz").read_bytes())
        if raw!=literal_fixed or hashlib.sha256(literal_fixed).hexdigest()!=LITERAL_SHA:
            raise ValueError("full-tree literal source witness differs")
        for project in full["results"].values():
            for scenario in project["branch_witness"]:
                del scenario["source_literal_artifact_witness"]
        observed=(json.dumps(full,indent=2)+"\n").encode()
        fixed=gzip.decompress((ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz").read_bytes())
        if observed!=fixed or hashlib.sha256(fixed).hexdigest()!=SOURCE_SHA:
            raise ValueError("full-tree source witness differs")
        with tempfile.TemporaryDirectory(prefix="renovo-original-prior-") as tmp:
            prior=Path(tmp)/"supplied.json"
            prior.write_bytes(shared_bytes)
            result=tree_native(a.root,tree,a.public,prior,a.binary)
            print(json.dumps({"complete_tree":result},sort_keys=True),flush=True)
            candidates=tree_candidates(a.root,tree,a.public,prior,a.binary)
            print(json.dumps({"complete_tree_candidates":candidates},sort_keys=True),flush=True)
            literals=tree_literals(a.root,tree,a.public,prior,a.binary)
            print(json.dumps({"complete_tree_literals":literals},sort_keys=True),flush=True)
            operation=tree_pin_lifecycle(a.root,tree,a.public,prior,a.binary,
                observe=lambda repo,approved,exact,target_tree:original_pi_operations(
                    a.binary.resolve(),repo,approved,exact,target_tree))
            print(json.dumps({"original_tree_pin_lifecycle":operation},sort_keys=True),flush=True)
            node24=pi_node24_local(a.root,tree,a.public,prior,a.binary)
            print(json.dumps({"original_pi_node24_local_lifecycle":node24},sort_keys=True),flush=True)
            if a.legacy_node_binary is not None:
                node_index=node_index_native(a.root,tree,a.public,prior,a.binary,a.legacy_node_binary.resolve(strict=True))
                print(json.dumps({"original_node_index_raw_parity":node_index},sort_keys=True),flush=True)
            eslint_operation=eslint_pin_lifecycle(a.root,tree,a.public,prior,
                ROOT/"tests/support/original_yarn_pin_dedupe.reference.json",a.binary)
            print(json.dumps({"original_eslint_tree_pin_lifecycle":eslint_operation},sort_keys=True),flush=True)
            mixed_operation=mixed_pin_lifecycle(a.root,tree,a.public,prior,
                ROOT/"tests/support/original_yarn_pin_dedupe.reference.json",
                ROOT/"fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json",a.binary)
            print(json.dumps({"original_eslint_mixed_tree_pin_lifecycle":mixed_operation},sort_keys=True),flush=True)
            historical=historical_eslint(a.root,tree,a.public,prior,a.binary)
            print(json.dumps({"historical_original_eslint_major":historical},sort_keys=True),flush=True)
            historical_operation=historical_local(a.root,tree,a.public,prior,
                ROOT/"fixtures/original-complete-tree-source/historical-eslint-compare-versions-archives.reference.json",
                a.binary)
            print(json.dumps({"historical_original_eslint_local_lifecycle":historical_operation},sort_keys=True),flush=True)
            whole=[whole_lifecycle(a.root,tree,a.public,prior,
                ROOT/"tests/support/original_yarn_pin_dedupe.reference.json",
                ROOT/"fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json",
                project,a.binary) for project in (ESLINT,PI)]
            print(json.dumps({"original_whole_source_lifecycle_rosters":whole},sort_keys=True),flush=True)
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("joint original npm source/native comparison failed")
if __name__=="__main__":main()
