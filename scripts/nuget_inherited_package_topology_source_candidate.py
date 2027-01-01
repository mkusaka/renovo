"""Fixed SDK ordinary noncentral explicit custom/inherited package topology source."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from nuget_leaf_oracle import SDK, PROJECT, NESTED, CENTRAL, OTHER, KEEP, OLD, NEW, restore, content_hash
from nuget_graph_oracle import TOP, MIDDLE, DEEP, MID_OLD, MID_NEW, FRAMEWORK
from nuget_cpm_package_topology_source_candidate import prepare, GRAPH, ADDED
from nuget_cpm_source_candidate import sha256
from nuget_package_topology_source_candidate import project

SCOPES={
    "explicit-custom":(PROJECT,"locks/App.lock.json",{}),
    "inherited-nearest":(NESTED,"locks/App.packages.lock.json",{"Directory.Build.props":CENTRAL}),
}


def manifest(version,scope):
    source=project(version)
    if scope=="explicit-custom":
        return source.replace("</PropertyGroup>","<NuGetLockFilePath>locks/App.lock.json</NuGetLockFilePath></PropertyGroup>")
    if scope=="inherited-nearest":
        return source.replace("<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>","")
    raise ValueError("unknown fixture")


def rows(files,lock,version,packages):
    observed=load(files[lock].encode())
    require(set(observed)=={"version","dependencies"} and observed["version"]==1)
    require(list(observed["dependencies"])==[FRAMEWORK])
    actual=observed["dependencies"][FRAMEWORK]
    transitive=((DEEP,"3.0.0"),(MIDDLE,MID_OLD)) if version==OLD else ((ADDED,"4.0.0"),(MIDDLE,MID_NEW))
    expected={}
    for name,pin in ((OTHER,KEEP),(TOP,version),*transitive):
        value=dict(type="Direct" if name in (OTHER,TOP) else "Transitive",resolved=pin,contentHash=content_hash(packages[name,pin]))
        if name in (OTHER,TOP): value["requested"]=f"[{pin}, )"
        if GRAPH[name,pin]: value["dependencies"]=GRAPH[name,pin]
        expected[name]=value
    require(actual==expected and list(actual)==list(expected))
    return dict(schema=1,framework=FRAMEWORK,row_order=list(actual),rows=actual)


def capture(root,dotnet):
    env,config,packages=prepare(root,dotnet)
    result=dict(sdk=SDK,scope="synthetic-noncentral-explicit-and-inherited-custom-package-topology",
                source_validation=False,native_verification=False,local_lifecycle=False,
                remote_stage=False,whole_original_project=False,reference_locks=0,frozen_restores=0,
                archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                               content_hash=content_hash(data),framework=FRAMEWORK,dependencies=GRAPH[name,version])
                          for (name,version),data in sorted(packages.items())],
                cases={})
    for scope,(filename,lock,props) in SCOPES.items():
        case=dict(project_path=filename,lock_path=lock,scope=scope)
        result["cases"][scope]=case
        for phase,version in (("before",OLD),("after",NEW)):
            try:
                files=restore(root,dotnet,env,config,scope+"-"+phase,{filename:manifest(version,scope),**props},lock,project_file=filename)
            except subprocess.CalledProcessError as exc:
                case.update(hold="fixed_sdk_source_restore_unverified",phase=phase,status=exc.returncode)
                return result
            except subprocess.TimeoutExpired:
                case.update(hold="fixed_sdk_source_restore_unverified",phase=phase,status="timeout")
                return result
            case[phase]=files
            case[phase+"_sha256"]={path:sha256(raw) for path,raw in files.items()}
            result["reference_locks"]+=1
        try:
            before,after=case["before"],case["after"]
            require(set(before)==set(after)==set(props)|{filename,lock})
            changed=sorted(path for path in before if before[path]!=after[path])
            require(changed==sorted([filename,lock]))
            past,new=rows(before,lock,OLD,packages),rows(after,lock,NEW,packages)
            require(past["rows"][OTHER]==new["rows"][OTHER])
            added=sorted(set(new["rows"])-set(past["rows"]))
            removed=sorted(set(past["rows"])-set(new["rows"]))
            updated=sorted(k for k in past["rows"].keys()&new["rows"] if past["rows"][k]!=new["rows"][k])
            require(added==[ADDED] and removed==[DEEP] and updated==sorted([TOP,MIDDLE]))
            case.update(old_observed=past,new_observed=new,changed_paths=changed,
                        unchanged_paths=sorted(props),graph_changes=dict(added=added,removed=removed,updated=updated))
        except (ValueError,KeyError,TypeError,AttributeError):
            case["hold"]="unsupported_actual_custom_lock_graph_shape"
            return result
        for phase in ("before","after"):
            try:
                require(restore(root,dotnet,env,config,scope+"-"+phase+"-frozen",case[phase],lock,project_file=filename,locked=True)==case[phase])
            except (subprocess.SubprocessError,ValueError,OSError):
                case.update(hold="fixed_sdk_custom_frozen_restore_unverified",phase=phase)
                return result
            result["frozen_restores"]+=1
    result["source_validation"]=True
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-non-cpm-custom-topology-") as directory:
        result=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(result,sort_keys=True))
    if not result["source_validation"]:
        raise SystemExit(1)


if __name__=="__main__":
    main()
