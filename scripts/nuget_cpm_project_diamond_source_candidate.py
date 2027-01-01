"""Source-only capture of a CPM multi-outgoing diamond and shared target deduplication.

Distinct from the fixed legacy Serilog fixture (archives not supplied).
No native implementation or local lifecycle implied by source capture.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

from compare import load, require
from nuget_cpm_source_candidate import props, sha256, PROPS
from nuget_leaf_oracle import SDK, PACKAGE, OTHER, OLD, NEW, KEEP, prepare, content_hash

OWNERS = {
    "src/core/Core.csproj": ("src/core/packages.lock.json", (PACKAGE,), ()),
    "src/left/Left.csproj": ("src/left/packages.lock.json", (OTHER,), ("../core/Core.csproj",)),
    "src/right/Right.csproj": ("src/right/packages.lock.json", (PACKAGE,), ("../core/Core.csproj",)),
    "src/app/App.csproj": ("src/app/packages.lock.json", (OTHER,), ("../left/Left.csproj","../right/Right.csproj")),
    "tools/trace/Trace.csproj": ("tools/trace/packages.lock.json", (OTHER,), ()),
}
CORE="src/core/Core.csproj"
LEFT="src/left/Left.csproj"
RIGHT="src/right/Right.csproj"
APP="src/app/App.csproj"
AFFECTED={OWNERS[path][0] for path in (CORE,LEFT,RIGHT,APP)}
UNAFFECTED={OWNERS["tools/trace/Trace.csproj"][0]}


def project(names, refs):
    items = "".join(f'<PackageReference Include="{name}" />' for name in names)
    edges = "".join(f'<ProjectReference Include="{path}" />' for path in refs)
    return (
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        '<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
        '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>\n'
        f'<ItemGroup>{items}{edges}</ItemGroup>\n</Project>\n'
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
    def __init__(self, phase, owner, status, codes, completed, files, preserved):
        super().__init__("bounded ordinary restore failure")
        self.record=dict(phase=phase,owner=owner,status=status,diagnostic_codes=codes,
                         completed_owners=list(completed), source_and_completed_locks=dict(files),
                         source_and_completed_sha256={path:sha256(value) for path,value in files.items()},
                         prior_bytes_preserved_after_failure=preserved)


def diagnostic_codes(stdout,stderr):
    # Only fixed public numeric SDK diagnostic identifiers; never include
    # arbitrary output, paths, environment data or diagnostic text.
    data=(stdout or b"")+(stderr or b"")
    found={match.decode("ascii") for match in re.findall(rb"\b(?:NU|NETSDK|MSB)\d{4,5}\b",data)}
    return sorted(found)[:16]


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
            result=subprocess.run(command, cwd=root, env=env, capture_output=True, check=False, timeout=60)
            status=result.returncode
            codes=diagnostic_codes(result.stdout,result.stderr)
        except subprocess.TimeoutExpired as error:
            status=124
            codes=diagnostic_codes(error.stdout,error.stderr)
        if status != 0:
            preserved=all((root/path).is_file() and (root/path).read_bytes()==contents.encode()
                          for path,contents in files.items())
            raise RestoreFailure(root.name,project_file,status,codes,completed,files,preserved)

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
    def row(kind,name,current):
        return dict(type=kind,requested=f"[{current}, )",resolved=current,
                    contentHash=content_hash(packages[name,current]))
    core=dict(type="Project",dependencies={PACKAGE:f"[{version}, )"})
    left=dict(type="Project",dependencies={"Core":"[1.0.0, )",OTHER:f"[{KEEP}, )"})
    right=dict(type="Project",dependencies={"Core":"[1.0.0, )",PACKAGE:f"[{version}, )"})
    expected={
        CORE: {PACKAGE:row("Direct",PACKAGE,version)},
        LEFT: {OTHER:row("Direct",OTHER,KEEP),"core":core,
               PACKAGE:row("CentralTransitive",PACKAGE,version)},
        RIGHT: {PACKAGE:row("Direct",PACKAGE,version),"core":core},
        APP: {OTHER:row("Direct",OTHER,KEEP),"core":core,"left":left,"right":right,
              PACKAGE:row("CentralTransitive",PACKAGE,version)},
        "tools/trace/Trace.csproj": {OTHER:row("Direct",OTHER,KEEP)},
    }
    result={}
    for project_file,(lock_path,_,_) in OWNERS.items():
        parsed=load(files[lock_path].encode())
        require(parsed==dict(version=2,dependencies={"net10.0":expected[project_file]}))
        rows=parsed["dependencies"]["net10.0"]
        require(list(rows)==list(expected[project_file]))
        for name,value in rows.items():
            if value["type"]=="Project":
                require(list(value["dependencies"])==list(expected[project_file][name]["dependencies"]))
        result[project_file]=dict(lock=lock_path,schema=2,framework="net10.0",row_order=list(rows),rows=rows)
    return result


def capture(root, dotnet):
    env, config, packages = prepare(root, dotnet)
    before=None
    try:
        before = restore_roster(root / "before", dotnet, env, config, OLD)
        after = restore_roster(root / "after", dotnet, env, config, NEW)
    except RestoreFailure as error:
        held=dict(sdk=SDK,scope="synthetic-canonical-cpm-project-reference-diamond",root_projects=list(OWNERS),
                  source_validation=False,native_verification=False,local_lifecycle=False,
                  whole_original_project=False,remote_stage=False,hold="ordinary_sdk_owner_restore_failed",
                  diagnostic=error.record,frozen_restores=0,
                  reference_locks=(len(OWNERS) if before is not None else 0)+len(error.record["completed_owners"]),
                  archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                                 content_hash=content_hash(data)) for (name,version),data in sorted(packages.items())])
        if before is not None:
            held.update(before=before,before_sha256={path:sha256(value) for path,value in before.items()})
        return held
    # Always retain actual generated raw source bytes if the bounded
    # comparison detects an unsupported lock shape. Do not rerun or coerce.
    observed = dict(sdk=SDK, scope="synthetic-canonical-cpm-project-reference-diamond", root_projects=list(OWNERS),
                    reference_locks=10, frozen_restores=0, before=before, after=after,
                    before_sha256={path:sha256(value) for path,value in before.items()},
                    after_sha256={path:sha256(value) for path,value in after.items()},
                    source_validation=False, native_verification=False, local_lifecycle=False,
                    whole_original_project=False, remote_stage=False,
                    archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                                   content_hash=content_hash(data)) for (name,version),data in sorted(packages.items())])
    try:
        require(set(before) == set(after))
        changed = sorted(path for path in before if before[path] != after[path])
        require(changed == sorted({PROPS} | AFFECTED))
        require(all(before[lock] == after[lock] for lock in UNAFFECTED))
        require(all(before[project_file] == after[project_file] for project_file in OWNERS))
        old = observe(before, OLD, packages)
        new = observe(after, NEW, packages)
        for owner in OWNERS:
            prior, target = old[owner], new[owner]
            require({k:v for k,v in prior.items() if k != "rows"} == {k:v for k,v in target.items() if k != "rows"})
            for package, row in prior["rows"].items():
                other = target["rows"][package]
                if row.get("type")=="Project":
                    require(row["type"]==other["type"] and set(row["dependencies"])==set(other["dependencies"]))
                    if PACKAGE in row["dependencies"]:
                        require(row["dependencies"][PACKAGE]!=other["dependencies"][PACKAGE])
                    else:
                        require(row==other)
                elif package != PACKAGE:
                    require(row == other)
                else:
                    require(set(row) == set(other) and all(row[k] == other[k] for k in row.keys() - {"requested", "resolved", "contentHash"}))
        observed.update(old_observed=old,new_observed=new,changed_paths=changed,unchanged_paths=sorted(set(OWNERS) | UNAFFECTED), unaffected_locks=sorted(UNAFFECTED))
    except (ValueError, KeyError, TypeError, AttributeError):
        observed["hold"] = "unsupported_actual_project_reference_diamond_lock_shape"
        return observed
    try:
        require(restore_roster(root / "frozen", dotnet, env, config, NEW, frozen=after) == after)
    except RestoreFailure as error:
        observed["diagnostic"]=error.record
        observed["hold"]="project_reference_diamond_frozen_restore_unverified"
        observed["frozen_restores"]=len(error.record["completed_owners"])
        return observed
    except (subprocess.SubprocessError, ValueError, OSError):
        observed["hold"] = "project_reference_diamond_frozen_restore_unverified"
        return observed
    observed.update(source_validation=True, frozen_restores=5)
    return observed


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-project-diamond-source-") as directory:
        raw=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(raw,sort_keys=True))
    if not raw["source_validation"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
