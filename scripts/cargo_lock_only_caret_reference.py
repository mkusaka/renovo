"""Actual fixed offline Cargo default-caret lock-only witness, no builds."""
import argparse
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib

from cargo_lock_boundary_oracle import PACKAGE, leaf
from compare import require

CARGO_SHA = "94932ba64f36893d35c9045b92e0e2412dd99f2d088af9398e5e44bbb347278b"
RUSTC_SHA = "f7e796f38a878f4be6f05a8cea03f77e5eee535c0a0746589d6f93d1a534526b"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def receipt_bytes(version):
    stem = PACKAGE + "-" + version
    files = {"Cargo.toml": f'[package]\nname = "{PACKAGE}"\nversion = "{version}"\nedition = "2021"\n'.encode(),
             "src/lib.rs": b""}
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for path, data in files.items():
            item = tarfile.TarInfo(stem + "/" + path)
            item.size = len(data)
            tar.addfile(item, io.BytesIO(data))
    packed = io.BytesIO()
    with gzip.GzipFile(fileobj=packed, mode="wb", filename="", mtime=0) as stream:
        stream.write(raw.getvalue())
    return packed.getvalue()


def replay(cargo, rustc):
    require(sha(cargo.read_bytes()) == CARGO_SHA and sha(rustc.read_bytes()) == RUSTC_SHA)
    with tempfile.TemporaryDirectory(prefix="renovo-cargo-lock-only-") as temp:
        root = Path(temp)
        project, vendor, home, cargo_home, target = (root/x for x in
            ("project","vendor","home","cargo-home","target"))
        for path in (project, vendor, home, cargo_home, target):
            path.mkdir()
        (project/"src").mkdir()
        (project/"src/lib.rs").write_bytes(b"")
        (project/".cargo").mkdir()
        (project/".cargo/config.toml").write_text(
            '[source.crates-io]\nreplace-with = "fixture"\n[source.fixture]\ndirectory = '+json.dumps(str(vendor))+'\n')
        env={"HOME":str(home),"PATH":str(cargo.parent)+":/usr/bin:/bin","RUSTC":str(rustc),
             "CARGO_HOME":str(cargo_home),"CARGO_TARGET_DIR":str(target),"CARGO_NET_OFFLINE":"true",
             "GIT_CONFIG_NOSYSTEM":"1","GIT_CONFIG_GLOBAL":os.devnull,"GIT_TERMINAL_PROMPT":"0"}
        # Fresh user/network namespace with no configured interface or route;
        # directory-source operations need no sockets or external metadata.
        require(subprocess.run(["/usr/bin/unshare","-Urn","--","/usr/bin/python3","-I","-c",
            "import os;from pathlib import Path;assert os.readlink('/proc/self/ns/net')!=os.environ['HOST_NET'];"
            "assert [x.split(':')[0].strip() for x in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in x]==['lo'];"
            "assert len(Path('/proc/net/route').read_text().splitlines())<=1"],cwd=project,
            env={"HOST_NET":os.readlink("/proc/self/ns/net")},capture_output=True,timeout=10).returncode==0)
        def run(*args):
            return subprocess.run(["/usr/bin/unshare","-Urn","--",str(cargo),*args],cwd=project,
                                  env=env,input=b"",capture_output=True,timeout=25)
        version=run("--version")
        require(version.returncode==0 and version.stdout.startswith(b"cargo 1.101.0 "))
        manifest=project/"Cargo.toml"
        lock=project/"Cargo.lock"
        source=('[package]\nname = "fixture-root"\nversion = "0.1.0"\nedition = "2021"\n'
                f'[dependencies]\n{PACKAGE} = "1.0.0"\n')
        manifest.write_text(source)
        def check_locked(expected,digest):
            raw=lock.read_text()
            metadata=run("metadata","--offline","--locked","--format-version","1")
            require(metadata.returncode==0 and lock.read_text()==raw)
            parsed=tomllib.loads(raw)
            rows=parsed["package"]
            require(parsed["version"]==4 and len(rows)==2)
            selected,=[r for r in rows if r["name"]==PACKAGE]
            require(selected["version"]==expected and selected["checksum"]==digest)
            packages=json.loads(metadata.stdout)["packages"]
            require(any(r["name"]==PACKAGE and r["version"]==expected for r in packages))
            return raw
        old=leaf(vendor,"1.0.0")
        require(sha(receipt_bytes("1.0.0"))==old)
        require(run("generate-lockfile","--offline").returncode==0)
        before=check_locked("1.0.0",old)
        new=leaf(vendor,"1.1.0")
        blob=receipt_bytes("1.1.0")
        require(sha(blob)==new)
        result=run("update","--offline","-p",PACKAGE,"--precise","1.1.0")
        require(result.returncode==0 and manifest.read_text()==source)
        after=check_locked("1.1.0",new)
        require(before!=after and run("update","--offline","-p",PACKAGE,"--precise","1.1.0").returncode==0
                and lock.read_text()==after and manifest.read_text()==source)
        # Exact '=' is not a default caret range; old locked bytes must
        # survive attempted target selection and metadata remains valid.
        exact=source.replace(' = "1.0.0"', ' = "=1.0.0"')
        manifest.write_text(exact)
        lock.write_text(before)
        denied=run("update","--offline","-p",PACKAGE,"--precise","1.1.0")
        # Fixed Cargo reports success/no-op for an incompatible precise
        # request when the exact current pin is already locked.
        require(denied.returncode==0 and lock.read_text()==before and manifest.read_text()==exact)
        check_locked("1.0.0",old)
        lock.write_text(after)
        stale=run("metadata","--offline","--locked","--format-version","1")
        require(stale.returncode!=0 and lock.read_text()==after and manifest.read_text()==exact)
        require(str(root) not in before+after)
        return {"schema":1,"cargo_sha256":CARGO_SHA,"rustc_sha256":RUSTC_SHA,"cargo_version":"1.101.0",
                 "network_namespace":True,"builds":0,"registry_requests":0,"old_new_locked":2,
                 "repeat_byte_noop":1,"exact_pin_precise_noop":1,"exact_pin_stale_locked_hold":1,"manifest_unchanged":True,
                 "request":{"revision":"a"*40,"group":{"name":"weekly","updates":[{"dep":{
                     "file":"Cargo.toml","manager":"cargo","datasource":"crate","name":PACKAGE,"current":"1.0.0"},
                     "next":"1.1.0"}]},"files":{"Cargo.toml":source,"Cargo.lock":before},
                     "trusted":[{"package":PACKAGE,"version":"1.1.0","previous_checksum":old,"checksum":new,
                           "resolved_dependencies":[],"yanked":False,"crate_base64":base64.b64encode(blob).decode()}]},
                 "expected":{"Cargo.lock":after}}


