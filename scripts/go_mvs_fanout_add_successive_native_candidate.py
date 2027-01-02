"""Independent fixed Go subsequent fanout after terminal addition candidate local lifecycle, no runtime/build."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import load,require
from go_mvs_fanout_add_successive_source_candidate import APP, TOP, MIDDLE, OTHER, KEEP, DEEP, OLD, NEW, module_files, sdk_identity, observe, GRAPH, NEXT, evidence, proxy

FIXTURE=Path(__file__).resolve().parents[1]/"fixtures/go-mvs-fanout-add-successive-sdk-1.27.5.reference.json"
BAD=b"renovo: invalid or unsupported Go fanout MVS checksum transaction\n"


def replay(root,binary,go,sdk_archive,source,object_format):
    receipts={(name,version):evidence(name,version,module_files(name,version,deps)) for (name,version),deps in GRAPH.items()}
    require(list(receipts.values())==source["receipts"])
    if go:
        require(sdk_identity(go,sdk_archive)==source["identity"])
        local_proxy=proxy(root)
    before={"go.mod":source["old"]["mod"],"go.sum":source["old"]["sums"]}
    expected={"go.mod":source["new"]["mod"],"go.sum":source["new"]["sums"]}
    used={tuple(key) for key in source["transaction_receipts"]}
    require(len(used)==7 and used<=set(receipts))
    trusted=[dict(module=r["module"],version=r["version"],zip_sum=r["zip_sum"],mod_sum=r["mod_sum"],
                  dependencies=r["dependencies"],files_base64=r["files_base64"],source_complete=True)
             for key,r in receipts.items() if key in used]
    repo=root/"repo"
    repo.mkdir()
    home=root/"git-home"
    home.mkdir()
    env=dict(HOME=str(home),PATH=os.environ["PATH"],GIT_CONFIG_NOSYSTEM="1",GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT="0")
    def git(*args):
        return subprocess.run(["git","-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
                               "-c","commit.gpgSign=false","-c","core.hooksPath="+os.devnull,*args],cwd=repo,
                              env=env,capture_output=True,check=True,timeout=30).stdout
    def write(path,raw):
        dest=repo/path;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(raw.encode())
    def native(args,body=None,hold=None):
        run=subprocess.run([binary,*args],cwd=repo,env=env,input=json.dumps(body if body is not None else {}).encode(),capture_output=True,timeout=30)
        if hold is not None:
            require(run.returncode==1 and not run.stdout and run.stderr==hold)
            return None
        require(run.returncode==0 and not run.stderr)
        return load(run.stdout)
    for path,raw in before.items():write(path,raw)
    write("project.go",APP);write("README.md","base\n");write("notes.txt","base\n")
    git("init","-q","-b","main",f"--object-format={object_format}");git("add",".");git("commit","-qm","base")
    base=git("rev-parse","HEAD").decode().strip()
    updates=[dict(dep=dict(manager="gomod",datasource="go",file="go.mod",name=name,current=NEW),next=NEXT) for name in (TOP,)]
    req=dict(revision=base,files=before,group=dict(name="go-mvs",updates=updates),trusted=trusted)
    snapshot=dict(files=before,config="{groupName:'go-mvs'}",releases={f"go:{TOP}":[NEXT],f"go:{KEEP}":[OLD],f"go:{MIDDLE}":[OLD],f"go:{OTHER}":[OLD],f"go:{DEEP}":[OLD]})
    native(["patch","go-mvs"],snapshot,hold=b"renovo: Go module artifact verification required\n")
    require(native(["verify-go-mvs-fanout-sums","go-mvs",base],req)==expected)
    native(["verify-go-leaf-sums","go-mvs",base],req,hold=b"renovo: invalid or unsupported Go leaf checksum transaction\n")
    native(["verify-go-mvs-sums","go-mvs",base],req,hold=b"renovo: invalid or unsupported Go MVS checksum transaction\n")
    native(["verify-go-mvs-multilevel-sums","go-mvs",base],req,hold=b"renovo: invalid or unsupported Go multilevel MVS checksum transaction\n")
    reordered=copy.deepcopy(req)
    reordered["trusted"].reverse()
    require(native(["verify-go-mvs-fanout-sums","go-mvs",base],reordered)==expected)
    native(["verify-go-mvs-grouped-sums","go-mvs",base],req,hold=b"renovo: invalid or unsupported Go grouped MVS checksum transaction\n")
    # Ordinary incomplete fixture/selection controls only. Both independently
    # selected leaves and the old shared minimum are required.
    controls=(
        lambda x:x["group"]["updates"].pop(),
        lambda x:x["trusted"].remove(next(r for r in x["trusted"] if r["module"]==MIDDLE and r["version"]==OLD)),
        lambda x:x["trusted"].remove(next(r for r in x["trusted"] if r["module"]==DEEP and r["version"]==NEW)),
        lambda x:x["group"]["updates"][0]["dep"].update(current=NEXT),
        lambda x:x["files"].pop("go.sum"),
    )
    for mutate in controls:
        incomplete=copy.deepcopy(req);mutate(incomplete)
        native(["verify-go-mvs-fanout-sums","go-mvs",base],incomplete,hold=BAD)
    write("go.mod","dirty manifest\n");write("go.sum","dirty sum\n")
    write("README.md","dirty readme\n");write("notes.txt","staged note\n");git("add","notes.txt")
    status=git("status","--porcelain");index=git("write-tree")
    published=native(["branch-go-mvs-fanout-sums","go-mvs",base],req)
    commit=published["commit"];tree=git("show","-s","--format=%T",commit).decode().strip()
    require(published["created"] is True and published["branch"]==f"renovo/{base}/{tree}")
    require(git("show","-s","--format=%P",commit).decode().strip()==base)
    actual={path:git("show",f"{commit}:{path}").decode() for path in before}
    require(actual==expected and set(git("diff","--name-only",base,commit).decode().splitlines())==set(before))
    require(git("show",f"{commit}:project.go").decode()==APP)
    require(git("show",f"{commit}:README.md")==b"base\n" and git("show",f"{commit}:notes.txt")==b"base\n")
    repeated=native(["branch-go-mvs-fanout-sums","go-mvs",base],req)
    require(repeated["created"] is False and repeated["commit"]==commit)
    obs=dict(files=2,revision=base,tree=tree,commit=commit,reviewed_only=True,remote_stage=False)
    require(native(["stage-check-go-mvs-fanout-sums","go-mvs",base,tree,commit],req)==obs)
    native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local",base,tree,commit])["restored"] is False)
    native(["stage-check-go-mvs-fanout-sums","go-mvs",base,tree,commit],req,hold=b"renovo: Go fanout MVS reviewed local stage check failed\n")
    native(["restore-local",base,tree,commit],hold=b"renovo: Go module artifact verification required\n")
    native(["branch-go-mvs-fanout-sums","go-mvs",base],req,hold=b"renovo: Go fanout MVS branch publication failed\n")
    require(native(["restore-go-mvs-fanout-sums","go-mvs",base,tree,commit],req)==dict(restored=True,commit=commit))
    require(native(["stage-check-go-mvs-fanout-sums","go-mvs",base,tree,commit],req)==obs)
    require(git("status","--porcelain")==status and git("write-tree")==index)
    require(git("rev-parse","HEAD").decode().strip()==base)
    if go:
        selected=tuple(tuple(pair) for pair in source["selected_modules_after"])
        observed=observe(root,go,local_proxy,"branch-frozen",actual["go.mod"],actual["go.sum"],selected,receipts)
        require(observed["complete"] and observed["mod"]==actual["go.mod"] and observed["sums"]==actual["go.sum"]
                and observed["module_list"]==source["new"]["module_list"])
    # A valid supplied pair cannot conceal a committed workspace marker.
    for path,raw in before.items():write(path,raw)
    write("go.work","go 1.24.0\n\nuse .\n")
    git("add",".");git("commit","-qm","independent workspace control")
    hidden=git("rev-parse","HEAD").decode().strip()
    other=dict(req,revision=hidden)
    require(native(["verify-go-mvs-fanout-sums","go-mvs",hidden],other)==expected)
    native(["branch-go-mvs-fanout-sums","go-mvs",hidden],other,hold=b"renovo: Go fanout MVS branch publication failed\n")
    return dict(object_format=object_format,actual_branch_frozen=bool(go),native_exact=True,input_holds=len(controls)+3,
                changed_paths=sorted(before),old_checksum_history_preserved=True,old_history_rows=12,new_history_rows=16,current_transaction_receipts=7,exact_three_independent_indirect=True,retained_two_prior_indirects=True,selected_only_history=True,non_target_committed_exact=True,
                dirty_non_target_preserved=True,hidden_workspace_hold=True,local_branch=True,retry=True,
                reviewed_stage_checks=2,withdrawn_hold=True,generic_hold=2,verified_restore=True,remote_stage=False,
                tree=tree,commit=commit)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,required=True)
    mode=parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--go",type=Path)
    mode.add_argument("--fixed-capture-only",action="store_true")
    parser.add_argument("--sdk-archive",type=Path)
    parser.add_argument("--object-format",choices=("sha1","sha256"),default="sha1")
    args=parser.parse_args()
    require(bool(args.go)==bool(args.sdk_archive))
    raw=FIXTURE.read_bytes()
    require(hashlib.sha256(raw).hexdigest()=="71737c980d3300247ae3418b89cc8278ae1c903f937a928bdbdfc5e44b7782b1")
    with tempfile.TemporaryDirectory(prefix="renovo-go-mvs-fanout-add-successive-native-") as directory:
        result=replay(Path(directory),args.binary.resolve(strict=True),args.go.resolve(strict=True) if args.go else None,
                      args.sdk_archive.resolve(strict=True) if args.sdk_archive else None,load(raw),args.object_format)
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__":
    main()
