"""Audit the pinned npm manager as a disposable v1 peer. Synthetic data only."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from compare import load, require
from groups_oracle import verify


PROBE = r"""
import {readFileSync, writeFileSync} from 'node:fs';
const limit=16<<20;
const frame=readFileSync(0);
if(frame.length>limit)process.exit(1);
const {id,min_schema,max_schema,request}=JSON.parse(frame);
if(!Number.isSafeInteger(id)||id<=0||min_schema!==1||max_schema!==1)process.exit(1);
const {op}=request;
function check(ok){if(!ok)throw Error('rejected')}
async function respond(){
  if(op==='describe')return {op,operations:['describe','extract','edit','releases'],max_bytes:limit};
  if(op==='releases'){
    check(request.datasource==='npm');
    const {versions}=JSON.parse(request.body);
    check(versions && typeof versions==='object' && !Array.isArray(versions));
    return {op,versions:Object.keys(versions).sort()};
  }
  check(op==='extract'||op==='edit');
  const file=op==='extract'?request.file:request.update.dep.file;
  check(file==='package.json');
  const parsed=JSON.parse(request.contents);
  check(Object.keys(parsed).every(k=>['dependencies','devDependencies'].includes(k)));
  const {extractPackageJson}=await import('./lib/modules/manager/npm/extract/common/package-file.ts');
  const {deps}=extractPackageJson(parsed,file);
  const dependencies=deps.map(d=>{
    d.packageName ??= d.depName;
    check(d.datasource==='npm' && d.packageName===d.depName && typeof d.currentValue==='string');
    return {file,name:d.packageName,current:d.currentValue,datasource:'npm',manager:'npm'};
  });
  if(op==='extract')return {op,dependencies};
  const {dep,next}=request.update;
  const matches=dependencies.flatMap((d,i)=>Object.entries(d).every(([k,v])=>dep[k]===v)?[i]:[]);
  check(matches.length===1 && typeof next==='string');
  const {updateDependency}=await import('./lib/modules/manager/npm/update/dependency/index.ts');
  const contents=updateDependency({fileContent:request.contents,packageFile:file,
      upgrade:{...deps[matches[0]],newValue:next}});
  check(typeof contents==='string');
  return {op,contents};
}
let result;
try{result={Ok:await respond()}}catch{result={Err:'rejected'}}
const out=JSON.stringify({schema:1,id,result});
if(Buffer.byteLength(out)>limit)process.exit(1);
writeFileSync(1,out);
"""


def launcher(root, peer):
    node = shutil.which("node")
    require(node and Path(node).is_absolute())
    # All paths are selected by the operator. No shell or repository settings.
    args = [node, "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE]
    peer.write_text(f"""#!/usr/bin/python3 -IS
import os, sys
if sys.argv[1:] != ['provider']:
    sys.exit(1)
os.chdir({str(root)!r})
args = {args!r}
os.execve(args[0], args, {{'RENOVATE_X_IGNORE_RE2':'true', 'LOG_LEVEL':'fatal'}})
""")
    peer.chmod(0o500)


def run(root, binary):
    verify(root)
    fixture = Path(__file__).resolve().parents[1] / "fixtures/oracle/groups.snapshot.json"
    with tempfile.TemporaryDirectory() as directory:
        peer = Path(directory) / "peer"
        launcher(root, peer)
        result = subprocess.run([binary, "check-provider", peer], input=fixture.read_bytes(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=1, dependencies=5, groups=2, edits=4,
                               custom_dependencies=0))
        def exchange(request):
            data = json.dumps(dict(id=77, min_schema=1, max_schema=1, request=request)).encode()
            proc = subprocess.run([peer, "provider"], cwd=directory, input=data,
                                  capture_output=True, env={}, timeout=60, check=True)
            msg = load(proc.stdout)
            require(msg == dict(schema=1, id=77, result=msg["result"]))
            return msg["result"]

        page = json.dumps({"versions": {"1.1.0": {}, "1.0.0": {}}})
        require(exchange(dict(op="releases", datasource="npm", body=page))
                == {"Ok": dict(op="releases", versions=["1.0.0", "1.1.0"])})
        dep = dict(name="alpha", manager="npm", datasource="npm", file="package.json", current="0.1.0")
        original = load(fixture.read_bytes())["files"]["package.json"]
        require(exchange(dict(op="edit", contents=original, update=dict(dep=dep, next="1.1.0")))
                == {"Err": "rejected"})
        return dict(report, stale_edits_held=1, metadata_versions=2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root.resolve(strict=True), args.binary.resolve(strict=True))))
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Pinned Renovate peer comparison failed")


if __name__ == "__main__":
    main()
