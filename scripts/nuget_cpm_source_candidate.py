"""Independent fixed-SDK CPM source capture; no native or Git lifecycle claim."""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile

from compare import load, require
from nuget_leaf_oracle import (
    KEEP, NEW, OLD, OTHER, PACKAGE, PROJECT, SDK, content_hash, prepare, restore,
)

PROPS = "Directory.Packages.props"
LOCK = "packages.lock.json"


def project():
    return (
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        '<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
        '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>\n'
        '<ItemGroup>'
        f'<PackageReference Include="{PACKAGE}" />'
        f'<PackageReference Include="{OTHER}" />'
        '</ItemGroup>\n</Project>\n'
    )


def props(version):
    return (
        '<Project>\n'
        '<PropertyGroup><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>'
        '</PropertyGroup>\n<ItemGroup>'
        f'<PackageVersion Include="{PACKAGE}" Version="{version}" />'
        f'<PackageVersion Include="{OTHER}" Version="{KEEP}" />'
        '</ItemGroup>\n</Project>\n'
    )


def sha256(source):
    if isinstance(source, str):
        source = source.encode()
    return hashlib.sha256(source).hexdigest()


def observed_rows(files, version, packages):
    # Observe, rather than silently coercing, lock version, framework spelling,
    # ordering and additional metadata. A larger scope is not accepted here.
    parsed = load(files[LOCK].encode())
    require(set(parsed) == {"version", "dependencies"})
    require(type(parsed["version"]) is int and len(parsed["dependencies"]) == 1)
    framework, rows = next(iter(parsed["dependencies"].items()))
    require(set(rows) == {PACKAGE, OTHER})
    for name, current in ((PACKAGE, version), (OTHER, KEEP)):
        row = rows[name]
        require(row["type"] == "Direct" and row["resolved"] == current)
        require(row["requested"] == f"[{current}, )")
        require(row["contentHash"] == content_hash(packages[name, current]))
    return parsed["version"], framework, rows


def capture(root, dotnet):
    env, config, packages = prepare(root, dotnet)
    before = restore(root, dotnet, env, config, "before", {PROJECT: project(), PROPS: props(OLD)}, LOCK)
    after = restore(root, dotnet, env, config, "after", {PROJECT: project(), PROPS: props(NEW)}, LOCK)
    require(set(before) == set(after) == {PROJECT, PROPS, LOCK})
    require(before[PROJECT] == after[PROJECT] == project())
    require(before[PROPS] == props(OLD) and after[PROPS] == props(NEW))
    require(before[PROPS].replace(f'Version="{OLD}"', f'Version="{NEW}"', 1) == after[PROPS])
    old_schema, old_framework, old_rows = observed_rows(before, OLD, packages)
    new_schema, new_framework, new_rows = observed_rows(after, NEW, packages)
    require(old_schema == new_schema and old_framework == new_framework)
    require(list(old_rows) == list(new_rows) and old_rows[OTHER] == new_rows[OTHER])
    require(set(old_rows[PACKAGE]) == set(new_rows[PACKAGE]))
    require(all(old_rows[PACKAGE][key] == new_rows[PACKAGE][key]
                for key in old_rows[PACKAGE].keys() - {"requested", "resolved", "contentHash"}))
    frozen = restore(root, dotnet, env, config, "frozen", after, LOCK, locked=True)
    require(frozen == after)
    # Preserve original lock bytes and metadata exactly, never normalize them
    # into the pre-existing v1 direct-project renderer to manufacture a match.
    return dict(
        sdk=SDK, scope="synthetic-single-project-cpm", reference_locks=2, frozen_restores=1,
        native_verification=False, local_lifecycle=False, whole_original_project=False, remote_stage=False,
        lock_schema=old_schema, framework=old_framework, lock_order=list(old_rows),
        changed_paths=[PROPS, LOCK], unchanged_paths=[PROJECT],
        before=before, after=after,
        before_sha256={path: sha256(source) for path, source in before.items()},
        after_sha256={path: sha256(source) for path, source in after.items()},
        archives=[dict(package=name, version=version, size=len(data), sha256=sha256(data),
                       content_hash=content_hash(data)) for (name, version), data in sorted(packages.items())],
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-nuget-cpm-source-") as directory:
        result = capture(Path(directory), args.dotnet.resolve(strict=True))
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
