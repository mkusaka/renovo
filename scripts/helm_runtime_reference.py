"""Fixed Helm 3.19.0 actual local and HTTPS digest-precondition probes.

The static Helm binary is verified/extracted from the exact official archive,
then runs in a private mount, network, PID and user namespace over synthetic
inert charts. Local file-only update/build acceptance is distinct from HTTPS
digest validation that deliberately stops at missing repository; neither is
a general registry solver, cluster action, or publication authorization.
"""
import argparse
import hashlib
import gzip
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

from compare import load, require
from helm_tool_pin import extract
from yarn_classic_frozen_reference import RUNTIME_LIBS

VERSION = "3.19.0"
PROBE = r"""
const fs=require('node:fs');
const check=ok=>{if(!ok) throw Error('isolation preflight failed');};
check(process.version==='v24.22.3');
for(const p of ['/workspace','/home','/etc','/root','/var']) check(!fs.existsSync(p));
const allowed=['PATH','HOME','USER','XDG_CACHE_HOME','XDG_CONFIG_HOME','XDG_DATA_HOME',
               'HELM_CACHE_HOME','HELM_CONFIG_HOME','HELM_DATA_HOME','HELM_REPOSITORY_CONFIG',
               'HELM_REPOSITORY_CACHE','HELM_REGISTRY_CONFIG','KUBECONFIG','TMPDIR','PWD'];
check(Object.keys(process.env).every(x=>allowed.includes(x)));
check(process.env.HOME==='/fixture/home' && process.env.PATH==='/tool:/runtime');
const status=fs.readFileSync('/proc/self/status','utf8');
check(/^CapEff:\s*0+$/m.test(status)&&/^NoNewPrivs:\s*1$/m.test(status));
const dev=fs.readFileSync('/proc/net/dev','utf8').split('\n').slice(2)
  .filter(Boolean).map(line=>line.split(':')[0].trim());
check(dev.length===1&&dev[0]==='lo');
check(fs.readFileSync('/proc/net/route','utf8').trim().split('\n').filter(Boolean).length<=1);
for(const p of ['/tool/helm','/runtime/node','/lib64/ld-linux-x86-64.so.2']){
  try{const fd=fs.openSync(p,'r+');fs.closeSync(fd);check(false);}
  catch(e){check(['EROFS','EACCES','EPERM','ETXTBSY'].includes(e.code));}
}
const marker='/fixture/probe';
fs.writeFileSync(marker,'private',{flag:'wx'});fs.unlinkSync(marker);
console.log(JSON.stringify(Object.fromEntries(['net','mnt','pid'].map(k=>
  [k,fs.readlinkSync('/proc/self/ns/'+k)]))));
"""


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def digest(req,lock):
    return "sha256:"+sha(json.dumps([req,lock],separators=(",",":"),ensure_ascii=False).encode())


def sandbox(tool,node,fixture):
    command=["/usr/bin/unshare","-Urn","--","/usr/bin/bwrap","--unshare-user",
             "--disable-userns","--assert-userns-disabled","--unshare-pid",
             "--unshare-ipc","--unshare-uts","--unshare-cgroup-try","--share-net",
             "--die-with-parent","--new-session","--cap-drop","ALL","--clearenv",
             "--proc","/proc","--dev","/dev","--tmpfs","/tmp",
             "--ro-bind",str(tool),"/tool","--ro-bind",str(node),"/runtime/node",
             "--bind",str(fixture),"/fixture"]
    for library in RUNTIME_LIBS:
        command.extend(("--ro-bind",library,library))
    env={"PATH":"/tool:/runtime","HOME":"/fixture/home","USER":"fixture",
         "XDG_CACHE_HOME":"/fixture/cache","XDG_CONFIG_HOME":"/fixture/config",
         "XDG_DATA_HOME":"/fixture/data","HELM_CACHE_HOME":"/fixture/cache",
         "HELM_CONFIG_HOME":"/fixture/config","HELM_DATA_HOME":"/fixture/data",
         "HELM_REPOSITORY_CONFIG":"/fixture/config/repositories.yaml",
         "HELM_REPOSITORY_CACHE":"/fixture/cache/repository",
         "HELM_REGISTRY_CONFIG":"/fixture/config/registry.json",
         "KUBECONFIG":"/fixture/config/no-kubeconfig","TMPDIR":"/tmp"}
    for name,value in env.items():
        command.extend(("--setenv",name,value))
    command.extend(("--remount-ro","/","--chdir","/fixture"))
    probe=subprocess.run(command+["/runtime/node","-e",PROBE],cwd=fixture,env={},input=b"",
                         capture_output=True,timeout=10)
    if probe.returncode:
        raise AssertionError(("isolation preflight",probe.stdout.decode(errors="replace"),
                              probe.stderr.decode(errors="replace")))
    observed=load(probe.stdout)
    require(set(observed)=={"net","mnt","pid"} and all(
        observed[key]!=os.readlink(f"/proc/self/ns/{key}") for key in observed))
    return command+["/tool/helm"]


