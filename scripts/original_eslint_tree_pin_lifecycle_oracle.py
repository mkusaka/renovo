"""Exact original ESLint definitelyTyped pin component on an inert complete Git tree.

Separate fixed standalone post-update no-op evidence is bound, not the
unversioned actual upstream package worker or install. No original checkout,
package installation, release fetch, source script or remote write.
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
from original_complete_tree_full_fixture import checked, git, materialize, object_id
from original_complete_tree_literals_native_oracle import SOURCE_SHA
from original_tree_pin_lifecycle_oracle import sha, digest_fields, compact_hash, invoke, refs, root_state, roster

SOURCE_BASE = "8b38fd0dee9bfccf23cf63b02d4911f1bf218955"
SOURCE_TREE = "b471052086b802c7adeaeaf07ca51b741f07427f"
LOCAL_BASE = "70283b74d66f9d9255af58ba76c19005acaed634"
BRANCH = "renovate/definitelytyped"
SELECTED = [("@types/eslint","^7.2.11","7.2.11"),("@types/estree","^0.0.47","0.0.47")]
MANIFEST_SHA="697fcc5a5cab5cc047e4c7852790f07a79743a3410fd0859677cad1d2976771a"
LOCK_SHA="96ee28537db07b0609ce6cd33cd8583d63dbefa9ce78205a913d92125b21187b"
GRAPH_SHA="9b0caa736e7de41a7c846652aaba2d15aeb4d8d6ebc670ec8fb00953f3e51bdb"
DEDUPE_SHA="b9a8ca49da50f21c0ebc0fd983cfcff4034bd52629d8eaaada7d91fe6c061e77"
DEDUPE_TOOL="yarn-deduplicate@6.0.2"
EXAMPLE_MANIFEST_SHA="4937f21763e4d39ba8c59a11ffb58254a81241a6f1d1dba91d04666d244e19e4"
EXAMPLE_LOCK_SHA="bdd437f2cd1ffd6ebb927bc7f7c246f757f78e585707b799195ea42c828ca9c5"


def payload_for(files,root,tree,prior,case_name):
    catalogs=fixture("catalogs.reference.json",CATALOG_SHA)["results"][ESLINT]
    case=next(c for c in catalogs["cases"] if c["name"]==case_name)
    q=payload(ESLINT,files,tree.read_text(),prior,(root/"lib/data/monorepo.json").read_text(),case,catalogs["now"])
    bases=[q["extraction"]["profile"]["basis"],q["observed"]["basis"],q["trusted"]["policy"]["basis"]]
    if q["extraction"]["workflow"] is not None:
        bases.append(q["extraction"]["workflow"]["basis"])
    for basis in bases:
        basis["base"]=SOURCE_BASE
    return dict(schema=1,candidate_request=q,local_base=LOCAL_BASE,source_tree=SOURCE_TREE)


def standalone_dedupe(path):
    raw=path.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DEDUPE_SHA)
    report=load(raw)
    equal(report["tool"],DEDUPE_TOOL)
    branch,=[r for r in report["results"] if r["branch"]==BRANCH]
    equal([branch["pin_lock_sha256"],branch["standalone_lock_sha256"],branch["manifest_sha256"]],
          [LOCK_SHA,LOCK_SHA,MANIFEST_SHA])
    require(branch["repeat_same"] and not branch["changed"] and branch["standalone_only"]
            and not branch["source_post_update_complete"] and not branch["remote_authorized"])
    return branch


def expected(files,request,dedupe):
    standalone_dedupe(dedupe)
    source=fixture("literal-artifacts.reference.json",SOURCE_SHA)["results"][ESLINT]
    current=next(c for c in source["branch_witness"] if c["scenario"]=="common_currents")
    branch=next(b for b in current["branches"] if b["name"]==BRANCH)
    equal([(m["name"],m["current_value"],m["value"]) for m in branch["members"]],SELECTED)
    literal=next(b for b in current["source_literal_artifact_witness"] if b["branch"]==BRANCH)
    manifest,=literal["changed_files"]
    equal(manifest["path"],"package.json")
    before_manifest=files["package.json"]; after_manifest=manifest["contents"]
    equal([sha(before_manifest),sha(after_manifest)],[manifest["before_sha256"],MANIFEST_SHA])
    before_lock=files["yarn.lock"];after_lock=before_lock
    # Independent exact current-only descriptor header edit. Preserve every
    # record body and every wildcard/incoming selector untouched.
    for name,raw,target in SELECTED:
        old='"'+name+"@"+raw+'"'
        new='"'+name+"@"+target+'"'
        require(after_lock.count(old)==1)
        lines=after_lock.splitlines(keepends=True)
        headers=[i for i,line in enumerate(lines) if not line.startswith((" ","#")) and old in line]
        require(len(headers)==1)
        index=headers[0];require(lines[index].rstrip().endswith(":"))
        lines[index]=lines[index].replace(old,new,1)
        after_lock="".join(lines)
    equal(sha(after_lock),LOCK_SHA)
    config=files["renovate.json5"]
    equal(sha(files["examples/package.json"]),EXAMPLE_MANIFEST_SHA)
    equal(sha(files["examples/yarn.lock"]),EXAMPLE_LOCK_SHA)
    require("yarnDedupeHighest" in config)
    graph_sha=digest_fields(["renovo-original-node-pins-v1","yarn.lock",config,before_manifest,before_lock,
                             after_manifest,after_lock,*[x for member in sorted(SELECTED) for x in member]])
    equal(graph_sha,GRAPH_SHA)
    q=request["candidate_request"];observed=copy.deepcopy(q["observed"]);trusted=copy.deepcopy(q["trusted"])
    observed["responses"].sort(key=lambda r:(r["key"]["datasource"],r["key"]["package_name"]))
    trusted["policy"]["allowed_options"].sort()
    response_sha=compact_hash(observed);trusted_sha=compact_hash(trusted)
    fields=["renovo-original-eslint-definitelytyped-locked-pins-v1",SOURCE_BASE,SOURCE_TREE,LOCAL_BASE,BRANCH,
            response_sha,trusted_sha,graph_sha,sha(config),EXAMPLE_MANIFEST_SHA,EXAMPLE_LOCK_SHA,
            sha(before_manifest),sha(before_lock),MANIFEST_SHA,LOCK_SHA,DEDUPE_TOOL,DEDUPE_SHA,
            "standalone-observed-noop-only","original-post-update-not-executed",
            *[item for member in SELECTED for item in member]]
    return dict(schema=1,source_base=SOURCE_BASE,source_tree=SOURCE_TREE,local_base=LOCAL_BASE,source_branch=BRANCH,
                source_observation_sha256=response_sha,source_trusted_sha256=trusted_sha,graph_projection_sha256=graph_sha,
                config_sha256=sha(config),examples_manifest_sha256=EXAMPLE_MANIFEST_SHA,
                examples_lock_sha256=EXAMPLE_LOCK_SHA,original_manifest_sha256=sha(before_manifest),
                original_lock_sha256=sha(before_lock),candidate_manifest_sha256=MANIFEST_SHA,candidate_lock_sha256=LOCK_SHA,
                standalone_dedupe_tool=DEDUPE_TOOL,standalone_dedupe_reference_sha256=DEDUPE_SHA,
                standalone_dedupe_noop_observed=True,post_update_worker_executed=False,examples_preserved_by_exact_tree=True,
                selected=SELECTED,pins=2,repeat_pins=0,review_sha256=digest_fields(fields),
                exact_current_locked_graph_pins=True,actual_registry_verified=False,whole_artifact_complete=False,remote_stage=False), {
                    "package.json":after_manifest,"yarn.lock":after_lock}


def expected_tree(rows,replacements):
    root={}
    for path,row in rows.items():
        parts=path.split("/");parent=root
        for part in parts[:-1]:parent=parent.setdefault(part,{})
        blob=row["sha"] if path not in replacements else object_id("blob",replacements[path].encode(),"sha1")
        parent[parts[-1]]=blob
    def tree_hash(node):
        raw=b""
        for name,value in sorted(node.items(),key=lambda entry:entry[0].encode()+(b"/" if isinstance(entry[1],dict) else b"")):
            mode,oid=("40000",tree_hash(value)) if isinstance(value,dict) else ("100644",value)
            raw+=mode.encode()+b" "+name.encode()+b"\0"+bytes.fromhex(oid)
        return object_id("tree",raw,"sha1")
    return tree_hash(root)


def actual(root,tree,public,supplied,dedupe,binary):
    source,rows,files=checked(tree,public)[ESLINT]
    prior=read_prior(supplied)
    q=payload_for(files,root,tree,prior,"common_currents")
    wanted,pair=expected(files,q,dedupe);digest=wanted["review_sha256"]
    with tempfile.TemporaryDirectory(prefix="renovo-original-eslint-pins-") as directory:
        repo=Path(directory)
        info=materialize(repo,source,rows,files)
        equal(info["local_base"],LOCAL_BASE);equal(info["exact_tree"],SOURCE_TREE)
        git(repo,"read-tree",LOCAL_BASE)
        initial=root_state(repo);equal(initial[:2],[LOCAL_BASE,SOURCE_TREE]);equal(initial[-1],[])
        source_roster=roster(repo,LOCAL_BASE)
        approved=invoke(binary,repo,"verify-original-eslint-tree-pins",q)
        equal(approved,wanted)
        exact=invoke(binary,repo,"branch-original-eslint-tree-pins",q,digest)
        local=exact["local"];commit=local["commit"]
        target_tree=git(repo,"rev-parse",commit+"^{tree}").decode().strip()
        equal(target_tree,expected_tree(rows,pair))
        ref="refs/heads/renovo/"+LOCAL_BASE+"/"+target_tree
        recovery="refs/renovo/recovery/"+LOCAL_BASE+"/"+target_tree
        equal(exact,dict(source_branch=BRANCH,local=dict(branch=ref.removeprefix("refs/heads/"),commit=commit,created=True),
                         review_sha256=digest,post_update_worker_executed=False,remote_stage=False,whole_artifact_complete=False))
        equal(git(repo,"show","--no-patch","--format=%P",commit).decode().strip(),LOCAL_BASE)
        actual_roster=roster(repo,commit)
        require(set(actual_roster)==set(source_roster))
        equal(sorted(k for k in actual_roster if actual_roster[k]!=source_roster[k]),sorted(pair))
        for path,content in pair.items():equal(git(repo,"show",commit+":"+path).decode(),content)
        for path in ("examples/package.json","examples/yarn.lock","renovate.json5",".github/workflows/build.yml"):
            equal(git(repo,"show",commit+":"+path).decode(),files[path])
        stage=dict(source_branch=BRANCH,files=2,local_base=LOCAL_BASE,tree=target_tree,commit=commit,
                   review_sha256=digest,reviewed_only=True,post_update_worker_executed=False,
                   remote_stage=False,whole_artifact_complete=False)
        equal(invoke(binary,repo,"stage-check-original-eslint-tree-pins",q,digest,target_tree,commit),stage)
        retry=invoke(binary,repo,"branch-original-eslint-tree-pins",q,digest)
        equal(retry["local"],dict(branch=local["branch"],commit=commit,created=False))
        equal(root_state(repo),initial); live=refs(repo)
        for variant in ("wrong_base","source_basis","ready_case"):
            wrong=copy.deepcopy(q)
            if variant=="wrong_base":wrong["local_base"]=SOURCE_BASE
            elif variant=="source_basis":
                data=wrong["candidate_request"]
                bases=[data["extraction"]["profile"]["basis"],data["observed"]["basis"],data["trusted"]["policy"]["basis"]]
                if data["extraction"]["workflow"] is not None:
                    bases.append(data["extraction"]["workflow"]["basis"])
                for basis in bases:
                    basis["base"]="a"*40
            else:wrong=payload_for(files,root,tree,prior,"all_ready")
            invoke(binary,repo,"verify-original-eslint-tree-pins",wrong,valid=False);equal(refs(repo),live)
        invoke(binary,repo,"branch-original-eslint-tree-pins",q,"0"*64,valid=False);equal(refs(repo),live)
        retired=invoke(binary,repo,"withdraw-original-eslint-tree-pins",q,digest,target_tree,commit)
        equal([retired["withdrawn"],retired["restored"],retired["commit"]],[True,False,commit])
        withdrawn=refs(repo);require(any(r.startswith(recovery+" ") for r in withdrawn) and not any(r.startswith(ref+" ") for r in withdrawn))
        invoke(binary,repo,"stage-check-original-eslint-tree-pins",q,digest,target_tree,commit,valid=False)
        invoke(binary,repo,"branch-original-eslint-tree-pins",q,digest,valid=False)
        equal(refs(repo),withdrawn)
        restored=invoke(binary,repo,"restore-original-eslint-tree-pins",q,digest,target_tree,commit)
        equal([restored["withdrawn"],restored["restored"],restored["commit"]],[False,True,commit]);equal(refs(repo),live)
        equal(invoke(binary,repo,"stage-check-original-eslint-tree-pins",q,digest,target_tree,commit),stage)
        generic=dict(schema=1,candidate_manifest=pair["package.json"],candidate_lock=pair["yarn.lock"])
        invoke(binary,repo,"verify-yarn-dev-pins",generic,"--head",LOCAL_BASE,"--selected",valid=False)
        equal(refs(repo),live);equal(root_state(repo),initial)
        return dict(revision=REVISION,source_base=SOURCE_BASE,original_tree=SOURCE_TREE,local_base=LOCAL_BASE,source_branch=BRANCH,
                    verified_pins=2,repeat_pins=0,changed_paths=sorted(pair),unchanged_paths=18,
                    source_manifest_sha256=MANIFEST_SHA,reviewed_lock_sha256=LOCK_SHA,review_sha256=digest,
                    graph_projection_sha256=GRAPH_SHA,local_candidate_tree=target_tree,create=1,idempotent_retry=1,
                    withdraw_restore=1,stage_checks=2,ordinary_hold_controls=7,head_index_unchanged=True,
                    ignored_examples_unchanged=True,standalone_dedupe_noop_observed=True,post_update_worker_executed=False,
                    actual_registry_verified=False,whole_artifact_complete=False,remote_stage=False)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root","tree-json","public-root","supplied-source-json","dedupe-reference","binary"):
        parser.add_argument("--"+name,required=True,type=Path)
    args=parser.parse_args()
    print(json.dumps(actual(args.reference_root,args.tree_json,args.public_root,args.supplied_source_json,
                            args.dedupe_reference,args.binary.resolve()),indent=2))


if __name__=="__main__":
    main()
