"""Reproduce fixed original current-only pin source memberships and root lock projections.

The closed local Git cases below are disposable root-only projections, not
the actual original trees. The exact captured original competing root
inputs are separately included as negative controls. No runtime, release
download, package code, artifact solver or remote publication.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

SOURCE_SHA = "2c10e4b2cf0664efda6cc8df2f050e9b8e26544441a7f6ccc84cd0e5e1fdd85f"
TREE_SHA = "5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989"
NOW = 1798761600
CASES = {
    "eslint-plugin-with-tsc-error": ("yarn", "yarn.lock", ("renovate/pin-dependencies","renovate/definitelytyped"),
                                     ("examples/package.json","examples/yarn.lock")),
    "pi-speed-mode": ("pnpm","pnpm-lock.yaml",("renovate/pin-dependencies",),("pnpm-workspace.yaml",)),
}


def require(condition,message):
    if not condition:
        raise ValueError(message)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def text_sha(text):
    return sha(text.encode())


def git_blob(raw,width):
    header=f"blob {len(raw)}\0".encode()
    return (hashlib.sha1 if width==40 else hashlib.sha256)(header+raw).hexdigest()


def file_bound(raw,row):
    require(len(raw)==row["size"] and row["type"]=="blob" and row["mode"]=="100644",
            "original blob mode or size mismatch")
    require(git_blob(raw,len(row["sha"]))==row["sha"],"original committed blob mismatch")
    return raw.decode()


def run(binary, args, value, env=None, cwd=None, held=False):
    output=subprocess.run([str(binary),*args],env=env or {},cwd=cwd,
        input=json.dumps(value).encode(),capture_output=True,timeout=20)
    if held:
        require(output.returncode==1 and not output.stdout,"original full-tree boundary did not hold")
        return None
    require(output.returncode==0 and not output.stderr,
            f"native {args[0]} failed: {output.stderr.decode(errors='replace')[:200]}")
    return json.loads(output.stdout)


def original_inputs(root, name, row, lockfile, blocker_paths):
    records={item["path"]:item for item in row["rows"]}
    source={key:file_bound((root/name/key).read_bytes(),records[key])
            for key in ("package.json",lockfile,"renovate.json5")}
    additional={item["path"]:item for item in row["additional_files"]}
    blockers={}
    for path in blocker_paths:
        captured=additional[path]
        raw=captured["content"].encode()
        require(sha(raw)==captured["sha256"] and captured["blob_sha"]==records[path]["sha"],
                "original blocker capture mismatch")
        blockers[path]=file_bound(raw,records[path])
    return source,blockers


def source_members(project,branch,manifest):
    scenario,=[c for c in project["branch_witness"] if c["scenario"]=="common_currents"]
    require(scenario["now"]==NOW and not scenario["actual_registry_verified"] and not scenario["artifact_complete"],
            "wrong source scenario")
    chosen,=[row for row in scenario["branches"] if row["name"]==branch]
    literal,=[row for row in scenario["source_literal_artifact_witness"] if row["branch"]==branch]
    require(literal["source_literal_sequence_complete"] and not literal["lock_worker_executed"]
            and not literal["artifact_complete"] and not literal["actual_registry_verified"],"wrong literal boundary")
    actual,=[row for row in literal["changed_files"] if row["path"]=="package.json"]
    require(actual["before_sha256"]==text_sha(manifest)
            and actual["after_sha256"]==text_sha(actual["contents"]),"source literal manifest digest mismatch")
    full_manifest=json.loads(manifest)
    declarations=full_manifest["devDependencies"]
    dev_inventory=[row for row in project["inventory"] if
                   (row["manager"],row["file"],row["dep_type"])==("npm","package.json","devDependencies")]
    inventory={row["name"]:row for row in dev_inventory}
    require(len(inventory)==len(dev_inventory),"ambiguous original development identity")
    members=[]; non_manifest=[]
    for row in chosen["members"]:
        if row["manager"]!="npm" or row["file"]!="package.json":
            non_manifest.append({"manager":row["manager"],"name":row["name"],"path":row["file"],
                                 "type":row["type"],"included_in_pin_projection":False})
            continue
        require(row["dep_type"]=="devDependencies" and row["type"]=="pin"
                and row["value"]==row["current_version"]==row["release"],"not current-only dev pin")
        identity=inventory[row["name"]]
        require(identity["current_value"]==row["current_value"]==declarations[row["name"]]
                and identity["locked"]==row["value"],"source member does not match original locked version")
        require(row["current_value"].startswith(("^","~")),"not an original ranged declaration")
        members.append({"name":row["name"],"current":row["current_value"],"target":row["value"]})
    names={row["name"] for row in members}
    require(len(names)==len(members)>0,"duplicate source member")
    excluded=sorted(name for name,value in declarations.items() if value.startswith(("^","~")) and name not in names)
    # Derive the exact manifest independently using only the source selected
    # declaration values. No claim about a general source policy.
    after=json.loads(actual["contents"])
    full_manifest["devDependencies"]={name:next((m["target"] for m in members if m["name"]==name),value)
                                      for name,value in declarations.items()}
    require(after==full_manifest,"source literal selected scope mismatch")
    return members,excluded,non_manifest,actual


def review_config(original, excluded):
    if not excluded:
        return original,"original_config_read_only_supported_subset"
    return json.dumps({"extends":["config:best-practices"],"packageRules":[
        {"matchDepNames":excluded,"rangeStrategy":"bump"}]},sort_keys=True,separators=(",",":")), \
        "explicit_disposable_projection_not_original_config"


def approval_digest(base, lockfile, config, original, candidate):
    digest=hashlib.sha256()
    for field in ("renovo-dev-pins-v1",lockfile,"selected",base,config,original["package.json"],
                  original[lockfile],candidate["candidate_manifest"],candidate["candidate_lock"]):
        raw=field.encode()
        digest.update(len(raw).to_bytes(8,"big")); digest.update(raw)
    return digest.hexdigest()


def closed_branch(binary, manager, lockfile, original, config, candidate, object_format, blockers):
    with tempfile.TemporaryDirectory(prefix="renovo-current-pin-projection-") as temp:
        root=Path(temp)
        repo,home=root/"repo",root/"home"
        repo.mkdir();home.mkdir()
        env={"PATH":"/usr/bin:/bin","HOME":str(home),"GIT_CONFIG_NOSYSTEM":"1",
             "GIT_CONFIG_GLOBAL":"/dev/null","GIT_TERMINAL_PROMPT":"0","GIT_AUTHOR_NAME":"Fixture",
             "GIT_AUTHOR_EMAIL":"fixture@example.invalid","GIT_COMMITTER_NAME":"Fixture",
             "GIT_COMMITTER_EMAIL":"fixture@example.invalid"}
        def git(*args):
            return subprocess.run(["/usr/bin/git",*args],cwd=repo,env=env,input=b"",
                                  capture_output=True,check=True,timeout=10).stdout
        git("init","-q","-b","main","--object-format="+object_format)
        files={"package.json":original["package.json"],lockfile:original[lockfile],"renovate.json5":config,**blockers}
        for path,body in files.items():
            dest=repo/path;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(body.encode())
        git("add",".");git("commit","-qm","projected current-only pin fixture")
        base=git("rev-parse","HEAD").decode().strip()
        digest=approval_digest(base,lockfile,config,original,candidate)
        before_refs=git("show-ref")
        verify=[f"verify-{manager}-dev-pins","--head",base,"--selected"]
        branch=[f"branch-{manager}-dev-pins",base,digest,"--selected"]
        if blockers:
            run(binary,verify,candidate,env,repo,held=True)
            run(binary,branch,candidate,env,repo,held=True)
            require(git("show-ref")==before_refs and git("rev-parse","HEAD").decode().strip()==base,
                    "held projection changed local ref")
            return {"object_format":object_format,"present_original_controls":sorted(blockers),
                    "verify_held":True,"branch_held":True,"full_original_tree":False}
        checked=run(binary,verify,candidate,env,repo)
        require(checked["repeat_pins"]==0,"committed projection not idempotent")
        # This digest is generated solely for the disposable repo, not an
        # authorization applied to the real original tree.
        run(binary,[f"branch-{manager}-dev-pins",base,"0"*64,"--selected"],candidate,env,repo,held=True)
        require(git("show-ref")==before_refs,"invalid digest changed local ref")
        result=run(binary,branch,candidate,env,repo)
        commit=result["commit"]
        require(git("show",commit+":package.json")==candidate["candidate_manifest"].encode()
                and git("show",commit+":"+lockfile)==candidate["candidate_lock"].encode()
                and git("show",commit+":renovate.json5")==config.encode(),"exact projected candidate mismatch")
        changed=set(git("diff-tree","--no-commit-id","--name-only","-r",base,commit).decode().splitlines())
        expected={key for key,value in (("package.json",candidate["candidate_manifest"]),(lockfile,candidate["candidate_lock"]))
                  if original[key]!=value}
        require(changed==expected,"unexpected projected path change")
        again=run(binary,branch,candidate,env,repo)
        require(again["created"] is False and again["commit"]==commit and git("rev-parse","HEAD").decode().strip()==base
                and not git("status","--porcelain"),"local projected retry or checkout changed")
        return {"object_format":object_format,"branch_created":True,"repeat_same":True,"pins":checked["pins"],
                "changed_paths":sorted(changed),"full_original_tree":False,"digest_scope":"disposable_projected_base_only"}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-fixture",type=Path,required=True)
    parser.add_argument("--tree-fixture",type=Path,required=True)
    parser.add_argument("--source-root",type=Path,required=True)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--capture",type=Path)
    parser.add_argument("--check-capture",type=Path,help="compare all observations excluding separately identified native binary")
    parser.add_argument("--receipts",type=Path,help="optional disposable candidate bytes for subsequent offline review")
    args=parser.parse_args()
    source=gzip.decompress(args.source_fixture.read_bytes())
    tree=args.tree_fixture.read_bytes()
    require(len(source)<2*1024*1024 and sha(source)==SOURCE_SHA and sha(tree)==TREE_SHA,"fixed source/tree fixture mismatch")
    source=json.loads(source);tree=json.loads(tree)
    require(source["tree_fixture_sha256"]==TREE_SHA and source["source_only"] is True,"source fixture scope")
    binary=args.binary.resolve(strict=True)
    results=[];receipts=[]
    for name,(manager,lockfile,branches,blocker_paths) in CASES.items():
        project=source["results"][name]
        tree_row=tree["repositories"][name]
        require(project["commit"]==tree_row["commit"] and project["tree"]==tree_row["tree"] and not tree_row["truncated"],
                "source/tree revision mismatch")
        original,blockers=original_inputs(args.source_root,name,tree_row,lockfile,blocker_paths)
        for branch in branches:
            members,excluded,remaining,literal=source_members(project,branch,original["package.json"])
            config,policy_scope=review_config(original["renovate.json5"],excluded)
            req={"schema":1,"manifest":original["package.json"],"lock":original[lockfile],"config":config}
            preview=run(binary,[f"preview-{manager}-dev-pins","--selected"],req)
            require(preview["pins"]==len(members) and preview["manifest"]==literal["contents"]
                    and text_sha(preview["manifest"])==literal["after_sha256"]
                    and preview["full_config_supported"] is False,"native manifest vs actual original source mismatch")
            candidate={"schema":1,"candidate_manifest":preview["manifest"],"candidate_lock":preview["lock"]}
            consistency=run(binary,[f"verify-{manager}-dev-pins","--selected"],{**req,**candidate})
            require(consistency["pins"]==len(members) and consistency["repeat_pins"]==0,"pin graph repeat")
            local=[closed_branch(binary,manager,lockfile,original,config,candidate,width,{})
                   for width in ("sha1","sha256")]
            holds=[closed_branch(binary,manager,lockfile,original,config,candidate,width,blockers)
                   for width in ("sha1","sha256")]
            report={"project":name,"branch":branch,"scenario":"common_currents","now":NOW,
                    "original_commit":project["commit"],"original_tree":project["tree"],"lockfile":lockfile,
                    "original_manifest_sha256":text_sha(original["package.json"]),"original_lock_sha256":text_sha(original[lockfile]),
                    "original_config_sha256":text_sha(original["renovate.json5"]),"projection_config_sha256":text_sha(config),
                    "policy_scope":policy_scope,"candidate_manifest_sha256":text_sha(preview["manifest"]),
                    "candidate_lock_sha256":text_sha(preview["lock"]),"members":members,"excluded":excluded,
                    "source_other_members":remaining,"native_consistency":consistency,
                    "closed_projection_local":local,"captured_original_control_holds":holds,
                    "actual_full_tree_authorized":False,"actual_runtime_verified":False,
                    "actual_registry_verified":False,"artifact_complete":False}
            results.append(report)
            receipts.append(dict(project=name,branch=branch,policy_scope=policy_scope,request=req,candidate=candidate))
    report={"source_fixture_sha256":SOURCE_SHA,"tree_fixture_sha256":TREE_SHA,
            "native_sha256":sha(binary.read_bytes()),"results":results,"remote_operations":0,"package_runtime_operations":0}
    if args.check_capture:
        previous=json.loads(args.check_capture.read_bytes())
        require({k:v for k,v in report.items() if k!="native_sha256"}
                =={k:v for k,v in previous.items() if k!="native_sha256"},"fixed projection report mismatch")
    if args.capture:
        with args.capture.open("x",encoding="utf-8") as f:
            json.dump(report,f,sort_keys=True,indent=2);f.write("\n")
    if args.receipts:
        with args.receipts.open("x",encoding="utf-8") as f:
            json.dump(receipts,f,sort_keys=True,indent=2);f.write("\n")
    print(json.dumps(report,sort_keys=True))


if __name__=="__main__":
    main()