def prepare(fixture):
    fixture.mkdir()
    for name in ("home","config","cache","cache/repository","data"):
        (fixture/name).mkdir()
    (fixture/"config/repositories.yaml").write_bytes(b"apiVersion: v1\nrepositories: []\n")
    (fixture/"config/registry.json").write_bytes(b'{"auths":{}}\n')


def row(name,version,repository):
    # Dict insertion order is the pinned Go struct order for this subset.
    return {"name":name,"version":version,"repository":repository}


def chart_text(name,version,dependencies=None):
    result=f"apiVersion: v2\nname: {name}\nversion: {version}\n"
    if dependencies:
        result+="dependencies:\n"
        for dep in dependencies:
            result+=(f'  - name: {dep["name"]}\n    version: {dep["version"]}\n'
                     f'    repository: {dep["repository"]}\n')
    return result


def lock_text(rows,claimed):
    result="dependencies:\n"
    for dep in rows:
        result+=(f'- name: {dep["name"]}\n  repository: {dep["repository"]}\n'
                 f'  version: {dep["version"]}\n')
    return result+f'digest: {claimed}\ngenerated: "2022-01-20T17:48:47.610371241+01:00"\n'


def parse_lock(data):
    # This comparator parses only the exact inert lock shape emitted by
    # this one actual runtime, not arbitrary YAML. Check ordered rows.
    rows=[]
    claimed=generated=None
    lines=data.decode().splitlines()
    require(lines and lines.pop(0)=="dependencies:")
    for value in lines:
        if value.startswith("- name: "):
            require(claimed is None and generated is None)
            rows.append({"name":value.removeprefix("- name: ")})
        elif value.startswith("  "):
            key,text=value[2:].split(": ",1)
            require(claimed is None and generated is None and rows and
                    key in ("repository","version") and key not in rows[-1])
            rows[-1][key]=text
        elif value.startswith("digest: "):
            require(claimed is None)
            claimed=value.removeprefix("digest: ")
        elif value.startswith("generated: "):
            require(claimed is not None and generated is None)
            generated=value.removeprefix("generated: ")
            require(generated.startswith('"') and generated.endswith('"'))
        else:
            raise ValueError("unsupported fixed Helm lock record")
    require(rows and claimed is not None and generated is not None
            and all(set(v)=={"name","repository","version"} for v in rows))
    return [row(v["name"],v["version"],v["repository"]) for v in rows],claimed


def run(command,*args):
    return subprocess.run(command+list(args),env={},input=b"",capture_output=True,timeout=20)


def succeeded(result):
    if result.returncode:
        raise AssertionError((result.returncode,result.stdout.decode(errors="replace"),
                              result.stderr.decode(errors="replace")))


def archived_chart(directory,version):
    expected=f"fixture-leaf-{version}.tgz"
    require({p.name for p in directory.iterdir()}=={expected})
    path=directory/expected
    require(path.is_file() and not path.is_symlink())
    blob=path.read_bytes()
    require(0<len(blob)<1024*1024)
    seen=set()
    meta=None
    # Read the actual Go gzip member through Python's gzip reader (its
    # tarfile streaming gzip header parser does not handle this header).
    with gzip.GzipFile(fileobj=io.BytesIO(blob),mode="rb") as archive:
        expanded=archive.read(1024*1024+1)
    require(0<len(expanded)<=1024*1024)
    with tarfile.open(fileobj=io.BytesIO(expanded),mode="r:") as tar:
        for entry in tar:
            require(entry.name not in seen and entry.name in ("fixture-leaf","fixture-leaf/Chart.yaml"))
            seen.add(entry.name)
            if entry.name=="fixture-leaf":
                require(entry.isdir() and entry.size==0)
            else:
                require(entry.isreg() and not entry.sparse and 0<entry.size<4096)
                handle=tar.extractfile(entry)
                require(handle is not None)
                payload=handle.read(entry.size+1)
                require(len(payload)==entry.size)
                pairs=[line.split(": ",1) for line in payload.decode().splitlines()]
                require(all(len(pair)==2 for pair in pairs) and
                        len({pair[0] for pair in pairs})==len(pairs))
                meta=dict(pairs)
    require(meta in ({"apiVersion":"v2","name":"fixture-leaf","version":version},
                     {"apiVersion":"v2","name":"fixture-leaf","version":version,"type":"application"}))
    return sha(blob)


