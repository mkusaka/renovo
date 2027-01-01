"""Review the actual captured CPM project graph and independently freeze it.

The six already generated locks are never regenerated. Their first source
comparator correctly held an unexpected actual CentralTransitive shape.
"""
import argparse
import json
from pathlib import Path
import tempfile

from compare import load, require
from nuget_cpm_source_candidate import PROPS, props, sha256
from nuget_cpm_project_graph_source_candidate import OWNERS, CORE, APP, AFFECTED, UNAFFECTED, project, restore_roster
from nuget_leaf_oracle import SDK, PACKAGE, OTHER, OLD, NEW, KEEP, prepare, content_hash

CAPTURE=Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/project-graph-sdk-10.0.405.capture.json"
CAPTURE_SHA="f0e84ca7f6637a3f1f5568a87f33087029ff59b084ef1ce602c6369422ad12a4"


def row(kind, version, data):
    return dict(type=kind, requested=f"[{version}, )", resolved=version, contentHash=content_hash(data))


def exact_rows(files, version, packages):
    expected={
        CORE: {PACKAGE:row("Direct",version,packages[PACKAGE,version])},
        APP: {OTHER:row("Direct",KEEP,packages[OTHER,KEEP]),
              "core":dict(type="Project",dependencies={PACKAGE:f"[{version}, )"}),
              PACKAGE:row("CentralTransitive",version,packages[PACKAGE,version])},
        "tools/trace/Trace.csproj": {OTHER:row("Direct",KEEP,packages[OTHER,KEEP])},
    }
    observed={}
    for owner,(lock,_,_) in OWNERS.items():
        parsed=load(files[lock].encode())
        require(parsed==dict(version=2,dependencies={"net10.0":expected[owner]}))
        rows=parsed["dependencies"]["net10.0"]
        require(list(rows)==list(expected[owner]))
        observed[owner]=dict(lock=lock,schema=2,framework="net10.0",row_order=list(rows),rows=rows)
    return observed


def frozen_review(root, dotnet, captured):
    require(captured["source_validation"] is False and captured["reference_locks"]==6
            and captured["frozen_restores"]==0 and captured["sdk"]==SDK
            and captured["hold"]=="unsupported_actual_project_reference_lock_shape")
    before,after=captured["before"],captured["after"]
    expected_paths={PROPS}|set(OWNERS)|{lock for lock,_,_ in OWNERS.values()}
    require(set(before)==set(after)==expected_paths)
    require(captured["before_sha256"]=={path:sha256(source) for path,source in before.items()})
    require(captured["after_sha256"]=={path:sha256(source) for path,source in after.items()})
    require(before[PROPS]==props(OLD) and after[PROPS]==props(NEW))
    for owner,(_,names,refs) in OWNERS.items():
        require(before[owner]==after[owner]==project(names,refs))
    changed=sorted(path for path in before if before[path]!=after[path])
    require(set(changed)=={PROPS}|AFFECTED)
    require(all(before[path]==after[path] for path in UNAFFECTED))
    env,config,packages=prepare(root,dotnet)
    archive_receipts=[dict(package=name,version=version,size=len(data),sha256=sha256(data),content_hash=content_hash(data))
                      for (name,version),data in sorted(packages.items())]
    require(archive_receipts==captured["archives"])
    old_observed=exact_rows(before,OLD,packages)
    new_observed=exact_rows(after,NEW,packages)
    require(restore_roster(root / "captured-frozen",dotnet,env,config,NEW,frozen=after)==after)
    result=dict(captured)
    result.pop("hold")
    result.update(source_validation=True, frozen_restores=3, generated_locks_replayed=0,
                  original_capture_sha256=CAPTURE_SHA, original_capture_source_validation=False,
                  old_observed=old_observed,new_observed=new_observed,changed_paths=changed,
                  untouched_paths=sorted(expected_paths-set(changed)), unaffected_locks=sorted(UNAFFECTED))
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    raw=CAPTURE.read_bytes()
    require(sha256(raw)==CAPTURE_SHA)
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-project-graph-frozen-") as directory:
        result=frozen_review(Path(directory),args.dotnet.resolve(strict=True),load(raw))
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__":
    main()
