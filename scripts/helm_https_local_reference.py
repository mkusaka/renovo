"""Independent ordinary fixed chart pair typed local replay; no Helm/registry.
The actual solver evidence is separately captured. This consumes only its
frozen inert original/candidate pair and complete compressed receipts.
"""
import argparse
import base64
import copy
import hashlib
import json
from pathlib import Path
import tempfile

from compare import load, require
from original_complete_tree_full_fixture import git, object_id
from original_tree_pin_lifecycle_oracle import invoke, refs, root_state

ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/"tests/support/helm_https_pair.json"
CAPTURE_SHA="7c8d9370d9b3fb1fddcd673665db5b62e6f19be025eed9d59c34d7860d102526"
SUFFIX="helm-https-chart-lock-pair"
FLAGS=dict(runtime_verified=False,source_verified=False,archive_metadata_verified=False,
           artifact_verified=False,publication_authorized=False,remote_stage=False,
           reviewed_chart_lock_pair=True)


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def expected():
    raw=FIXTURE.read_bytes();require(sha(raw)==CAPTURE_SHA)
    report=load(raw)
    require(report["authority"]=="https://charts.example.invalid:18443/stable"
            and sha(report["index"]["text"].encode())==report["index"]["sha256"])
    require(report["updates"]==[dict(package="fixture-a",current="1.0.0",next="1.1.0")])
    rows={}
    receipts=0
    for side in ("original","candidate"):
        snapshot=report[side]
        for key in ("chart","lock"):
            require(sha(snapshot[key].encode())==snapshot[key+"_sha256"])
        version="1.0.0" if side=="original" else "1.1.0"
        deps=[dict(name="fixture-a",version=version,repository=report["authority"]),
              dict(name="fixture-b",version="2.0.1",repository=report["authority"])]
        digest="sha256:"+sha(json.dumps([deps,deps],separators=(",",":")).encode())
        require("digest: "+digest+"\n" in snapshot["lock"])
        rows[side]={"Chart.yaml":snapshot["chart"],"Chart.lock":snapshot["lock"]}
        for pair in report["trusted"]:
            receipt=pair["old" if side=="original" else "new"]
            blob=base64.b64decode(receipt["tgz_base64"],validate=True)
            require(len(blob)==receipt["size"] and sha(blob)==receipt["sha256"]
                    and blob.startswith(b"\x1f\x8b\x08") and receipt["metadata_leaf_attested"])
            require(f"    - {receipt['archive_url']}\n    digest: {receipt['sha256']}\n"
                    in report["index"]["text"])
            receipts+=1
    require(receipts==4)
    return report,rows


def tree(files,algorithm):
    raw=b"".join(b"100644 "+path.encode()+b"\0"+
                 bytes.fromhex(object_id("blob",text.encode(),algorithm))
                 for path,text in sorted(files.items()))
    return object_id("tree",raw,algorithm)


def actual(binary):
    review,files=expected()
    results=[]
    for algorithm in ("sha1","sha256"):
        with tempfile.TemporaryDirectory(prefix="renovo-helm-typed-local-") as tmp:
            repo=Path(tmp)
            git(repo,"init","-q","-b","main",f"--object-format={algorithm}")
            for path,text in files["original"].items():
                (repo/path).write_text(text)
            git(repo,"add",".")
            git(repo,"commit","-qm","fixture")
            before=root_state(repo)
            require(before[1]==tree(files["original"],algorithm) and before[-1]==sorted(files["original"]))
            base=before[0];request=dict(revision=base,review=review)
            wanted=tree(files["candidate"],algorithm)
            verified=invoke(binary,repo,"verify-"+SUFFIX,request,base)
            require(verified==dict(files=files["candidate"],**FLAGS))
            branch=invoke(binary,repo,"branch-"+SUFFIX,request,base)
            require(all(branch[k]==v for k,v in FLAGS.items()) and branch["local"]["created"])
            commit=branch["local"]["commit"]
            require(git(repo,"rev-parse",commit+"^{tree}").decode().strip()==wanted
                    and git(repo,"show","-s","--format=%P",commit).decode().strip()==base)
            require(git(repo,"diff-tree","--no-commit-id","--name-only","-r",base,commit).decode().splitlines()
                    ==sorted(files["candidate"]))
            for path,text in files["candidate"].items():
                require(git(repo,"show",commit+":"+path).decode()==text)
            retry=invoke(binary,repo,"branch-"+SUFFIX,request,base)
            require(retry["local"]==dict(branch=branch["local"]["branch"],commit=commit,created=False))
            stage=invoke(binary,repo,"stage-check-"+SUFFIX,request,base,wanted,commit)
            require(stage==dict(files=2,revision=base,tree=wanted,commit=commit,reviewed_only=True,**FLAGS))
            live=refs(repo)
            bad=copy.deepcopy(request);bad["review"]["trusted"][0]["new"]["sha256"]="0"*64
            invoke(binary,repo,"stage-check-"+SUFFIX,bad,base,wanted,commit,valid=False)
            invoke(binary,repo,"stage-check",{},base,wanted,commit,valid=False)
            invoke(binary,repo,"withdraw-local",{},base,wanted,commit)
            require(any(r.startswith("refs/renovo/recovery/"+base+"/"+wanted+" ") for r in refs(repo)))
            invoke(binary,repo,"stage-check-"+SUFFIX,request,base,wanted,commit,valid=False)
            invoke(binary,repo,"restore-"+SUFFIX,bad,base,wanted,commit,valid=False)
            invoke(binary,repo,"restore-local",{},base,wanted,commit,valid=False)
            restored=invoke(binary,repo,"restore-"+SUFFIX,request,base,wanted,commit)
            require(restored==dict(restored=True,commit=commit,**FLAGS))
            require(refs(repo)==live and root_state(repo)==before)
            require(invoke(binary,repo,"stage-check-"+SUFFIX,request,base,wanted,commit)==stage)
            results.append(dict(object_format=algorithm,tree=wanted,created=1,idempotent_retry=1,
                                typed_stages=2,typed_restore=1,ordinary_holds=5,head_index_unchanged=True))
    return dict(fixture_sha256=CAPTURE_SHA,native_sha256=sha(binary.read_bytes()),results=results,**FLAGS)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    if args.binary is None:
        _,files=expected()
        report=dict(source_only=True,native_executed=False,fixture_sha256=CAPTURE_SHA,
                    expected_trees={key:tree(files["candidate"],key) for key in ("sha1","sha256")})
    else:
        report=actual(args.binary.resolve(strict=True))
    print(json.dumps(report,sort_keys=True,indent=2))


if __name__=="__main__":
    main()
