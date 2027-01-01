"""Source-only capture of CPM combined ProjectReference and transitive package topology update, without project references.

Distinct from the fixed legacy Serilog fixture (archives not supplied).
No native implementation or local lifecycle implied by source capture.
"""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from nuget_cpm_source_candidate import sha256, PROPS
from nuget_leaf_oracle import SDK, PACKAGE as UNUSED, OTHER, OLD, NEW, KEEP, prepare as prepare_leaf, content_hash
from nuget_graph_oracle import TOP, MIDDLE, DEEP, MID_OLD, archive as graph_archive
PACKAGE=TOP

CORE="src/core/Core.csproj"
APP="src/app/App.csproj"
TRACE="tools/trace/Trace.csproj"
OWNERS = {
    CORE: ("src/core/packages.lock.json", (TOP,), ()),
    APP: ("src/app/packages.lock.json", (OTHER,), ("../core/Core.csproj",)),
    TRACE: ("tools/trace/packages.lock.json", (OTHER,), ()),
}
AFFECTED={OWNERS[CORE][0],OWNERS[APP][0]}
UNAFFECTED={OWNERS[TRACE][0]}
NEW_MIDDLE="2.1.0"
ADDED="Demo.Alternate"
GRAPH={
    (TOP,OLD):{MIDDLE:"[2.0.0]"}, (TOP,NEW):{MIDDLE:"[2.1.0]"},
    (MIDDLE,MID_OLD):{DEEP:"[3.0.0]"},
    (MIDDLE,NEW_MIDDLE):{ADDED:"[4.0.0]"},
    (DEEP,"3.0.0"):{}, (ADDED,"4.0.0"):{}, (OTHER,KEEP):{},
}


def props(version):
    return ('<Project>\n<PropertyGroup><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>'
            '</PropertyGroup>\n<ItemGroup>'
            f'<PackageVersion Include="{TOP}" Version="{version}" />'
            f'<PackageVersion Include="{OTHER}" Version="{KEEP}" />'
            '</ItemGroup>\n</Project>\n')


def prepare(root,dotnet):
    env,config,prior=prepare_leaf(root,dotnet)
    # The same existing inert SDK setup supplies aa; remove only its own
    # unused Demo.Leaf fixture archives from this disposable new feed.
    feed=root/"feed"
    for version in (OLD,NEW):
        (feed/f"{UNUSED.lower()}.{version}.nupkg").unlink()
    packages={(OTHER,KEEP):prior[OTHER,KEEP]}
    for (name,version),deps in GRAPH.items():
        if name==OTHER: continue
        data=graph_archive(name,version,deps)
        packages[name,version]=data
        (feed/f"{name.lower()}.{version}.nupkg").write_bytes(data)
    return env,config,packages


def project(names,refs):
    items = "".join(f'<PackageReference Include="{name}" />' for name in names)
    project_refs="".join(f'<ProjectReference Include="{path}" />' for path in refs)
    return (
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        '<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
        '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>\n'
        f'<ItemGroup>{items}{project_refs}</ItemGroup>\n</Project>\n'
    )


def materialize(root, version):
    files = {PROPS: props(version)}
    files.update({path: project(names,refs) for path, (_, names,refs) in OWNERS.items()})
    for path, source in files.items():
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(source.encode())
    return files


class RestoreFailure(Exception):
    """Fixed fixture-only phase/status and previously completed source locks."""
    def __init__(self, phase, owner, status, completed, files):
        self.phase=phase
        self.owner=owner
        self.status=status
        self.completed=completed.copy()
        self.files=files.copy()


def restore_roster(root, dotnet, env, config, version, *, frozen=None):
    root.mkdir()
    source = materialize(root, version)
    files = dict(source)
    locks = {path for path, _, _ in OWNERS.values()}
    if frozen is not None:
        require(set(frozen) == set(source) | locks)
        require(all(frozen[path] == contents for path, contents in source.items()))
        for path in locks:
            (root / path).write_bytes(frozen[path].encode())
        files.update({path: frozen[path] for path in locks})
    completed=[]
    for project_file, (lock_path, _, _) in OWNERS.items():
        command = [dotnet, "restore", project_file, "--configfile", config,
                   "--packages", root / "packages", "--use-lock-file", "--no-http-cache",
                   "-p:NuGetAudit=false", "--locked-mode" if frozen is not None else "--force-evaluate"]
        try:
            subprocess.run(command, cwd=root, env=env, capture_output=True, check=True, timeout=60)
        except subprocess.CalledProcessError as exc:
            raise RestoreFailure(root.name, project_file, exc.returncode, completed, files) from None
        except subprocess.TimeoutExpired:
            raise RestoreFailure(root.name, project_file, "timeout", completed, files) from None
        # The same shared root is restored in order, not unrelated
        # single-project captures. Earlier sibling locks must stay exact.
        if frozen is not None:
            require((root / lock_path).read_bytes() == frozen[lock_path].encode())
        else:
            files[lock_path] = (root / lock_path).read_bytes().decode()
        for path, contents in files.items():
            require((root / path).read_bytes() == contents.encode())
        completed.append(project_file)
    require(set(files) == set(source) | locks)
    return files


