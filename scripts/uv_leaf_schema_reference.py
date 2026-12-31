"""Capture the exact fixed inert uv leaf lock record shape with no install.

Only the checked-in wheel fixture, a fresh local mirror and isolated offline
uv lock are used. No source builds, package import, install, external index or
runtime worker. Output is synthetic manifest/lock text and wheel receipts,
not a general uv solver or publication authorization.
"""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

from compare import load, require
from uv_lock_boundary_oracle import FIXTURE, FIXTURE_SHA, PACKAGE

VERSION="0.13.15"
PINNED_SAMPLE="uv-leaf-schema-v1"
CAPTURE=Path(__file__).resolve().parents[1]/"tests/support/uv_leaf_lock.json"
CAPTURE_SHA="50db5a3df768dc7a155ad5569549626eb8c7f4f26f72d0eaebd4438608ab8967"


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def records(raw, mirror):
    require(sha(raw)==FIXTURE_SHA)
    sample=load(raw)["request"]["trusted"][0]
    require(sample["package"]==PACKAGE and len(sample["old"])==len(sample["new"])==3)
    output={}
    for side,version in (("old","1.0.0"),("new","1.1.0")):
        rows=[]
        for row in sample[side]:
            blob=base64.b64decode(row["data_base64"],validate=True)
            filename=row["filename"]
            require(filename==Path(filename).name and filename.startswith(f"renovo_example_leaf-{version}-")
                    and filename.endswith(".whl") and len(blob)<=64*1024 and
                    sha(blob)==row["sha256"] and row["yanked"] is False)
            prefix=f"renovo_example_leaf-{version}.dist-info/"
            with zipfile.ZipFile(io.BytesIO(blob)) as archive:
                require(len(archive.infolist())==3 and
                        set(archive.namelist())=={prefix+"METADATA",prefix+"WHEEL",prefix+"RECORD"})
                require(all(0<entry.file_size<=4096 for entry in archive.infolist()))
                metadata=archive.read(prefix+"METADATA").decode()
                require(metadata==f"Metadata-Version: 2.1\nName: Renovo.Example__Leaf\nVersion: {version}\n")
            with (mirror/filename).open("xb") as out:
                out.write(blob)
            rows.append({"filename":filename,"sha256":row["sha256"],"size":len(blob)})
        output[side]=rows
    return output


def preflight_version(command, project, env):
    """Report only bounded fixed phase/status; never run without the namespace."""
    try:
        result=subprocess.run(command+["--version"],cwd=project,env=env,capture_output=True,
                              input=b"",timeout=10,check=False)
    except FileNotFoundError:
        raise RuntimeError("uv schema ordinary preflight: launcher_missing") from None
    except subprocess.TimeoutExpired:
        raise RuntimeError("uv schema ordinary preflight: timeout") from None
    except OSError:
        raise RuntimeError("uv schema ordinary preflight: launcher_failed") from None
    if result.returncode:
        message=result.stderr[:4096].lower()
        reason="unclassified"
        if b"unshare:" in message:
            if b"permission denied" in message or b"operation not permitted" in message:
                reason="namespace_unavailable"
            elif b"no such file" in message or b"failed to execute" in message:
                reason="runtime_launch_unavailable"
            else:
                reason="namespace_launcher_failed"
        status=result.returncode if -255<=result.returncode<=255 else 1
        raise RuntimeError(f"uv schema ordinary preflight: {reason}, status={status}") from None
    try:
        version=result.stdout.decode().split()[1]
    except (UnicodeDecodeError, IndexError):
        raise RuntimeError("uv schema ordinary preflight: invalid_version_output") from None
    if version!=VERSION:
        raise RuntimeError("uv schema ordinary preflight: fixed_version_mismatch") from None
    return version


