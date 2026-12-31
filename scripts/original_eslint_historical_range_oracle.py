"""Independent expected historical source→archive graph component receipt.

Draft comparator for the unregistered readonly native component. The
expectation can be replayed offline without a native binary or any fetch.
The future native command must be registered and verified separately.
"""
import argparse
import copy
import json
from pathlib import Path
from best_practices_oracle import ESLINT, equal
from compare import load, require
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import read_prior
from original_complete_tree_candidates_native_oracle import payload
from original_eslint_historical_major_source import source_case
from original_eslint_historical_archive_reference import verify_captured, CAPTURE_SHA
from original_tree_pin_lifecycle_oracle import compact_hash, digest_fields, sha, invoke
from public_history_npm import MAJORS
from public_yarn_graph import proposal, EXPECTED

GRAPH='8c86557cc7584f05ad7e439c14809a60aa6043d074296044c266d6c3e6a6ee79'
COMPONENT='746daaf7e5a6336662808ac003b2ce4226397541fc50ef4a31fe5aa60e94938f'


def expected(root,tree,public,prior,archive):
    source,_,files=checked(tree,public)[ESLINT]
    now,case=source_case();q=payload(ESLINT,files,tree.read_text(),read_prior(prior),(root/'lib/data/monorepo.json').read_text(),case,now)
    for basis in (q['extraction']['profile']['basis'],q['observed']['basis'],q['trusted']['policy']['basis']):basis['base']=source['commit']
    obs=copy.deepcopy(q['observed']);trusted=copy.deepcopy(q['trusted']);obs['responses'].sort(key=lambda r:(r['key']['datasource'],r['key']['package_name']));trusted['policy']['allowed_options'].sort()
    observation=compact_hash(obs);policy=compact_hash(trusted)
    historical=next(x for x in MAJORS if x[0]==35);m,l=proposal(files,historical)
    frozen=verify_captured(tree,public,archive);old,new=frozen['archives']
    fields=['renovo-original-eslint-historical-range-leaf-v1',source['commit'],source['tree'],historical[1],'renovate/compare-versions-6.x','compare-versions','^3.6.0','^6.1.0',files['renovate.json5'],files['package.json'],files['yarn.lock'],m,l,CAPTURE_SHA,old['archive_sha256'],new['archive_sha256']]
    graph=digest_fields(fields);equal(graph,GRAPH)
    receipt=dict(schema=1,source_base=source['commit'],source_tree=source['tree'],historical_pr=historical[0],historical_head=historical[1],source_branch='renovate/compare-versions-6.x',package='compare-versions',old_value='^3.6.0',new_value='^6.1.0',source_observation_sha256=observation,source_trusted_sha256=policy,config_sha256=sha(files['renovate.json5']),examples_manifest_sha256=sha(files['examples/package.json']),examples_lock_sha256=sha(files['examples/yarn.lock']),original_manifest_sha256=sha(files['package.json']),original_lock_sha256=sha(files['yarn.lock']),candidate_manifest_sha256=sha(m),candidate_lock_sha256=sha(l),graph_projection_sha256=graph,archive_reference_sha256=CAPTURE_SHA,old_archive_sha256=old['archive_sha256'],new_archive_sha256=new['archive_sha256'],graph={k:v for k,v in EXPECTED.items()if k!='schema'},source_automerge=False,source_platform_automerge=True,source_automerge_type='pr',archive_sri_verified=True,source_timestamp_latest_synthetic=True,actual_release_timestamp_latest_verified=False,source_post_update_complete=False,runtime_verified=False,whole_artifact_complete=False,executable=False,remote_stage=False)
    receipt['component_sha256']=digest_fields(['renovo-original-eslint-historical-range-source-graph-v1',*[receipt[k]for k in ('source_base','source_tree','historical_head','source_branch','package','old_value','new_value','source_observation_sha256','source_trusted_sha256','config_sha256','examples_manifest_sha256','examples_lock_sha256','original_manifest_sha256','original_lock_sha256','candidate_manifest_sha256','candidate_lock_sha256','graph_projection_sha256','archive_reference_sha256','old_archive_sha256','new_archive_sha256')],'source-timestamp-latest-synthetic','source-post-update-not-executed','source-merge-false-platform-true-pr'])
    equal(receipt['component_sha256'],COMPONENT)
    return dict(schema=1,candidate_request=q,archive_reference=archive.read_text()),receipt


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('reference-root','tree-json','public-root','supplied-source-json','archive-reference'):p.add_argument('--'+arg,required=True,type=Path)
    p.add_argument('--binary',type=Path)
    a=p.parse_args();q,want=expected(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.archive_reference)
    if a.binary is not None:
        binary=a.binary.resolve();actual=invoke(binary,Path.cwd(),'verify-original-eslint-historical-range',q);equal(actual,want)
        # Normal source/worker evidence holds; no branch or runtime is used.
        missing=copy.deepcopy(q);missing['archive_reference']='';invoke(binary,Path.cwd(),'verify-original-eslint-historical-range',missing,valid=False)
        print(json.dumps(dict(component_sha256=COMPONENT,source_graph_differences=0,missing_archive_held=True,artifact_complete=False),indent=2))
    else:
        print(json.dumps(dict(component_sha256=COMPONENT,graph_projection_sha256=GRAPH,source_only_expected=True,artifact_complete=False),indent=2))


if __name__=='__main__':main()
