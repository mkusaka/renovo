"""Observe the fixed standalone Yarn highest step on copied original pin locks.

This is not original upstream's full post-update install, native receipt
admission, runtime verification, or authorization to publish.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from yarn_deduplicate_tool_reference import extract_verified, pins, run_tool

NODE_SHA = "a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01"
RECEIPTS_SHA = "5dd7d770055843cff188e55b729e4d760722d0137299d16b228ca2cb74bf78ce"
REPORT_SHA = "08769a498a1cd1eb169c952b8afcefe835f6ff22991de5837d14b520138a2347"


def require(condition,message):
    if not condition:
        raise ValueError(message)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def text_sha(text):
    return sha(text.encode())


def graph(binary,manifest,lock):
    request={"schema":1,"manifest":manifest,"lock":lock}
    run=subprocess.run([str(binary),"verify-yarn-graph"],env={},input=json.dumps(request).encode(),
                       capture_output=True,timeout=10)
    require(run.returncode in (0,1),"unexpected native status")
    return {"status":run.returncode,"report":json.loads(run.stdout) if run.returncode==0 else None}


def preflight():
    host=os.readlink("/proc/self/ns/net")
    run=subprocess.run(["/usr/bin/unshare","-Urn","--","/usr/bin/python3","-I","-c",
        "import os;from pathlib import Path;assert os.readlink('/proc/self/ns/net')!=os.environ['HOST_NET'];"
        "assert [x.split(':')[0].strip() for x in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in x]==['lo'];"
        "assert len(Path('/proc/net/route').read_text().splitlines())<=1"],
        env={"HOST_NET":host},capture_output=True,timeout=10)
    require(run.returncode==0,"private network preflight unavailable")


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipts",type=Path,required=True)
    parser.add_argument("--report",type=Path,required=True)
    parser.add_argument("--archives",type=Path,required=True)
    parser.add_argument("--node",type=Path,required=True)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--capture",type=Path)
    parser.add_argument("--check-capture",type=Path,help="compare fixed ordinary observations without duplicating raw no-op lock bytes")
    args=parser.parse_args()
    raw=args.receipts.read_bytes()
    source=args.report.read_bytes()
    require(sha(raw)==RECEIPTS_SHA and sha(source)==REPORT_SHA,"fixed original pin receipt mismatch")
    node=args.node.resolve(strict=True)
    require(sha(node.read_bytes())==NODE_SHA,"unexpected fixed Node runtime")
    binary=args.binary.resolve(strict=True)
    native_report=json.loads(source)
    expected={row["branch"]:row for row in native_report["results"] if row["project"]=="eslint-plugin-with-tsc-error"}
    preflight()
    output=[]
    with tempfile.TemporaryDirectory(prefix="renovo-original-yarn-dedupe-") as tmp:
        work=Path(tmp)
        tool=work/"tool"
        modules=tool/"node_modules"
        for package in pins():
            extract_verified(package,args.archives.resolve(strict=True),modules)
        cli=modules/"yarn-deduplicate/dist/cli.js"
        for index,row in enumerate(json.loads(raw)):
            if row["project"]!="eslint-plugin-with-tsc-error":
                continue
            branch=row["branch"]
            manifest=row["candidate"]["candidate_manifest"]
            lock=row["candidate"]["candidate_lock"]
            fixed=expected.pop(branch)
            require(text_sha(manifest)==fixed["candidate_manifest_sha256"]
                    and text_sha(lock)==fixed["candidate_lock_sha256"],"projected exact candidate mismatch")
            before=graph(binary,manifest,lock)
            actual,repeat,status=run_tool(node,cli,tool,work/f"branch-{index}",lock)
            require(status==0 and actual is not None and repeat is not None,"fixed standalone tool did not complete")
            require(actual==repeat,"standalone repeat bytes changed")
            after=graph(binary,manifest,actual)
            require(before["status"]==after["status"]==0 and before["report"]==after["report"],
                    "ordinary structural graph comparison differs")
            output.append(dict(branch=branch,manifest_sha256=text_sha(manifest),pin_lock_sha256=text_sha(lock),
                standalone_lock_sha256=text_sha(actual),repeat_same=True,changed=lock!=actual,
                native_graph_before=before,native_graph_after=after,standalone_lock=actual,
                standalone_only=True,package_installation=False,actual_registry_verified=False,
                source_post_update_complete=False,remote_authorized=False))
    require(not expected and len(output)==2,"wrong original branch roster")
    report=dict(tool="yarn-deduplicate@6.0.2",node_sha256=NODE_SHA,fixed_receipts_sha256=RECEIPTS_SHA,
                native_sha256=sha(binary.read_bytes()),network_namespace=True,package_installations=0,
                package_scripts=0,results=output)
    if args.capture:
        with args.capture.open("x",encoding="utf-8") as handle:
            json.dump(report,handle,sort_keys=True,indent=2);handle.write("\n")
    summary={**report,"results":[{k:v for k,v in row.items() if k!="standalone_lock"} for row in output]}
    if args.check_capture:
        expected=json.loads(args.check_capture.read_bytes())
        require({k:v for k,v in summary.items() if k!="native_sha256"}
                =={k:v for k,v in expected.items() if k!="native_sha256"},"fixed standalone report mismatch")
    print(json.dumps(summary,sort_keys=True))


if __name__=="__main__":
    main()
