"""Fixed actual Cargo transitive pair native ordinary local lifecycle."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from cargo_transitive_source_candidate import TOP, TOP2, OLD, NEW, replay

FIXTURE = Path(__file__).resolve().parents[1] / "fixtures/cargo-transitive-sdk-1.101.0.reference.json"


def request(source, base, *, grouped=False):
    return dict(revision=base, files={"Cargo.toml": source["before"]["manifest"], "Cargo.lock": source["before"]["lock"]},
                group=dict(name="weekly", updates=[dict(dep=dict(file="Cargo.toml",manager="cargo",datasource="crate",
                    name=parent,current=OLD),next=NEW) for parent in ((TOP, TOP2) if grouped else (TOP,))]),
                trusted=[dict(row, source_complete=True, yanked=False) for row in source["recorded_receipts"]])


def native_capture(binary, source, object_format, cargo=None, rustc=None, *, topology=False, grouped=False, overlap=False, split=False):
    require(sum((topology, grouped, overlap, split)) <= 1)
    multiple_parents = grouped or overlap or split
    kind = "split" if split else "overlap" if overlap else "grouped" if grouped else "topology" if topology else "transitive"
    other = "transitive" if topology else "topology"
    bad_message = f"renovo: invalid or unsupported Cargo {kind} pair\n".encode()
    with tempfile.TemporaryDirectory(prefix="renovo-cargo-transitive-native-") as temp:
        root = Path(temp)
        project, home = root / "project", root / "home"
        project.mkdir()
        home.mkdir()
        env = dict(HOME=str(home),PATH="/usr/bin:/bin",GIT_CONFIG_NOSYSTEM="1",GIT_CONFIG_GLOBAL=os.devnull,
                   GIT_TERMINAL_PROMPT="0",GIT_AUTHOR_NAME="Fixture",GIT_AUTHOR_EMAIL="fixture@example.invalid",
                   GIT_COMMITTER_NAME="Fixture",GIT_COMMITTER_EMAIL="fixture@example.invalid")
        def git(*args):
            return subprocess.run(["/usr/bin/git","-c","core.hooksPath="+os.devnull,"-c","commit.gpgSign=false",*args],
                cwd=project,env=env,input=b"",capture_output=True,check=True,timeout=15).stdout
        def native(args, body=None, hold=None):
            result = subprocess.run([str(binary),*args],cwd=project,env=env,
                input=json.dumps(body).encode() if body is not None else b"",capture_output=True,timeout=20)
            if hold is not None:
                require(result.returncode==1 and not result.stdout and result.stderr==hold)
                return None
            require(result.returncode==0 and not result.stderr)
            return load(result.stdout)
        git("init","-q","-b","main","--object-format="+object_format)
        for path,body in request(source,"",grouped=multiple_parents)["files"].items():
            (project/path).write_text(body)
        (project/"src").mkdir()
        (project/"src/lib.rs").write_bytes(b"")
        (project/"README.md").write_text("base\n")
        git("add",".");git("commit","-qm","base")
        base=git("rev-parse","HEAD").decode().strip()
        req=request(source,base,grouped=multiple_parents)
        expected={"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]}
        verify=[f"verify-cargo-{kind}-pair","weekly",base]
        require(native(verify,req)==expected)
        if topology:
            native([f"verify-cargo-{other}-pair","weekly",base],req,hold=f"renovo: invalid or unsupported Cargo {other} pair\n".encode())
        controls=(
            lambda x:x["trusted"].pop(),
            lambda x:x["trusted"][0].update(source_complete=False),
            lambda x:x["trusted"][0].update(yanked=True),
            lambda x:x["trusted"][0].update(checksum="0"*64),
            lambda x:x["trusted"][0].update(crate_base64="H4sIAAAA"),
            lambda x:x["trusted"][0].update(deps={}),
            lambda x:x["trusted"].append(copy.deepcopy(x["trusted"][0])),
            lambda x:x["files"].pop("Cargo.lock"),
            lambda x:x["files"].update({"Cargo.toml":req["files"]["Cargo.toml"]+"\n[workspace]\n"}),
            lambda x:x["files"].update({"Cargo.lock":req["files"]["Cargo.lock"].replace('version = 4','version = 3')}),
            lambda x:x["group"]["updates"][0]["dep"].update(current=NEW),
        )
        if multiple_parents:
            for alternate in (("transitive", "topology", "grouped", "overlap") if split else ("transitive", "topology", "grouped") if overlap else ("transitive", "topology")):
                native([f"verify-cargo-{alternate}-pair","weekly",base],req,hold=f"renovo: invalid or unsupported Cargo {alternate} pair\n".encode())
            reversed_req=copy.deepcopy(req)
            reversed_req["group"]["updates"].reverse()
            reversed_req["trusted"].reverse()
            require(native(verify,reversed_req)==expected)
            controls += (
                lambda x:x["group"]["updates"].pop(),
                lambda x:x["group"]["updates"].append(copy.deepcopy(x["group"]["updates"][0])),
                lambda x:x["group"]["updates"][1]["dep"].update(name=TOP),
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP2 and row["version"]==NEW).update(deps={"fixture-child":"=2.0.0" if split else "=1.0.0"}),
            )
        if overlap:
            controls += (
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP2 and row["version"]==NEW).update(deps={"fixture-child":"2.0.0"}),
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP2 and row["version"]==NEW).update(deps={"fixture-child":"^1.0.0"}),
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP and row["version"]==NEW).update(deps={"fixture-child":"^1.0.0"}),
            )
        if split:
            controls += (
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP and row["version"]==NEW).update(deps={"fixture-child":"=1.0.0"}),
                lambda x:next(row for row in x["trusted"] if row["name"]==TOP and row["version"]==NEW).update(deps={"fixture-child":"=1.1.0"}),
                lambda x:x["files"].update({"Cargo.lock":source["after"]["lock"]}),
            )
        for mutate in controls:
            bad=copy.deepcopy(req);mutate(bad);native(verify,bad,hold=bad_message)
        (project/"README.md").write_text("dirty\n")
        (project/"src/lib.rs").write_bytes(b"// staged independent file\n")
        git("add","src/lib.rs")
        status=git("status","--porcelain")
        index=git("write-tree")
        branch=[f"branch-cargo-{kind}-pair","weekly",base]
        published=native(branch,req)
        commit=published["commit"]
        tree=git("rev-parse",commit+"^{tree}").decode().strip()
        require(published["created"] is True and git("show","-s","--format=%P",commit).decode().strip()==base)
        require(git("diff-tree","--no-commit-id","--name-only","-r",base,commit).decode().splitlines()==["Cargo.lock","Cargo.toml"])
        actual={path:git("show",commit+":"+path).decode() for path in expected}
        require(actual==expected and git("show",commit+":README.md")==b"base\n" and git("show",commit+":src/lib.rs")==b"")
        require(native(branch,req)==dict(published,created=False))
        stage=[f"stage-check-cargo-{kind}-pair","weekly",base,tree,commit]
        restore=[f"restore-cargo-{kind}-pair","weekly",base,tree,commit]
        report=native(stage,req)
        require(report==dict(files=2,revision=base,tree=tree,commit=commit,publication_authorized=False))
        native(["withdraw-local",base,tree,commit])
        native(stage,req,hold=b"renovo: reviewed local candidate mismatch\n")
        require(native(restore,req)==dict(restored=True,commit=commit))
        require(native(stage,req)==report)
        require(git("rev-parse","HEAD").decode().strip()==base and git("status","--porcelain")==status and git("write-tree")==index)
        if cargo is not None:
            require(load(json.dumps(replay(cargo,rustc,candidate=actual,topology=topology,grouped=grouped,overlap=overlap,split=split)).encode())==source)
        # Additional committed source configuration is outside this finite
        # standalone mode, independent of the unchanged ordinary graph route.
        (project/".cargo").mkdir()
        (project/".cargo/config.toml").write_text("[net]\noffline = true\n")
        git("add",".cargo");git("commit","-qm","configuration control")
        hidden=git("rev-parse","HEAD").decode().strip()
        hidden_req=dict(req,revision=hidden)
        require(native([f"verify-cargo-{kind}-pair","weekly",hidden],hidden_req)==expected)
        native([f"branch-cargo-{kind}-pair","weekly",hidden],hidden_req,hold=f"renovo: Cargo {kind} publication failed\n".encode())
        return dict(object_format=object_format,actual_branch_frozen=cargo is not None, native_exact=True,
                    changed_paths=sorted(actual), unchanged_committed=True, dirty_index_preserved=True,
                    local_branch=True,retry=True,reviewed_stage_checks=2,withdrawn_hold=True,
                    verified_restore=True,hidden_config_hold=True,input_holds=len(controls)+int(topology)+2*int(grouped)+3*int(overlap)+4*int(split),publication_authorized=False,
                    tree=tree,commit=commit)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,required=True)
    mode=parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--cargo",type=Path)
    mode.add_argument("--fixed-capture-only",action="store_true")
    parser.add_argument("--rustc",type=Path)
    parser.add_argument("--object-format",choices=("sha1","sha256"),default="sha1")
    scope=parser.add_mutually_exclusive_group()
    scope.add_argument("--topology",action="store_true")
    scope.add_argument("--grouped",action="store_true")
    scope.add_argument("--overlap",action="store_true")
    scope.add_argument("--split",action="store_true")
    args=parser.parse_args()
    require(bool(args.cargo)==bool(args.rustc))
    fixture=FIXTURE.with_name("cargo-topology-sdk-1.101.0.reference.json") if args.topology else FIXTURE
    expected="d87cb543818ef2afbc351d2b80fda006590936c17dac2b9b30d8afe3d93fdd13" if args.topology else "46145a0e564022fb0a7ed4c35d8507097152fe3d02414613f9811244a0285356"
    if args.grouped:
        fixture=FIXTURE.with_name("cargo-grouped-sdk-1.101.0.reference.json")
        expected="fc3571271125ff2cdd514fee9e9a67a6f93f1028a11a47303c2c6358bbcff4f9"
    if args.overlap:
        fixture=FIXTURE.with_name("cargo-overlap-sdk-1.101.0.reference.json")
        expected="7088d53c805f07dd31eb50c992232b07f5417c0ce2a004a950037459465465f1"
    if args.split:
        fixture=FIXTURE.with_name("cargo-split-sdk-1.101.0.reference.json")
        expected="19ccf6237dc8f0bcdb43877018e5b632e9367cb5534a39cce3b0065f694a78dd"
    raw=fixture.read_bytes()
    require(hashlib.sha256(raw).hexdigest()==expected)
    print(json.dumps(native_capture(args.binary.resolve(strict=True),load(raw),args.object_format,
        args.cargo.resolve(strict=True) if args.cargo else None,args.rustc.resolve(strict=True) if args.rustc else None,topology=args.topology,grouped=args.grouped,overlap=args.overlap,split=args.split),sort_keys=True))


if __name__=="__main__":
    main()