def observe(files,version,packages):
    result={}
    for project_file,(lock_path,names,_) in OWNERS.items():
        parsed=load(files[lock_path].encode())
        require(set(parsed)=={"version","dependencies"} and parsed["version"]==2)
        require(list(parsed["dependencies"])==["net10.0"])
        rows=parsed["dependencies"]["net10.0"]
        expected={}
        for name in sorted(names,key=str.lower):
            current=version if name==TOP else KEEP
            record=dict(type="Direct",requested=f"[{current}, )",resolved=current,contentHash=content_hash(packages[name,current]))
            if GRAPH[name,current]: record["dependencies"]=GRAPH[name,current]
            expected[name]=record
        # Hypothesis only: actual prior ProjectReference ordering and actual
        # ordinary package topology ordering combine. Unknown role/order/edge
        # shape must remain held and raw bytes retained.
        if project_file in (CORE,APP):
            transitives=((DEEP,"3.0.0"),(MIDDLE,MID_OLD)) if version==OLD else ((ADDED,"4.0.0"),(MIDDLE,NEW_MIDDLE))
            for name,current in transitives:
                record=dict(type="Transitive",resolved=current,contentHash=content_hash(packages[name,current]))
                if GRAPH[name,current]: record["dependencies"]=GRAPH[name,current]
                expected[name]=record
        if project_file==APP:
            expected["core"]=dict(type="Project",dependencies={TOP:f"[{version}, )"})
            expected[TOP]=dict(type="CentralTransitive",requested=f"[{version}, )",resolved=version,
                               contentHash=content_hash(packages[TOP,version]),dependencies=GRAPH[TOP,version])
        require(rows==expected and list(rows)==list(expected))
        result[project_file]=dict(lock=lock_path,schema=2,framework="net10.0",row_order=list(rows),rows=rows)
    return result

def capture(root, dotnet):
    env, config, packages = prepare(root, dotnet)
    before = {}
    try:
        before = restore_roster(root / "before", dotnet, env, config, OLD)
        after = restore_roster(root / "after", dotnet, env, config, NEW)
    except RestoreFailure as exc:
        return dict(sdk=SDK,scope="synthetic-canonical-cpm-project-reference-package-topology-change",
                    source_validation=False,native_verification=False,local_lifecycle=False,
                    remote_stage=False,whole_original_project=False,frozen_restores=0,
                    hold="fixed_sdk_source_restore_unverified",phase=exc.phase,status=exc.status,
                    failed_owner=exc.owner,completed_owners=exc.completed,completed_input_and_locks=exc.files,
                    before=before)

    # Always retain actual generated raw source bytes if the bounded
    # comparison detects an unsupported lock shape. Do not rerun or coerce.
    observed = dict(sdk=SDK, scope="synthetic-canonical-cpm-project-reference-package-topology-change", root_projects=list(OWNERS),
                    reference_locks=6, frozen_restores=0, before=before, after=after,
                    before_sha256={path:sha256(value) for path,value in before.items()},
                    after_sha256={path:sha256(value) for path,value in after.items()},
                    source_validation=False, native_verification=False, local_lifecycle=False,
                    whole_original_project=False, remote_stage=False,
                    archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                                   content_hash=content_hash(data),framework="net10.0",dependencies=GRAPH[name,version]) for (name,version),data in sorted(packages.items())])
    try:
        require(set(before) == set(after))
        changed = sorted(path for path in before if before[path] != after[path])
        require(changed == sorted({PROPS} | AFFECTED))
        require(all(before[lock] == after[lock] for lock in UNAFFECTED))
        require(all(before[project_file] == after[project_file] for project_file in OWNERS))
        old = observe(before, OLD, packages)
        new = observe(after, NEW, packages)
        graph_changes={}
        for owner,(lock,names,_) in OWNERS.items():
            prior, target = old[owner], new[owner]
            require({k:v for k,v in prior.items() if k not in {"rows","row_order"}} == {k:v for k,v in target.items() if k not in {"rows","row_order"}})
            prior_rows,target_rows=prior["rows"],target["rows"]
            added=sorted(set(target_rows)-set(prior_rows))
            removed=sorted(set(prior_rows)-set(target_rows))
            updated=sorted(n for n in prior_rows.keys() & target_rows if prior_rows[n]!=target_rows[n])
            if owner in (CORE,APP):
                expected_updated=sorted([MIDDLE,TOP,"core"] if owner==APP else [MIDDLE,TOP])
                require(added==[ADDED] and removed==[DEEP] and updated==expected_updated)
                if OTHER in names: require(prior_rows[OTHER]==target_rows[OTHER])
            else:
                require(not added and not removed and not updated and prior==target)
            graph_changes[lock]=dict(added=added,removed=removed,updated=updated)
        observed.update(old_observed=old,new_observed=new,graph_changes=graph_changes,changed_paths=changed,unchanged_paths=sorted(set(OWNERS) | UNAFFECTED), unaffected_locks=sorted(UNAFFECTED))
    except (ValueError, KeyError, TypeError, AttributeError):
        observed["hold"] = "unsupported_actual_cpm_project_reference_package_topology_lock_shape"
        return observed
    try:
        require(restore_roster(root / "frozen", dotnet, env, config, NEW, frozen=after) == after)
    except RestoreFailure as exc:
        observed.update(hold="cpm_project_reference_package_topology_frozen_restore_unverified",phase=exc.phase,status=exc.status,
                        failed_owner=exc.owner,completed_owners=exc.completed)
        return observed
    except (subprocess.SubprocessError, ValueError, OSError):
        observed["hold"] = "cpm_project_reference_package_topology_frozen_restore_unverified"
        return observed
    observed.update(source_validation=True, frozen_restores=3)
    return observed


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-project-package-topology-source-") as directory:
        raw=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(raw,sort_keys=True))
    if not raw["source_validation"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
