"""Actual fixed Helm solver against a private loopback-only synthetic HTTPS mirror.

No real host networking, external registry, cluster or package scripts. Bring
up only lo inside a brand-new user/network namespace, then exec bwrap with all
caps dropped and an exact private file/host mapping. The trusted Node runtime
serves only three inert charts and the synthetic index. Exact archive byte
comparison is separate from Helm's own lock/solver status.
"""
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

from compare import load,require
from helm_tool_pin import extract, SHA256 as TOOL_ARCHIVE_SHA, FILES as TOOL_FILES
from yarn_classic_frozen_reference import RUNTIME_LIBS
from helm_runtime_reference import digest,row

HOST="charts.example.invalid"
REPO="https://charts.example.invalid:18443/stable"
SERVER=Path(__file__).resolve().with_name("helm_https_mirror_runtime.js")
SETUP=r"""
import fcntl,os,socket,struct,sys
from pathlib import Path
assert os.readlink('/proc/self/ns/net')!=sys.argv[1] and sys.argv[2]=='/usr/bin/bwrap'
def interfaces():
    return [line.split(':',1)[0].strip() for line in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in line]
def routes():
    return Path('/proc/net/route').read_text().splitlines()[1:]
assert interfaces()==['lo'] and not routes()
caps=int(next(line.split(':',1)[1].strip() for line in Path('/proc/self/status').read_text().splitlines() if line.startswith('CapEff:')),16)
assert caps&(1<<12)
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as fd:
    request=struct.pack('16sH22x',b'lo',0)
    old=struct.unpack_from('H',fcntl.ioctl(fd,0x8913,request),16)[0]
    fcntl.ioctl(fd,0x8914,struct.pack('16sH22x',b'lo',old|1))
    fresh=struct.unpack_from('H',fcntl.ioctl(fd,0x8913,request),16)[0]
    assert fresh&1
assert interfaces()==['lo'] and not routes()
# Same private namespace thereafter; bwrap drops every capability.
os.execv(sys.argv[2],sys.argv[2:])
"""


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def inert_chart(name,version,*,different=False):
    payload=f"apiVersion: v2\nname: {name}\nversion: {version}\n".encode()
    raw=io.BytesIO()
    with tarfile.open(fileobj=raw,mode="w",format=tarfile.USTAR_FORMAT) as tar:
        data=[("Chart.yaml",payload)]
        if different:
            data.append(("values.yaml",b"# different inert fixture bytes\n"))
        for filename,contents in data:
            entry=tarfile.TarInfo(f"{name}/{filename}")
            entry.size=len(contents)
            entry.mode=0o644
            tar.addfile(entry,io.BytesIO(contents))
    result=gzip.compress(raw.getvalue(),mtime=0)
    return result[:9]+b"\x03"+result[10:]


def mirror_files(mirror):
    mirror.mkdir()
    rows=[]
    for name,versions in (("fixture-a",("1.1.0","1.0.0")),("fixture-b",("2.0.1",))):
        rows.append(f"  {name}:\n")
        for version in versions:
            filename=f"{name}-{version}.tgz"
            blob=inert_chart(name,version)
            (mirror/filename).write_bytes(blob)
            rows.append(f"  - apiVersion: v2\n    name: {name}\n    version: {version}\n"
                        f"    urls:\n    - {REPO}/{filename}\n    digest: {sha(blob)}\n"
                        '    created: "2022-01-20T17:48:47Z"\n')
    (mirror/"index.yaml").write_text("apiVersion: v1\nentries:\n"+"".join(rows)
                                    +'generated: "2022-01-20T17:48:47Z"\n')
    (mirror/"wrong-hash.tgz").write_bytes(inert_chart("fixture-a","1.1.0",different=True))
    require(sha((mirror/"wrong-hash.tgz").read_bytes())!=sha((mirror/"fixture-a-1.1.0.tgz").read_bytes()))


def synthetic_tls(tls):
    tls.mkdir(mode=0o700)
    # Only synthetic short-lived test key/certificate, no user account or
    # external CA, no real hostname. Helm and Node validate this exact CA.
    command=["/usr/bin/openssl","req","-x509","-newkey","ec","-pkeyopt","ec_paramgen_curve:P-256",
             "-nodes","-days","1","-subj",f"/CN={HOST}","-addext",f"subjectAltName=DNS:{HOST}",
             "-addext","basicConstraints=critical,CA:TRUE",
             "-addext","keyUsage=critical,digitalSignature,keyCertSign",
             "-keyout",str(tls/"key.pem"),"-out",str(tls/"cert.pem")]
    subprocess.run(command,cwd=tls,env={},input=b"",capture_output=True,check=True,timeout=10)
    (tls/"key.pem").chmod(0o400)
    (tls/"cert.pem").chmod(0o400)