def reviewed_request(result):
    from copy import deepcopy
    request=deepcopy(result["request"])
    old=receipt_bytes("1.0.0")
    require(sha(old)==request["trusted"][0]["previous_checksum"])
    request["old_archives"]=[{"package":PACKAGE,"version":"1.0.0","checksum":sha(old),
                              "crate_base64":base64.b64encode(old).decode()}]
    return request


def review_binary(binary, result):
    from copy import deepcopy
    counts={"typed_local_branches":0,"typed_stage_checks":0,"typed_restores":0,"rejected_receipts":0}
    for width in ("sha1","sha256"):
        with tempfile.TemporaryDirectory(prefix="renovo-cargo-reviewed-") as temp:
            root=Path(temp)
            project=root/"project"
            home=root/"home"
            project.mkdir()
            home.mkdir()
            env={"HOME":str(home),"PATH":"/usr/bin:/bin","GIT_CONFIG_NOSYSTEM":"1",
                 "GIT_CONFIG_GLOBAL":os.devnull,"GIT_TERMINAL_PROMPT":"0",
                 "GIT_AUTHOR_NAME":"Fixture","GIT_AUTHOR_EMAIL":"fixture@example.invalid",
                 "GIT_COMMITTER_NAME":"Fixture","GIT_COMMITTER_EMAIL":"fixture@example.invalid"}
            def git(*args):
                return subprocess.run(["/usr/bin/git",*args],cwd=project,env=env,
                                      input=b"",capture_output=True,check=True,timeout=15).stdout
            def native(args, data=None, hold=False):
                run=subprocess.run([str(binary),*args],cwd=project,env=env,
                    input=json.dumps(data).encode() if data is not None else b"",
                    capture_output=True,timeout=15)
                if hold:
                    require(run.returncode==1 and not run.stdout)
                    counts["rejected_receipts"]+=1
                    return None
                require(run.returncode==0 and not run.stderr)
                return json.loads(run.stdout)
            request=reviewed_request(result)
            git("init","-q","-b","main","--object-format="+width)
            for path,body in request["files"].items():
                (project/path).write_text(body)
            (project/"src").mkdir()
            (project/"src/lib.rs").write_bytes(b"")
            git("add",".")
            git("commit","-qm","base")
            base=git("rev-parse","HEAD").decode().strip()
            request["revision"]=base
            bad=deepcopy(request)
            bad["old_archives"][0]["crate_base64"]="H4sIAAAA"
            require(native(["verify-cargo-lock-only","weekly",base],request)==result["expected"])
            before=git("show-ref")
            native(["branch-cargo-lock-only","weekly",base],bad,hold=True)
            require(git("show-ref")==before)
            branch=native(["branch-cargo-lock-only","weekly",base],request)
            commit=branch["commit"]
            tree=git("rev-parse",commit+"^{tree}").decode().strip()
            require(git("diff-tree","--no-commit-id","--name-only","-r",base,commit)==b"Cargo.lock\n")
            require(git("show",commit+":Cargo.toml")==request["files"]["Cargo.toml"].encode())
            require(git("show",commit+":Cargo.lock")==result["expected"]["Cargo.lock"].encode())
            counts["typed_local_branches"]+=1
            stage=["stage-check-cargo-lock-only","weekly",base,tree,commit]
            restore=["restore-cargo-lock-only","weekly",base,tree,commit]
            report=native(stage,request)
            require(report["files"]==1 and report["publication_authorized"] is False)
            native(stage,bad,hold=True)
            counts["typed_stage_checks"]+=1
            native(["withdraw-local",base,tree,commit])
            native(restore,bad,hold=True)
            require(git("rev-parse",f"refs/renovo/recovery/{base}/{tree}").decode().strip()==commit)
            require(native(restore,request)["restored"] is True)
            counts["typed_restores"]+=1
            require(native(stage,request)==report)
            retry=native(["branch-cargo-lock-only","weekly",base],request)
            require(retry["created"] is False and retry["commit"]==commit)
            require(git("rev-parse","HEAD").decode().strip()==base and not git("status","--porcelain"))
    return counts


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo",required=True,type=Path)
    parser.add_argument("--rustc",required=True,type=Path)
    parser.add_argument("--capture",type=Path)
    parser.add_argument("--check-capture",type=Path)
    parser.add_argument("--capture-review",type=Path,help="save the same exact source pair with independent old archive receipt")
    parser.add_argument("--review-binary",type=Path,help="optional exact native sealed local lifecycle")
    args=parser.parse_args()
    result=replay(args.cargo.resolve(strict=True),args.rustc.resolve(strict=True))
    if args.check_capture:
        require(json.loads(args.check_capture.read_bytes())==result)
    if args.capture_review:
        request=reviewed_request(result)
        with args.capture_review.open("x",encoding="utf-8") as handle:
            json.dump({"request":request,"expected":result["expected"]},handle,sort_keys=True,indent=2);handle.write("\n")
    if args.capture:
        with args.capture.open("x",encoding="utf-8") as handle:
            json.dump(result,handle,sort_keys=True,indent=2);handle.write("\n")
    if args.review_binary:
        result["native_review"]=review_binary(args.review_binary.resolve(strict=True),result)
    print(json.dumps({k:v for k,v in result.items() if k not in ("request","expected")},sort_keys=True))


if __name__=="__main__":
    main()
