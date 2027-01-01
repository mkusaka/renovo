"""Independent fixed SDK ordinary non-CPM grouped direct transitive graph topology and leaf change."""
import argparse
import json
from pathlib import Path
import tempfile
import subprocess

from compare import load, require
from nuget_leaf_oracle import SDK, PROJECT, OTHER, KEEP, OLD, NEW, restore, content_hash
from nuget_graph_oracle import TOP, MIDDLE, DEEP, MID_OLD, MID_NEW, LOCK, FRAMEWORK
from nuget_cpm_grouped_package_topology_source_candidate import prepare, GRAPH, ADDED, OTHER_NEW
from nuget_cpm_source_candidate import sha256


def project(version):
    return ('<Project Sdk="Microsoft.NET.Sdk">\n'
            '<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
            '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>\n'
            '<ItemGroup>'
            f'<PackageReference Include="{OTHER}" Version="{KEEP if version==OLD else OTHER_NEW}" />'
            f'<PackageReference Include="{TOP}" Version="{version}" />'
            '</ItemGroup>\n</Project>\n')


def observe(files, version, packages):
    parsed=load(files[LOCK].encode())
    require(set(parsed)=={"version","dependencies"} and parsed["version"]==1)
    require(list(parsed["dependencies"])==[FRAMEWORK])
    rows=parsed["dependencies"][FRAMEWORK]
    old=version==OLD
    transitive=((DEEP,"3.0.0"),(MIDDLE,MID_OLD)) if old else ((ADDED,"4.0.0"),(MIDDLE,MID_NEW))
    expected={}
    for package,pin in ((OTHER,KEEP if old else OTHER_NEW),(TOP,version),*transitive):
        row=dict(type="Direct" if package in (OTHER,TOP) else "Transitive",resolved=pin,contentHash=content_hash(packages[package,pin]))
        if package in (OTHER,TOP): row["requested"]=f"[{pin}, )"
        if GRAPH[package,pin]: row["dependencies"]=GRAPH[package,pin]
        expected[package]=row
    require(rows==expected and list(rows)==list(expected))
    return dict(schema=1,framework=FRAMEWORK,row_order=list(rows),rows=rows)


def capture(root,dotnet):
    env,config,packages=prepare(root,dotnet)
    result=dict(sdk=SDK,scope="synthetic-non-cpm-grouped-package-topology-change",
                source_validation=False,native_verification=False,reference_locks=0,frozen_restores=0,
                local_lifecycle=False,remote_stage=False,whole_original_project=False,
                archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                               content_hash=content_hash(data),framework=FRAMEWORK,dependencies=GRAPH[name,version])
                          for (name,version),data in sorted(packages.items())])
    generated={}
    for label,version in (("old",OLD),("target",NEW)):
        try:
            files=restore(root,dotnet,env,config,label,{PROJECT:project(version)},LOCK)
        except subprocess.CalledProcessError as exc:
            result.update(hold="fixed_sdk_source_restore_unverified",phase=label,status=exc.returncode)
            return result
        except subprocess.TimeoutExpired:
            result.update(hold="fixed_sdk_source_restore_unverified",phase=label,status="timeout")
            return result
        generated[label]=files
        result.update(reference_locks=len(generated))
        result[label]=files
        result[label+"_sha256"]={path:sha256(raw) for path,raw in files.items()}
    try:
        before,after=generated["old"],generated["target"]
        require(set(before)==set(after)=={PROJECT,LOCK})
        old,new=observe(before,OLD,packages),observe(after,NEW,packages)
        old_rows,new_rows=old["rows"],new["rows"]
        require(old_rows[OTHER]!=new_rows[OTHER])
        added=sorted(set(new_rows)-set(old_rows))
        removed=sorted(set(old_rows)-set(new_rows))
        updated=sorted(n for n in old_rows.keys() & new_rows if old_rows[n]!=new_rows[n])
        require(added==[ADDED] and removed==[DEEP] and updated==sorted([MIDDLE,TOP,OTHER]))
        require(all(before[p]!=after[p] for p in before))
        result.update(before=before,after=after,old_observed=old,new_observed=new,
                      graph_changes=dict(added=added,removed=removed,updated=updated),changed_paths=sorted(before))
    except (ValueError,KeyError,TypeError,AttributeError):
        result["hold"]="unsupported_actual_non_cpm_grouped_package_topology_lock_shape"
        return result
    for label in ("old","target"):
        try:
            require(restore(root,dotnet,env,config,label+"-frozen",generated[label],LOCK,locked=True)==generated[label])
        except (subprocess.SubprocessError,ValueError,OSError):
            result.update(hold="fixed_sdk_frozen_restore_unverified",phase=label)
            return result
        result["frozen_restores"]+=1
    result["source_validation"]=True
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-non-cpm-grouped-package-topology-") as directory:
        result=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(result,sort_keys=True))
    if not result["source_validation"]:
        raise SystemExit(1)


if __name__=="__main__":
    main()