def sandbox(tool,node,private):
    fixture=private/"fixture"
    fixture.mkdir()
    for name in ("home","config","cache","cache/repository","data"):
        (fixture/name).mkdir()
    (fixture/"config/repositories.yaml").write_text("apiVersion: v1\nrepositories: []\n")
    (fixture/"config/registry.json").write_text('{"auths":{}}\n')
    hosts=private/"hosts"
    hosts.write_text("127.0.0.1 charts.example.invalid\n")
    mirror=private/"mirror"
    mirror_files(mirror)
    tls=private/"tls"
    synthetic_tls(tls)
    namespaces=[os.readlink(f"/proc/self/ns/{name}") for name in ("net","mnt","pid")]
    command=["/usr/bin/unshare","-Urn","--","/usr/bin/python3","-I","-c",SETUP,namespaces[0],
             "/usr/bin/bwrap","--unshare-user","--disable-userns","--assert-userns-disabled",
             "--unshare-pid","--unshare-ipc","--unshare-uts","--unshare-cgroup-try","--share-net",
             "--die-with-parent","--new-session","--cap-drop","ALL","--clearenv",
             "--proc","/proc","--dev","/dev","--tmpfs","/tmp",
             "--ro-bind",str(tool),"/tool","--ro-bind",str(node),"/runtime/node",
             "--ro-bind",str(SERVER),"/probe.js","--ro-bind",str(mirror),"/mirror",
             "--ro-bind",str(tls),"/tls","--ro-bind",str(hosts),"/etc/hosts",
             "--bind",str(fixture),"/fixture"]
    for library in RUNTIME_LIBS:
        command.extend(("--ro-bind",library,library))
    environment={"PATH":"/tool:/runtime","HOME":"/fixture/home","USER":"fixture",
                 "XDG_CACHE_HOME":"/fixture/cache","XDG_CONFIG_HOME":"/fixture/config",
                 "XDG_DATA_HOME":"/fixture/data","HELM_CACHE_HOME":"/fixture/cache",
                 "HELM_CONFIG_HOME":"/fixture/config","HELM_DATA_HOME":"/fixture/data",
                 "HELM_REPOSITORY_CONFIG":"/fixture/config/repositories.yaml",
                 "HELM_REPOSITORY_CACHE":"/fixture/cache/repository",
                 "HELM_REGISTRY_CONFIG":"/fixture/config/registry.json",
                 "KUBECONFIG":"/fixture/config/no-kubeconfig","TMPDIR":"/tmp","GODEBUG":"netdns=go"}
    for name,value in environment.items():
        command.extend(("--setenv",name,value))
    command.extend(("--remount-ro","/","--chdir","/fixture","/runtime/node","/probe.js",*namespaces))
    result=subprocess.run(command,cwd=private,env={},input=b"",capture_output=True,timeout=75)
    if result.returncode:
        raise AssertionError(("isolated private HTTPS gate",result.stdout.decode(errors="replace"),
                              result.stderr.decode(errors="replace")))
    require(not result.stderr)
    report=load(result.stdout)
    require(report["private_tls_preflight"]==1 and report["repo_add"]==1 and
            report["updates"]==2 and report["locked_builds"]==2 and
            report["exact_archive_sets"]==4 and report["stale_digest_hold"]==1 and
            report["stale_network_requests"]==0 and report["external_registry_requests"]==0
            and report["cluster_actions"]==0)
    return fixture,report


def native_check(binary,fixture):
    # Low port 443 was denied in the no-capability namespace. The actual
    # private solver uses unprivileged 18443, expressly outside the current
    # strict native inspector's no-explicit-port local scope. Keep that
    # conservative authority boundary; do not turn runtime success into
    # an unsupported native acceptance claim.
    for label in ("old","new"):
        chart=(fixture/f"{label}-chart.yaml").read_text()
        lock=(fixture/f"{label}-lock.yaml").read_text()
        actual=subprocess.run([binary,"inspect-helm-chart-lock"],cwd=fixture,env={},
            input=json.dumps({"schema":1,"chart":chart,"lock":lock}).encode(),
            capture_output=True,timeout=10)
        require(actual.returncode==1 and not actual.stdout)
    return {"explicit_port_hold":2,"native_artifact_authority":False}



