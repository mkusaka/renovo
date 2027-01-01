"""Source-only capture of ordinary repository non-target regular source/doc preservation around shared CPM graph.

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
    "src/left/Left.csproj": ("src/left/packages.lock.json", (OTHER,), ("../core/Core.csproj",)),
    "src/right/Right.csproj": ("src/right/packages.lock.json", (PACKAGE,), ("../core/Core.csproj",)),
    "tools/trace/Trace.csproj": ("tools/trace/packages.lock.json", (OTHER,), ()),
}
CORE="src/core/Core.csproj"
LEFT="src/left/Left.csproj"
RIGHT="src/right/Right.csproj"
AFFECTED={OWNERS[path][0] for path in (CORE,LEFT,RIGHT)}
UNAFFECTED={OWNERS["tools/trace/Trace.csproj"][0]}
EXTRAS={
    "README.md":"# Inert CPM ordinary repository fixture\n",
    "docs/notes.md":"Regular read-only fixture notes.\n",
    "src/core/Core.cs":"// Inert source bytes; no build or code execution.\n",
    "src/left/Left.cs":"// Unchanged left source bytes.\n",
    "src/right/Right.cs":"// Unchanged right source bytes.\n",
    "tools/trace/Trace.cs":"// Unchanged independent owner source bytes.\n",
}
REFERENCE=Path(__file__).resolve().parent.parent/"fixtures/nuget-cpm-source/project-fanout-sdk-10.0.405.reference.json"
REFERENCE_SHA="8bf6ea3debfcec08ad3064b9a75cc2f4bf6b00c4c5d686799c327f3771aeecef"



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
    files.update(EXTRAS)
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


def observe(files,version,packages):
    def row(kind,name,current):
        return dict(type=kind,requested=f"[{current}, )",resolved=current,
                    contentHash=content_hash(packages[name,current]))
    core=dict(type="Project",dependencies={PACKAGE:f"[{version}, )"})
    expected={
        CORE: {PACKAGE:row("Direct",PACKAGE,version)},
        LEFT: {OTHER:row("Direct",OTHER,KEEP),"core":core,
               PACKAGE:row("CentralTransitive",PACKAGE,version)},
        RIGHT: {PACKAGE:row("Direct",PACKAGE,version),"core":core},
        "tools/trace/Trace.csproj": {OTHER:row("Direct",OTHER,KEEP)},
    }
    result={}
    for project_file,(lock_path,_,_) in OWNERS.items():
        parsed=load(files[lock_path].encode())
        require(parsed==dict(version=2,dependencies={"net10.0":expected[project_file]}))
        rows=parsed["dependencies"]["net10.0"]
        require(list(rows)==list(expected[project_file]))
        result[project_file]=dict(lock=lock_path,schema=2,framework="net10.0",row_order=list(rows),rows=rows)
    return result


def capture(root, dotnet):
    env, config, packages = prepare(root, dotnet)
    before = restore_roster(root / "before", dotnet, env, config, OLD)
    after = restore_roster(root / "after", dotnet, env, config, NEW)
    # Always retain actual generated raw source bytes if the bounded
    # comparison detects an unsupported lock shape. Do not rerun or coerce.
    observed = dict(sdk=SDK, scope="synthetic-cpm-shared-target-ordinary-repository", root_projects=list(OWNERS),
                    reference_locks=8, frozen_restores=0, before=before, after=after,
                    before_sha256={path:sha256(value) for path,value in before.items()},
                    after_sha256={path:sha256(value) for path,value in after.items()},
                    source_validation=False, native_verification=False, local_lifecycle=False,
                    whole_original_project=False, remote_stage=False,
                    archives=[dict(package=name,version=version,size=len(data),sha256=sha256(data),
                                   content_hash=content_hash(data)) for (name,version),data in sorted(packages.items())])
    try:
        require(set(before) == set(after))
        raw=REFERENCE.read_bytes()
        require(sha256(raw)==REFERENCE_SHA)
        prior=load(raw)
        require(set(before)==set(prior["before"])|set(EXTRAS))
        require(all(before[path]==contents for path,contents in prior["before"].items()))
        require(all(after[path]==contents for path,contents in prior["after"].items()))
        require(all(before[path]==after[path]==contents for path,contents in EXTRAS.items()))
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
        observed.update(old_observed=old,new_observed=new,changed_paths=changed,unchanged_paths=sorted(set(OWNERS) | UNAFFECTED | set(EXTRAS)), unaffected_locks=sorted(UNAFFECTED), non_target_regular=sorted(EXTRAS), prior_fanout_source_sha256=REFERENCE_SHA)
    except (ValueError, KeyError, TypeError, AttributeError):
        observed["hold"] = "unsupported_actual_ordinary_repository_lock_shape"
        return observed
    try:
        require(restore_roster(root / "frozen", dotnet, env, config, NEW, frozen=after) == after)
    except (subprocess.SubprocessError, ValueError, OSError):
        observed["hold"] = "ordinary_repository_frozen_restore_unverified"
        return observed
    observed.update(source_validation=True, frozen_restores=4)
    return observed


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-ordinary-repo-source-") as directory:
        raw=capture(Path(directory),args.dotnet.resolve(strict=True))
    print(json.dumps(raw,sort_keys=True))
    if not raw["source_validation"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
