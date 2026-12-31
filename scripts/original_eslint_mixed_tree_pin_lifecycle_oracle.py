"""Exact original ESLint mixed current pins and observed checkout identity.
Only fixed fixture data, an inert complete local Git tree and native typed
component; no source/workflow execution, install or external service.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import tempfile

from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import CATALOG_SHA, fixture, payload
from original_complete_tree_source_oracle import read_prior
from original_complete_tree_full_fixture import checked, git, materialize
from original_complete_tree_literals_native_oracle import SOURCE_SHA
from original_tree_pin_lifecycle_oracle import sha, digest_fields, compact_hash, invoke, refs, root_state, roster
from original_eslint_tree_pin_lifecycle_oracle import (
    SOURCE_BASE, SOURCE_TREE, LOCAL_BASE, DEDUPE_SHA, DEDUPE_TOOL, EXAMPLE_MANIFEST_SHA,
    EXAMPLE_LOCK_SHA, expected_tree,
)

BRANCH="renovate/pin-dependencies"
ACTION="actions/checkout"
ACTION_REF="v1"
ACTION_INDEX=2
ACTION_COMMIT="50fbc622fc4ef5163becd7fab6573eac35f8462e"
SYNTHETIC_COMMIT="4872ff9c7d0242e5bcaff23042860de7b90a9c5f"
OBSERVATION_SHA="80cfff7c59ab9f9a03d940947631d058b757d77ef3f5ee6b7593772f3241d7a8"
WORKFLOW=".github/workflows/build.yml"
OLD_WORKFLOW_SHA="6f5922ffb867a6a64af2e87830afeddf225c81dd559e68a8453d78c1e3d89105"
WORKFLOW_SHA="c74977821d1628084623e60415bf771bd3cb8b7ec78b1ed6b0d863831f38d640"
MANIFEST_SHA="bef14af777ed07f868227ad14ea5d776a9590d8499b248fe9163926e4cf3c131"
LOCK_SHA="6674db7cdf7fcc4624a3ac36eaeea7d0130bc56ed2f4d514a3fb31049aca2ee6"
GRAPH_SHA="4ca87168f30cf19061e733a54ed2d54d663428add4a5f42ad527fbbd3e44e1de"
TARGET_TREE="a25bf1da7e31688024684ee5331b2dfb7d2260ff"
SELECTED=[
    ("@typescript-eslint/eslint-plugin","^4.25.0","4.25.0"),
    ("@typescript-eslint/parser","^4.25.0","4.25.0"),
    ("eslint","^7.27.0","7.27.0"),
    ("eslint-config-prettier","^8.3.0","8.3.0"),
    ("eslint-plugin-prettier","^3.4.0","3.4.0"),
    ("husky","^6.0.0","6.0.0"),
    ("lint-staged","^11.0.0","11.0.0"),
    ("prettier","^2.3.0","2.3.0"),
    ("typescript","^4.2.4","4.2.4"),
]


def payload_for(files,root,tree,prior,case_name="common_currents",observed=True):
    catalogs=fixture("catalogs.reference.json",CATALOG_SHA)["results"][ESLINT]
    case=copy.deepcopy(next(c for c in catalogs["cases"] if c["name"]==case_name))
    if observed:
        response=next(r for r in case["responses"] if r["key"]=="github-tags|actions/checkout")
        release,=response["response"]["releases"]
        equal([release["version"],release["newDigest"]],[ACTION_REF,SYNTHETIC_COMMIT])
        release["newDigest"]=ACTION_COMMIT
        case["response_catalogs_sha256"]=hashlib.sha256(json.dumps(
            case["responses"],ensure_ascii=False,sort_keys=True,separators=(",",":")).encode()).hexdigest()
    q=payload(ESLINT,files,tree.read_text(),prior,(root/"lib/data/monorepo.json").read_text(),case,catalogs["now"])
    bases=[q["extraction"]["profile"]["basis"],q["observed"]["basis"],q["trusted"]["policy"]["basis"]]
    if q["extraction"]["workflow"] is not None:
        bases.append(q["extraction"]["workflow"]["basis"])
    for basis in bases:
        basis["base"]=SOURCE_BASE
    return dict(schema=1,candidate_request=q,local_base=LOCAL_BASE,source_tree=SOURCE_TREE)


def expected(files,request,dedupe_path,observation_path):
    raw=observation_path.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),OBSERVATION_SHA)
    observation=load(raw)
    equal([observation["repository"],observation["git_ref"],observation["resolved_commit"],
           observation["exact_commit_readback"]],[ACTION,ACTION_REF,ACTION_COMMIT,ACTION_COMMIT])
    require(observation["source_read_only"] and not any(observation[k] for k in
            ("archive_verified","runtime_verified","publication_authorized")))
    raw=dedupe_path.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DEDUPE_SHA)
    dedupe=load(raw);equal(dedupe["tool"],DEDUPE_TOOL)
    row,=[r for r in dedupe["results"] if r["branch"]==BRANCH and r["manifest_sha256"]==MANIFEST_SHA]
    equal([row["pin_lock_sha256"],row["standalone_lock_sha256"]],[LOCK_SHA,LOCK_SHA])
    require(row["repeat_same"] and not row["changed"] and row["standalone_only"]
            and not row["source_post_update_complete"] and not row["remote_authorized"])
    source=fixture("literal-artifacts.reference.json",SOURCE_SHA)["results"][ESLINT]
    current=next(c for c in source["branch_witness"] if c["scenario"]=="common_currents")
    branch=next(b for b in current["branches"] if b["name"]==BRANCH)
    action=branch["members"][ACTION_INDEX]
    equal([action["manager"],action["name"],action["type"],action["current_value"],action["digest"]],
          ["github-actions",ACTION,"pinDigest",ACTION_REF,SYNTHETIC_COMMIT])
    equal([(m["name"],m["current_value"],m["value"]) for m in branch["members"] if m["manager"]=="npm"],SELECTED)
    literal=next(b for b in current["source_literal_artifact_witness"] if b["branch"]==BRANCH)
    workflow,manifest=literal["changed_files"]
    equal([workflow["path"],manifest["path"]],[WORKFLOW,"package.json"])
    before_manifest=files["package.json"];after_manifest=manifest["contents"]
    equal([sha(before_manifest),sha(after_manifest)],[manifest["before_sha256"],MANIFEST_SHA])
    before_workflow=files[WORKFLOW]
    equal([sha(before_workflow),workflow["before_sha256"]],[OLD_WORKFLOW_SHA,OLD_WORKFLOW_SHA])
    require(workflow["contents"].count(SYNTHETIC_COMMIT)==1)
    after_workflow=workflow["contents"].replace(SYNTHETIC_COMMIT,ACTION_COMMIT)
    equal(sha(after_workflow),WORKFLOW_SHA)
    before_lock=files["yarn.lock"];after_lock=before_lock
    for name,raw,target in SELECTED:
        # The fixed original mixed root descriptors are all standalone
        # headers. Scoped package keys are quoted; unscoped keys are not.
        quote='"' if name.startswith("@") else ""
        old=quote+name+"@"+raw+quote+":"
        new=quote+name+"@"+target+quote+":"
        lines=after_lock.splitlines(keepends=True)
        headers=[i for i,line in enumerate(lines) if line.rstrip("\n")==old]
        require(len(headers)==1)
        index=headers[0];require(lines[index].endswith("\n"))
        lines[index]=new+"\n"
        after_lock="".join(lines)
    equal(sha(after_lock),LOCK_SHA)
    config=files["renovate.json5"]
    equal(sha(files["examples/package.json"]),EXAMPLE_MANIFEST_SHA)
    equal(sha(files["examples/yarn.lock"]),EXAMPLE_LOCK_SHA)
    graph_sha=digest_fields(["renovo-original-node-pins-v1","yarn.lock",config,before_manifest,before_lock,
                             after_manifest,after_lock,*[x for member in sorted(SELECTED) for x in member]])
    equal(graph_sha,GRAPH_SHA)
    q=request["candidate_request"];observed=copy.deepcopy(q["observed"]);trusted=copy.deepcopy(q["trusted"])
    observed["responses"].sort(key=lambda r:(r["key"]["datasource"],r["key"]["package_name"]))
    trusted["policy"]["allowed_options"].sort()
    response_sha=compact_hash(observed);trusted_sha=compact_hash(trusted)
    fields=["renovo-original-eslint-mixed-locked-pins-observed-action-v1",SOURCE_BASE,SOURCE_TREE,LOCAL_BASE,
            BRANCH,response_sha,trusted_sha,graph_sha,sha(config),EXAMPLE_MANIFEST_SHA,EXAMPLE_LOCK_SHA,
            sha(before_manifest),sha(before_lock),MANIFEST_SHA,LOCK_SHA,WORKFLOW,OLD_WORKFLOW_SHA,WORKFLOW_SHA,
            str(ACTION_INDEX),ACTION,ACTION_REF,ACTION_COMMIT,OBSERVATION_SHA,"observed-commit-readback-only",
            "action-archive-runtime-not-verified",DEDUPE_TOOL,DEDUPE_SHA,"standalone-observed-noop-only",
            "original-post-update-not-executed",*[item for member in SELECTED for item in member]]
    return dict(schema=1,source_base=SOURCE_BASE,source_tree=SOURCE_TREE,local_base=LOCAL_BASE,source_branch=BRANCH,
                source_observation_sha256=response_sha,source_trusted_sha256=trusted_sha,graph_projection_sha256=graph_sha,
                config_sha256=sha(config),examples_manifest_sha256=EXAMPLE_MANIFEST_SHA,
                examples_lock_sha256=EXAMPLE_LOCK_SHA,original_manifest_sha256=sha(before_manifest),
                original_lock_sha256=sha(before_lock),candidate_manifest_sha256=MANIFEST_SHA,candidate_lock_sha256=LOCK_SHA,
                workflow_path=WORKFLOW,original_workflow_sha256=OLD_WORKFLOW_SHA,candidate_workflow_sha256=WORKFLOW_SHA,
                action_position=ACTION_INDEX,action_name=ACTION,action_ref=ACTION_REF,action_commit=ACTION_COMMIT,
                action_observation_sha256=OBSERVATION_SHA,action_commit_readback_observed=True,
                action_archive_verified=False,action_runtime_verified=False,standalone_dedupe_tool=DEDUPE_TOOL,
                standalone_dedupe_reference_sha256=DEDUPE_SHA,standalone_dedupe_noop_observed=True,
                post_update_worker_executed=False,examples_preserved_by_exact_tree=True,selected=SELECTED,pins=9,
                repeat_pins=0,review_sha256=digest_fields(fields),exact_current_locked_graph_pins=True,
                actual_registry_verified=False,whole_artifact_complete=False,remote_stage=False), {
                "package.json":after_manifest,"yarn.lock":after_lock,WORKFLOW:after_workflow}


def actual(root,tree,public,supplied,dedupe,observation,binary):
    source,rows,files=checked(tree,public)[ESLINT]
    prior=read_prior(supplied)
    q=payload_for(files,root,tree,prior)
    wanted,pair=expected(files,q,dedupe,observation)
    review=wanted["review_sha256"]
    equal(expected_tree(rows,pair),TARGET_TREE)
    if binary is None:
        return dict(expected_review_sha256=review,expected_tree=TARGET_TREE,
                    graph_projection_sha256=GRAPH_SHA,source_only=True,native_executed=False)
    suffix="original-eslint-mixed-tree-pins"
    with tempfile.TemporaryDirectory(prefix="renovo-original-eslint-mixed-") as directory:
        repo=Path(directory)
        info=materialize(repo,source,rows,files)
        equal(info["local_base"],LOCAL_BASE);equal(info["exact_tree"],SOURCE_TREE)
        git(repo,"read-tree",LOCAL_BASE)
        initial=root_state(repo);equal(initial[:2],[LOCAL_BASE,SOURCE_TREE]);equal(initial[-1],[])
        source_roster=roster(repo,LOCAL_BASE)
        approved=invoke(binary,repo,"verify-"+suffix,q);equal(approved,wanted)
        exact=invoke(binary,repo,"branch-"+suffix,q,review)
        local=exact["local"];commit=local["commit"]
        target=git(repo,"rev-parse",commit+"^{tree}").decode().strip();equal(target,TARGET_TREE)
        equal(git(repo,"show","--no-patch","--format=%P",commit).decode().strip(),LOCAL_BASE)
        actual_roster=roster(repo,commit)
        equal(sorted(actual_roster),sorted(source_roster))
        equal(sorted(k for k in actual_roster if actual_roster[k]!=source_roster[k]),sorted(pair))
        for path,content in pair.items():
            equal(git(repo,"show",commit+":"+path).decode(),content)
        for path in ("examples/package.json","examples/yarn.lock","renovate.json5"):
            equal(git(repo,"show",commit+":"+path).decode(),files[path])
        stage=dict(source_branch=BRANCH,files=3,local_base=LOCAL_BASE,tree=target,commit=commit,
                   review_sha256=review,reviewed_only=True,post_update_worker_executed=False,
                   action_runtime_verified=False,remote_stage=False,whole_artifact_complete=False)
        equal(invoke(binary,repo,"stage-check-"+suffix,q,review,target,commit),stage)
        retry=invoke(binary,repo,"branch-"+suffix,q,review)
        equal(retry["local"],dict(branch=local["branch"],commit=commit,created=False))
        equal(root_state(repo),initial);live=refs(repo)
        old=payload_for(files,root,tree,prior,observed=False)
        invoke(binary,repo,"verify-"+suffix,old,valid=False);equal(refs(repo),live)
        invoke(binary,repo,"branch-"+suffix,q,"0"*64,valid=False);equal(refs(repo),live)
        wrong=copy.deepcopy(q);wrong["local_base"]=SOURCE_BASE
        invoke(binary,repo,"verify-"+suffix,wrong,valid=False);equal(refs(repo),live)
        # Existing two-file typed receipt cannot review this exact three-file branch.
        invoke(binary,repo,"stage-check-original-eslint-tree-pins",q,review,target,commit,valid=False)
        retired=invoke(binary,repo,"withdraw-"+suffix,q,review,target,commit)
        equal([retired["withdrawn"],retired["restored"],retired["commit"]],[True,False,commit])
        withdrawn=refs(repo)
        recovery="refs/renovo/recovery/"+LOCAL_BASE+"/"+target
        require(any(r.startswith(recovery+" ") for r in withdrawn))
        invoke(binary,repo,"stage-check-"+suffix,q,review,target,commit,valid=False)
        invoke(binary,repo,"branch-"+suffix,q,review,valid=False);equal(refs(repo),withdrawn)
        restored=invoke(binary,repo,"restore-"+suffix,q,review,target,commit)
        equal([restored["withdrawn"],restored["restored"],restored["commit"]],[False,True,commit]);equal(refs(repo),live)
        equal(invoke(binary,repo,"stage-check-"+suffix,q,review,target,commit),stage)
        equal(root_state(repo),initial)
        return dict(revision=REVISION,source_base=SOURCE_BASE,original_tree=SOURCE_TREE,local_base=LOCAL_BASE,
                    source_branch=BRANCH,verified_pins=9,observed_action_commit=ACTION_COMMIT,repeat_pins=0,
                    changed_paths=sorted(pair),unchanged_paths=17,source_manifest_sha256=MANIFEST_SHA,
                    reviewed_lock_sha256=LOCK_SHA,workflow_sha256=WORKFLOW_SHA,graph_projection_sha256=GRAPH_SHA,
                    review_sha256=review,local_candidate_tree=target,create=1,idempotent_retry=1,
                    withdraw_restore=1,stage_checks=2,ordinary_hold_controls=6,head_index_unchanged=True,
                    ignored_examples_unchanged=True,standalone_dedupe_noop_observed=True,post_update_worker_executed=False,
                    action_runtime_verified=False,action_archive_verified=False,actual_registry_verified=False,
                    whole_artifact_complete=False,remote_stage=False)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root","tree-json","public-root","supplied-source-json","dedupe-reference","observation-reference"):
        parser.add_argument("--"+name,required=True,type=Path)
    parser.add_argument("--binary",type=Path,help="omit for independent source-only expectation")
    args=parser.parse_args()
    print(json.dumps(actual(args.reference_root,args.tree_json,args.public_root,args.supplied_source_json,
        args.dedupe_reference,args.observation_reference,None if args.binary is None else args.binary.resolve()),indent=2))


if __name__=="__main__":
    main()
