"""Source-only capture of a CPM ProjectReference chain and direct overlap.

Distinct from the fixed legacy Serilog fixture (archives not supplied).
No native implementation or local lifecycle implied by source capture.
"""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from nuget_cpm_source_candidate import props, sha256, PROPS
from nuget_leaf_oracle import SDK, PACKAGE, OTHER, OLD, NEW, KEEP, prepare, content_hash

OWNERS = {
    "src/core/Core.csproj": ("src/core/packages.lock.json", (PACKAGE,), ()),
    "src/mid/Mid.csproj": ("src/mid/packages.lock.json", (OTHER,), ("../core/Core.csproj",)),
    "src/app/App.csproj": ("src/app/packages.lock.json", (PACKAGE,), ("../mid/Mid.csproj",)),
    "tools/trace/Trace.csproj": ("tools/trace/packages.lock.json", (OTHER,), ()),
}
CORE="src/core/Core.csproj"
MID="src/mid/Mid.csproj"
APP="src/app/App.csproj"
AFFECTED={OWNERS[path][0] for path in (CORE,MID,APP)}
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
    for project_file, (lock_path, _, _) in OWNERS.items():
        command = [dotnet, "restore", project_file, "--configfile", config,
                   "--packages", root / "packages", "--use-lock-file", "--no-http-cache",
                   "-p:NuGetAudit=false", "--locked-mode" if frozen is not None else "--force-evaluate"]
        subprocess.run(command, cwd=root, env=env, capture_output=True, check=True, timeout=60)
        # The same shared root is restored in order, not unrelated
        # single-project captures. Earlier sibling locks must stay exact.
        if frozen is not None:
            require((root / lock_path).read_bytes() == frozen[lock_path].encode())
        else:
            files[lock_path] = (root / lock_path).read_bytes().decode()
        for path, contents in files.items():
            require((root / path).read_bytes() == contents.encode())
    require(set(files) == set(source) | locks)
    return files


def observe(files, version, packages):
    result={}
    for project_file,(lock_path,names,_) in OWNERS.items():
        parsed=load(files[lock_path].encode())
        require(set(parsed)=={"version","dependencies"})
        require(type(parsed["version"]) is int and len(parsed["dependencies"])==1)
        framework,rows=next(iter(parsed["dependencies"].items()))
        direct=set(names)
        expected_project_rows={"core":{PACKAGE:f"[{version}, )"}} if project_file in (MID,APP) else {}
        transitive=set()
        if project_file==MID:
            transitive={PACKAGE}
        elif project_file==APP:
            transitive={OTHER}
            # NuGet SDK 10 schema-2 Project→Project edge value is still
            # unobserved in this fixture. Read the exact value, do not
            # rewrite it or use it as a native expected serializer yet.
            mid=rows.get("mid",{}).get("dependencies",{})
            require(mid.get("core") in ("1.0.0","[1.0.0, )"))
            expected_project_rows["mid"]={OTHER:f"[{KEEP}, )","core":mid["core"]}
        require(set(rows)==direct|transitive|set(expected_project_rows))
        for project_name,dependencies in expected_project_rows.items():
            require(rows[project_name]==dict(type="Project",dependencies=dependencies))
        for name,kind in [(p,"Direct") for p in direct]+[(p,"CentralTransitive") for p in transitive]:
            current=version if name==PACKAGE else KEEP
            require(rows[name]==dict(type=kind,requested=f"[{current}, )",resolved=current,
                                     contentHash=content_hash(packages[name,current])))
        result[project_file]=dict(lock=lock_path,schema=parsed["version"],framework=framework,
                                  row_order=list(rows),rows=rows)
    return result


def capture(root, dotnet):
    env, config, packages = prepare(root, dotnet)
    before = restore_roster(root / "before", dotnet, env, config, OLD)
    after = restore_roster(root / "after", dotnet, env, config, NEW)
    # Always retain actual generated raw source bytes if the bounded
    # comparison detects an unsupported lock shape. Do not rerun or coerce.
    observed = dict(sdk=SDK, scope="synthetic-canonical-cpm-project-reference-chain-overlap", root_projects=list(OWNERS),
                    reference_locks=8, frozen_restores=0, before=before, after=after,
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
        observed["hold"] = "unsupported_actual_project_reference_chain_lock_shape"
        return observed
    try:
        require(restore_roster(root / "frozen", dotnet, env, config, NEW, frozen=after) == after)
    except (subprocess.SubprocessError, ValueError, OSError):
        observed["hold"] = "project_reference_chain_frozen_restore_unverified"
        return observed
    observed.update(source_validation=True, frozen_restores=4)
    return observed


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-project-chain-source-") as directory:
        raw=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(raw,sort_keys=True))
    if not raw["source_validation"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