def replay(uv, python, fixture):
    with tempfile.TemporaryDirectory(prefix="renovo-e-uv-schema-") as tmp:
        root=Path(tmp)
        home,mirror,project=(root/x for x in ("home","mirror","project"))
        for path in (home,mirror,project):
            path.mkdir()
        trusted=records(fixture.read_bytes(),mirror)
        mirror_before={p.name:sha(p.read_bytes()) for p in mirror.iterdir()}
        env={"HOME":str(home),"PATH":str(python.parent)+":/usr/bin:/bin",
             "UV_NO_PYTHON_DOWNLOADS":"1","UV_OFFLINE":"1","UV_NO_CONFIG":"1",
             "UV_CACHE_DIR":str(root/"cache"),"GIT_CONFIG_NOSYSTEM":"1",
             "GIT_CONFIG_GLOBAL":os.devnull,"GIT_TERMINAL_PROMPT":"0"}
        command=["/usr/bin/unshare","-Urn","--",str(uv)]
        preflight_version(command,project,env)
        command+=["lock","--offline","--no-index","--find-links","../mirror",
                  "--no-build","--no-managed-python","--no-python-downloads",
                  "--python",str(python),"--no-cache"]

        def run(*args):
            return subprocess.run(command+list(args),cwd=project,env=env,input=b"",
                                  capture_output=True,timeout=20)

        observed=[]
        for side,version in (("old","1.0.0"),("new","1.1.0")):
            manifest=('[project]\nname = "fixture-root"\nversion = "0.1.0"\n'
                      'requires-python = ">=3.12,<3.13"\n'
                      f'dependencies = ["{PACKAGE}=={version}"]\n'
                      '[tool.uv]\npackage = false\n')
            path=project/"pyproject.toml"
            path.write_bytes(manifest.encode())
            lockpath=project/"uv.lock"
            if side=="new":
                before=lockpath.read_bytes()
                stale=run("--locked")
                require(stale.returncode!=0 and b"Requirements" in stale.stderr and
                        lockpath.read_bytes()==before)
            first=run()
            if first.returncode:
                raise AssertionError((first.stdout.decode(errors="replace"),
                                      first.stderr.decode(errors="replace")))
            lock=lockpath.read_bytes()
            repeat=run("--locked")
            require(repeat.returncode==0 and lockpath.read_bytes()==lock and
                    path.read_bytes()==manifest.encode() and not (project/".venv").exists())
            require(str(root).encode() not in lock)
            parsed=tomllib.loads(lock.decode())
            require(len(parsed["package"])==2)
            leaf,=[row for row in parsed["package"] if row["name"]==PACKAGE]
            require(leaf["version"]==version and len(leaf["wheels"])==3)
            require({p.name:sha(p.read_bytes()) for p in mirror.iterdir()}==mirror_before)
            observed.append({"side":side,"manifest":manifest,"lock":lock.decode(),
                             "wheel_receipts":trusted[side]})
        require(observed[0]["lock"]!=observed[1]["lock"])
        return {"schema":1,"fixture":PINNED_SAMPLE,"uv_version":VERSION,
                "cases":observed,"stale_locked_hold":1,"locked_repeats":2,
                "network_namespace":True,"installs":0,"builds":0}



def native(binary,captured,fixture):
    """Match the strict read-only inspector to both exact actual lock captures."""
    sample=load(fixture.read_bytes())["request"]["trusted"][0]
    requests=[]
    for case in captured["cases"]:
        by_name={row["filename"]:row for row in sample[case["side"]]}
        trusted=[{**row,"data_base64":by_name[row["filename"]]["data_base64"]}
                 for row in case["wheel_receipts"]]
        requests.append({"schema":1,"manifest":case["manifest"],"lock":case["lock"],
                         "trusted":trusted})

    def run(value,held=False):
        result=subprocess.run([binary,"inspect-uv-leaf-lock"],env={},
                              input=json.dumps(value).encode(),capture_output=True,timeout=10)
        if held:
            require(result.returncode==1 and not result.stdout)
            return None
        require(result.returncode==0 and not result.stderr)
        return load(result.stdout)

    for case,request in zip(captured["cases"],requests,strict=True):
        lock=tomllib.loads(case["lock"])
        leaf=next(row for row in lock["package"] if row["name"]==PACKAGE)
        expected={"schema":1,"root":"fixture-root","package":PACKAGE,"version":leaf["version"],
                  "manifest_sha256":sha(case["manifest"].encode()),"lock_sha256":sha(case["lock"].encode()),
                  "wheels":3,"lock_wheel_order":[row["path"] for row in leaf["wheels"]],
                  "supplied_receipts_sha256_verified":3,"consistent":True,
                  "lock_hash_bound":False,"portable":False,"source_verified":False,
                  "artifact_verified":False}
        require(run(request)==expected)
    stale=dict(requests[0],manifest=requests[1]["manifest"])
    run(stale,held=True)
    missing=dict(requests[0],trusted=requests[0]["trusted"][:-1])
    run(missing,held=True)
    substituted=dict(requests[0],lock=requests[0]["lock"].replace("../mirror","https://pypi.org/simple"))
    run(substituted,held=True)
    return {"matches":2,"stale_hold":1,"missing_receipt_hold":1,"alternate_source_hold":1}