def local_probes(tool,node,base):
    prepare(base)
    command=sandbox(tool,node,base)
    checked=run(command,"version","--short")
    succeeded(checked)
    require(checked.stdout.decode().strip().startswith("v"+VERSION+"+"))
    root,leaf=(base/x for x in ("root","leaf"))
    root.mkdir();leaf.mkdir()
    originals=[]
    for version in ("1.0.0","1.1.0"):
        req=[row("fixture-leaf",version,"file://../leaf")]
        chart=chart_text("fixture-root","0.1.0",req).encode()
        (root/"Chart.yaml").write_bytes(chart)
        if version=="1.1.0":
            stale=run(command,"dependency","build","--skip-refresh","/fixture/root")
            require(stale.returncode!=0 and b"out of sync" in stale.stderr and
                    (root/"Chart.lock").read_bytes()==originals[-1][0])
            require(archived_chart(root/"charts","1.0.0")==originals[-1][1])
        (leaf/"Chart.yaml").write_bytes(chart_text("fixture-leaf",version).encode())
        succeeded(run(command,"dependency","update","--skip-refresh","/fixture/root"))
        raw=(root/"Chart.lock").read_bytes()
        rows,actual=parse_lock(raw)
        require(rows==req and actual==digest(req,rows) and (root/"Chart.yaml").read_bytes()==chart)
        archive=archived_chart(root/"charts",version)
        succeeded(run(command,"dependency","build","--skip-refresh","/fixture/root"))
        require((root/"Chart.lock").read_bytes()==raw and (root/"Chart.yaml").read_bytes()==chart)
        repeated=archived_chart(root/"charts",version)
        originals.append((raw,repeated))
        if version=="1.0.0":
            first_repeat_identical=(archive==repeated)
        else:
            second_repeat_identical=(archive==repeated)
    return {"file_only_updates":2,"file_only_builds":2,"stale_digest_hold":1,
            "lock_bytes_unchanged_repeats":2,
            "archive_byte_identical_repeats":int(first_repeat_identical)+int(second_repeat_identical),
            "archive_metadata_exact_repeats":2,"native_admitted_local_repository":False}


def https_preconditions(tool,node,base,binary=None):
    prepare(base)
    command=sandbox(tool,node,base)
    root=base/"root"
    root.mkdir()
    req=[row("fixture-a","1.0.0","https://charts.example.invalid/stable"),
         row("fixture-b","2.0.1","https://charts.example.invalid/stable")]
    assert digest(req,req)=="sha256:8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b"
    chart=chart_text("fixture-root","0.1.0",req)
    lock=lock_text(req,digest(req,req))
    (root/"Chart.yaml").write_bytes(chart.encode())
    (root/"Chart.lock").write_bytes(lock.encode())
    valid=run(command,"dependency","build","--skip-refresh","/fixture/root")
    diagnostic=(valid.stdout+valid.stderr).decode(errors="replace")
    require(valid.returncode!=0 and "no repository definition" in diagnostic.lower()
            and "https://charts.example.invalid/stable" in diagnostic
            and "out of sync" not in diagnostic)
    require((root/"Chart.yaml").read_bytes()==chart.encode()
            and (root/"Chart.lock").read_bytes()==lock.encode() and not (root/"charts").exists())
    stale=lock.replace(digest(req,req),"sha256:"+"0"*64)
    (root/"Chart.lock").write_bytes(stale.encode())
    invalid=run(command,"dependency","build","--skip-refresh","/fixture/root")
    diagnostic=(invalid.stdout+invalid.stderr).decode(errors="replace")
    require(invalid.returncode!=0 and "out of sync" in diagnostic
            and "no repository definition" not in diagnostic.lower())
    require((root/"Chart.yaml").read_bytes()==chart.encode() and (root/"Chart.lock").read_bytes()==stale.encode()
            and not (root/"charts").exists())
    native=None
    if binary is not None:
        def inspect(chart,lock,held=False):
            outcome=subprocess.run([binary,"inspect-helm-chart-lock"],cwd=root,env={},
                input=json.dumps({"schema":1,"chart":chart,"lock":lock}).encode(),
                capture_output=True,timeout=10)
            if held:
                require(outcome.returncode==1 and not outcome.stdout)
                return None
            require(outcome.returncode==0 and not outcome.stderr)
            return load(outcome.stdout)
        report=inspect(chart,lock)
        require(report=={"schema":1,"dependencies":2,"chart_sha256":sha(chart.encode()),
                         "lock_sha256":sha(lock.encode()),"digest":digest(req,req),
                         "consistent":True,"artifact_verified":False})
        inspect(chart,stale,held=True)
        local=[row("fixture-leaf","1.0.0","file://../leaf")]
        inspect(chart_text("fixture-root","0.1.0",local),lock_text(local,digest(local,local)),held=True)
        native={"consistent":1,"stale_hold":1,"local_authority_hold":1}
    return {"https_digest_accepted_before_missing_repo":1,"https_stale_digest_hold":1,
            "https_solver_success":0,"native":native}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--node",type=Path,required=True)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-helm-runtime-reference-") as tmp:
        private=Path(tmp)
        tool=private/"tool"
        pin=extract(args.archive,tool)
        node=args.node.resolve(strict=True)
        binary=args.binary.resolve(strict=True) if args.binary else None
        local=local_probes(tool,node,private/"local")
        preconditions=https_preconditions(tool,node,private/"https",binary)
        print(json.dumps({"helm":VERSION,"tool":pin["binary_sha256"],"local":local,
                          "https":preconditions,"isolation_preflights":2,
                          "external_registry_requests":0,"cluster_actions":0},sort_keys=True))


if __name__=="__main__":
    main()