def paired_capture(fixture,mirror):
    """Exact actual lock pair with independently known synthetic index/bytes.

    The solver runtime was genuinely exercised by this comparator; the
    native wire tool/metadata fields only identify supervisor evidence.
    """
    def snapshot(label):
        chart=(fixture/f"{label}-chart.yaml").read_text()
        lock=(fixture/f"{label}-lock.yaml").read_text()
        return {"chart":chart,"lock":lock,"chart_sha256":sha(chart.encode()),
                "lock_sha256":sha(lock.encode())}

    def receipt(name,version):
        filename=f"{name}-{version}.tgz"
        blob=(mirror/filename).read_bytes()
        return {"chart_name":name,"version":version,"repository":REPO,
                "archive_url":f"{REPO}/{filename}","filename":filename,
                "sha256":sha(blob),"size":len(blob),"metadata_leaf_attested":True,
                "tgz_base64":base64.b64encode(blob).decode()}

    index=(mirror/"index.yaml").read_text()
    return {"schema":1,"authority":REPO,
            "tool":{"version":"3.19.0","archive_sha256":TOOL_ARCHIVE_SHA,
                    "binary_sha256":TOOL_FILES["linux-amd64/helm"][1]},
            "index":{"repository":REPO,"text":index,"sha256":sha(index.encode())},
            "original":snapshot("old"),"candidate":snapshot("new"),
            "updates":[{"package":"fixture-a","current":"1.0.0","next":"1.1.0"}],
            "trusted":[{"package":"fixture-a","old":receipt("fixture-a","1.0.0"),
                        "new":receipt("fixture-a","1.1.0")},
                       {"package":"fixture-b","old":receipt("fixture-b","2.0.1"),
                        "new":receipt("fixture-b","2.0.1")}]}


def native_pair(binary,fixture,request,mirror):
    from copy import deepcopy

    def run(value,held=False):
        command=subprocess.run([binary,"review-helm-chart-lock-pair"],cwd=fixture,env={},
                               input=json.dumps(value).encode(),capture_output=True,timeout=10)
        if held:
            require(command.returncode==1 and not command.stdout)
            return None
        require(command.returncode==0 and not command.stderr)
        return load(command.stdout)

    old=[row("fixture-a","1.0.0",REPO),row("fixture-b","2.0.1",REPO)]
    new=[row("fixture-a","1.1.0",REPO),old[1]]
    expected={"schema":1,"authority":REPO,"index_sha256":request["index"]["sha256"],
              "original_chart_sha256":request["original"]["chart_sha256"],
              "original_lock_sha256":request["original"]["lock_sha256"],
              "candidate_chart_sha256":request["candidate"]["chart_sha256"],
              "candidate_lock_sha256":request["candidate"]["lock_sha256"],
              "original_dependency_digest":digest(old,old),"candidate_dependency_digest":digest(new,new),
              "dependencies":2,"updates":1,"index_releases":3,
              "supplied_archive_receipts_sha256_verified":4,"consistent":True,
              "tool_receipt_bound":True,"runtime_verified":False,"source_verified":False,
              "archive_metadata_verified":False,"artifact_verified":False,
              "publication_authorized":False}
    require(run(request)==expected)
    for filename in ("wrong-hash.tgz","fixture-a-1.0.0.tgz"):
        modified=deepcopy(request)
        blob=(mirror/filename).read_bytes()
        modified["trusted"][0]["new"]["tgz_base64"]=base64.b64encode(blob).decode()
        modified["trusted"][0]["new"]["size"]=len(blob)
        # Keep the independently approved target index/receipt digest;
        # altering actual archive bytes cannot borrow its authority.
        run(modified,held=True)
    stale=deepcopy(request)
    stale["candidate"]["lock"]=stale["original"]["lock"]
    stale["candidate"]["lock_sha256"]=stale["original"]["lock_sha256"]
    run(stale,held=True)
    missing=deepcopy(request)
    missing["trusted"].pop()
    run(missing,held=True)
    return {"paired_read_only_consistent":1,"wrong_archive_hash_or_version_hold":2,
            "stale_lock_hold":1,"missing_receipt_hold":1,"publication_authorized":False}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--node",type=Path,required=True)
    parser.add_argument("--binary",type=Path,
                        help="also confirm existing standalone inspector holds explicit port")
    parser.add_argument("--capture",type=Path,help="save one actual synthetic pair request to a new file")
    parser.add_argument("--review-binary",type=Path,
                        help="also verify separate explicit-HTTPS-authority read-only pair review")
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-helm-https-mirror-") as tmp:
        root=Path(tmp)
        tool=root/"tool"
        pin=extract(args.archive,tool)
        fixture,report=sandbox(tool,args.node.resolve(strict=True),root)
        report["tool"]=pin["binary_sha256"]
        if args.binary:
            report["native"]=native_check(args.binary.resolve(strict=True),fixture)
        if args.capture or args.review_binary:
            request=paired_capture(fixture,root/"mirror")
            if args.capture:
                with args.capture.open("x",encoding="utf-8") as handle:
                    json.dump(request,handle,indent=2,sort_keys=True)
                    handle.write("\n")
            if args.review_binary:
                report["review"]=native_pair(args.review_binary.resolve(strict=True),fixture,request,root/"mirror")
        print(json.dumps(report,sort_keys=True))


if __name__=="__main__":
    main()