def native_pair(binary, captured, fixture):
    """Explicit before/after local pair. Receipts remain hash-unbound to lock."""
    from copy import deepcopy
    sample=load(fixture.read_bytes())["request"]["trusted"][0]
    snapshots=[]
    order=[]
    for case in captured["cases"]:
        by_name={row["filename"]:row for row in sample[case["side"]]}
        trusted=[{**row,"data_base64":by_name[row["filename"]]["data_base64"]}
                 for row in case["wheel_receipts"]]
        snapshots.append({"manifest":case["manifest"],"lock":case["lock"],
                          "manifest_sha256":sha(case["manifest"].encode()),
                          "lock_sha256":sha(case["lock"].encode()),"trusted":trusted})
        parsed=tomllib.loads(case["lock"])
        leaf,=[row for row in parsed["package"] if row["name"]==PACKAGE]
        order.append([row["path"] for row in leaf["wheels"]])
    request={"schema":1,"authority":"../mirror","package":PACKAGE,"current":"1.0.0","next":"1.1.0",
             "tool":{"version":"0.13.15","python_version":"3.12.16",
                     "archive_sha256":"58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28",
                     "binary_sha256":"47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4"},
             "original":snapshots[0],"candidate":snapshots[1]}
    def run(value,held=False):
        result=subprocess.run([binary,"review-uv-leaf-lock-pair"],env={},
                              input=json.dumps(value).encode(),capture_output=True,timeout=10)
        if held:
            require(result.returncode==1 and not result.stdout)
            return None
        require(result.returncode==0 and not result.stderr)
        return load(result.stdout)
    require(run(request)=={"schema":1,"authority":"../mirror","root":"fixture-root","package":PACKAGE,
        "current":"1.0.0","next":"1.1.0","original_manifest_sha256":snapshots[0]["manifest_sha256"],
        "original_lock_sha256":snapshots[0]["lock_sha256"],"candidate_manifest_sha256":snapshots[1]["manifest_sha256"],
        "candidate_lock_sha256":snapshots[1]["lock_sha256"],"original_wheel_order":order[0],
        "candidate_wheel_order":order[1],"supplied_receipts_sha256_verified":6,"lock_hashes_bound":0,
        "lock_sizes_bound":0,"consistent":True,"tool_receipt_bound":True,"lock_hash_bound":False,
        "runtime_verified":False,"portable":False,"source_verified":False,"archive_metadata_verified":False,
        "artifact_verified":False,"publication_authorized":False})
    stale=deepcopy(request)
    stale["candidate"]["lock"]=stale["original"]["lock"]
    stale["candidate"]["lock_sha256"]=stale["original"]["lock_sha256"]
    run(stale,held=True)
    missing=deepcopy(request);missing["candidate"]["trusted"].pop();run(missing,held=True)
    reused=deepcopy(request)
    for field in ("data_base64","sha256","size"):
        reused["candidate"]["trusted"][0][field]=reused["original"]["trusted"][0][field]
    run(reused,held=True)
    alternate=deepcopy(request);alternate["authority"]="../other";run(alternate,held=True)
    return {"read_only_pair":1,"supplied_receipts":6,"lock_hashes_bound":0,"lock_sizes_bound":0,
            "stale_hold":1,"missing_receipt_hold":1,"cross_release_reuse_hold":1,
            "alternate_authority_hold":1,"publication_authorized":False}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--uv",type=Path,required=True)
    parser.add_argument("--python",type=Path,required=True)
    parser.add_argument("--fixture",type=Path,default=FIXTURE)
    parser.add_argument("--check-capture",action="store_true",
                        help="compare actual raw synthetic lock bytes to the checked-in capture")
    parser.add_argument("--binary",type=Path,help="also compare the exact native strict read-only inspector")
    parser.add_argument("--review-binary",type=Path,help="also compare the distinct read-only local before/after pair")
    parser.add_argument("--uv-sha256",
                        help="optional complete executable hash for an explicitly fixed local tool")
    args=parser.parse_args()
    python=args.python.absolute()
    require(python.is_file())
    uv=args.uv.resolve(strict=True)
    if args.uv_sha256 is not None:
        require(sha(uv.read_bytes())==args.uv_sha256)
    result=replay(uv,python,args.fixture.resolve(strict=True))
    if args.check_capture:
        raw=CAPTURE.read_bytes()
        require(sha(raw)==CAPTURE_SHA and load(raw)==result)
    if args.binary:
        result["native"]=native(args.binary.resolve(strict=True),result,args.fixture.resolve(strict=True))
    if args.review_binary:
        require(sha(uv.read_bytes())=="47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4")
        interpreter=subprocess.run(["/usr/bin/unshare","-Urn","--",str(python),"-I","-B","-S","-c",
            "import sys; print('.'.join(map(str,sys.version_info[:3])))"],env={},input=b"",capture_output=True,timeout=10,check=True)
        require(interpreter.stdout.strip()==b"3.12.16")
        result["pair_review"]=native_pair(args.review_binary.resolve(strict=True),result,args.fixture.resolve(strict=True))
    print(json.dumps(result,sort_keys=True,indent=2))


if __name__=="__main__":
    main()
