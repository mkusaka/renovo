"""Offline .NET 10 lockfile comparison with deterministic inert NUPKGs."""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

from compare import load, require

SDK = "10.0.405"
PROJECT = "App.csproj"
PACKAGE = "Demo.Leaf"
OTHER = "aa"
OLD = "1.0.0"
NEW = "1.1.0"
KEEP = "2.0.0"
REVISION = "a" * 40
NESTED = "src/app/App.csproj"
CENTRAL = (
    '<Project><PropertyGroup><RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>'
    '<NuGetLockFilePath>$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json'
    '</NuGetLockFilePath></PropertyGroup></Project>'
)


def archive(package, version):
    source = (
        '<package><metadata>'
        f'<id>{package}</id><version>{version}</version>'
        '<authors>Fixture</authors><description>Inert leaf fixture</description>'
        '</metadata></package>'
    )
    result = io.BytesIO()
    with zipfile.ZipFile(result, "w") as package_zip:
        for path, content in ((package + ".nuspec", source), ("lib/net10.0/_._", "")):
            info = zipfile.ZipInfo(path, date_time=(2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            package_zip.writestr(info, content)
    return result.getvalue()


def content_hash(data):
    return base64.b64encode(hashlib.sha512(data).digest()).decode()


def project(version, custom=None):
    setting = f"<NuGetLockFilePath>{custom}</NuGetLockFilePath>" if custom else ""
    return (
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        '<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
        '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>'
        f'{setting}</PropertyGroup>\n'
        '<ItemGroup>'
        f'<PackageReference Include="{PACKAGE}" Version="{version}" />'
        f'<PackageReference Include="{OTHER}" Version="{KEEP}" />'
        '</ItemGroup>\n</Project>\n'
    )


def environment(root, dotnet):
    home = root / "home"
    home.mkdir()
    return dict(HOME=str(home), DOTNET_CLI_HOME=str(home), DOTNET_ROOT=str(dotnet.parent),
                PATH=os.environ["PATH"], DOTNET_CLI_TELEMETRY_OPTOUT="1",
                DOTNET_NOLOGO="1", DOTNET_SKIP_FIRST_TIME_EXPERIENCE="1",
                DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE="1")


def prepare(root, dotnet):
    env = environment(root, dotnet)
    # SDK selection must remain exact even on a host with newer SDKs.
    (root / "global.json").write_text(json.dumps({
        "sdk": {"version": SDK, "rollForward": "disable", "allowPrerelease": False},
    }))
    version = subprocess.run([dotnet, "--version"], cwd=root, env=env, capture_output=True,
                             check=True, timeout=20)
    require(version.stdout.decode().strip() == SDK)
    feed = root / "feed"
    feed.mkdir()
    packages = {(name, version): archive(name, version)
                for name, versions in ((PACKAGE, (OLD, NEW)), (OTHER, (KEEP,)))
                for version in versions}
    for (name, version), data in packages.items():
        (feed / f"{name.lower()}.{version}.nupkg").write_bytes(data)
    # The temporary root is generated locally. The only package source
    # is an inert local feed with no machine/user configuration inherited.
    config = root / "NuGet.Config"
    from xml.sax.saxutils import escape
    config.write_text(
        f'<configuration><packageSources><clear/><add key="local" value="{escape(str(feed))}"/>'
        '</packageSources></configuration>'
    )
    return env, config, packages


def restore(root, dotnet, env, config, label, files, lock_path, *,
            locked=False, project_file=PROJECT):
    directory = root / label
    directory.mkdir()
    for path, source in files.items():
        target = directory / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(source.encode())
    command = [dotnet, "restore", project_file, "--configfile", config,
               "--packages", directory / "packages", "--use-lock-file", "--no-http-cache",
               "-p:NuGetAudit=false", "--locked-mode" if locked else "--force-evaluate"]
    subprocess.run(command, cwd=directory, env=env, capture_output=True, check=True, timeout=60)
    for path, source in files.items():
        require((directory / path).read_bytes() == source.encode())
    return dict(files, **{lock_path: (directory / lock_path).read_bytes().decode()})


def verify_rows(files, lock_path, version, packages):
    rows = load(files[lock_path].encode())
    require(set(rows) == {"version", "dependencies"} and rows["version"] == 1)
    require(list(rows["dependencies"]) == ["net10.0"])
    dependencies = rows["dependencies"]["net10.0"]
    require(list(dependencies) == [OTHER, PACKAGE])
    for package, current in ((PACKAGE, version), (OTHER, KEEP)):
        require(dependencies[package] == {
            "type": "Direct", "requested": f"[{current}, )", "resolved": current,
            "contentHash": content_hash(packages[package, current]),
        })


def scenarios():
    for custom in (None, "locks/App.lock.json"):
        yield (PROJECT, custom or "packages.lock.json",
               {PROJECT: project(OLD, custom)}, {PROJECT: project(NEW, custom)})
    inherited = lambda version: project(version).replace(
        "<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>", "")
    yield (NESTED, "locks/App.packages.lock.json",
           {NESTED: inherited(OLD), "Directory.Build.props": CENTRAL},
           {NESTED: inherited(NEW), "Directory.Build.props": CENTRAL})
    shadow = {"Directory.Build.props": CENTRAL, "src/app/Directory.Build.props": "<Project/>"}
    yield (NESTED, "src/app/packages.lock.json",
           {NESTED: project(OLD), **shadow}, {NESTED: project(NEW), **shadow})


def branch_replay(root, binary, label, request, after, project_file, lock_path, *, reviewed_restore=False, reviewed_stage=False):
    # A separate disposable committed input roster. No generated SDK obj,
    # package cache, feed config or external source is placed in the Git tree.
    directory = root / label
    directory.mkdir()
    for path, source in request["files"].items():
        target = directory / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(source.encode())
    (directory / "README.md").write_text("synthetic NuGet branch fixture\n")
    env = {"HOME": str(root / "home"), "PATH": os.environ["PATH"], "GIT_CONFIG_GLOBAL": os.devnull,
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"}

    def git_bytes(*args):
        result = subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                      "-c", "commit.gpgSign=false", *args], cwd=directory, env=env,
                      capture_output=True, check=True, timeout=20)
        return result.stdout

    def git(*args):
        return git_bytes(*args).decode().strip()

    def native(args, body=None, *, hold=None):
        result = subprocess.run([binary, *args], cwd=directory, env={"PATH": env["PATH"]},
                                input=json.dumps(body).encode() if body is not None else b"",
                                capture_output=True, check=False, timeout=30)
        if hold:
            require(result.returncode == 1 and not result.stdout and result.stderr == hold)
            return None
        require(result.returncode == 0 and not result.stderr)
        return load(result.stdout)

    git("init", "-q", "-b", "main")
    git("add", ".")
    git("commit", "-qm", "independent old review")
    base = git("rev-parse", "HEAD")
    body = dict(request, revision=base)
    (directory / "README.md").write_text("preserve this dirty worktree\n")
    original_status = git("status", "--porcelain")
    original_tree = git("write-tree")
    first = native(["branch-nuget-lock", "leaf", base], body)
    require(first["created"] is True)
    commit = first["commit"]
    require(git("rev-parse", commit + "^") == base)
    tree = git("rev-parse", commit + "^{tree}")
    require(set(git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).splitlines())
            == {project_file, lock_path})
    candidate = {}
    for path, source in after.items():
        observed = git_bytes("show", f"{commit}:{path}")
        require(observed == source.encode())
        candidate[path] = observed.decode()
    repeat = native(["branch-nuget-lock", "leaf", base], body)
    require(repeat["created"] is False and repeat["commit"] == commit)
    require(git("status", "--porcelain") == original_status and git("write-tree") == original_tree
            and git("rev-parse", "HEAD") == base)
    if reviewed_stage:
        checked=native(["stage-check-nuget-lock","leaf",base,tree,commit],body)
        require(checked==dict(files=2,tree=tree,commit=commit,revision=base,
                              reviewed_only=True,remote_stage=False))
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    if reviewed_stage:
        native(["stage-check-nuget-lock","leaf",base,tree,commit],body,
               hold=b"renovo: NuGet reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(git("rev-parse", f"refs/renovo/recovery/{base}/{tree}") == commit)
    require(git("status", "--porcelain") == original_status and git("write-tree") == original_tree
            and git("rev-parse", "HEAD") == base)
    if reviewed_restore:
        restored = native(["restore-nuget-lock", "leaf", base, tree, commit], body)
        require(restored == dict(restored=True, commit=commit))
        require(git("rev-parse", f"refs/heads/renovo/{base}/{tree}") == commit)
        require(f"refs/renovo/recovery/{base}/{tree}" not in git("show-ref"))
        if reviewed_stage:
            checked=native(["stage-check-nuget-lock","leaf",base,tree,commit],body)
            require(checked==dict(files=2,tree=tree,commit=commit,revision=base,
                                  reviewed_only=True,remote_stage=False))
        native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
        again = native(["branch-nuget-lock", "leaf", base], body)
        require(again["created"] is False and again["commit"] == commit)
        require(git("status", "--porcelain") == original_status and git("write-tree") == original_tree
                and git("rev-parse", "HEAD") == base)
    return candidate


def replay(root, dotnet, binary, *, branch=False, reviewed_restore=False, reviewed_stage=False):
    require(not reviewed_restore or branch)
    env, config, packages = prepare(root, dotnet)
    for number, (project_file, lock_path, before_input, after_input) in enumerate(scenarios()):
        prefix = f"case-{number}"
        before = restore(root, dotnet, env, config, prefix + "-base",
                         before_input, lock_path, project_file=project_file)
        after = restore(root, dotnet, env, config, prefix + "-reference",
                        after_input, lock_path, project_file=project_file)
        verify_rows(before, lock_path, OLD, packages)
        verify_rows(after, lock_path, NEW, packages)
        snapshot = dict(files=before, config="{}",
                        releases={f"nuget:{PACKAGE}": [NEW], f"nuget:{OTHER}": [KEEP]})

        def native(command, body, *arguments, hold=None):
            result = subprocess.run([binary, command, *arguments], cwd=root, env={},
                                    input=json.dumps(body).encode(), capture_output=True, timeout=30)
            if hold:
                require(result.returncode == 1 and not result.stdout
                        and result.stderr == hold)
                return None
            require(not result.returncode and not result.stderr)
            return json.loads(result.stdout)

        deps = native("extract", snapshot)
        require(len(deps) == 2)
        dep, = [row for row in deps if row["name"] == PACKAGE]
        require(dep == dict(manager="nuget", datasource="nuget", name=PACKAGE,
                            current=OLD, file=project_file))
        native("plan", snapshot, hold=b"renovo: NuGet lock verification required\n")
        blob = packages[PACKAGE, NEW]
        approval = dict(file=project_file, package=PACKAGE, version=NEW,
                        content_hash=content_hash(blob), leaf=True)
        request = dict(
            revision=REVISION, files=before, group=dict(name="leaf", updates=[dict(dep=dep, next=NEW)]),
            trusted=[approval],
            archives=[dict(package=PACKAGE, version=NEW, nupkg_base64=base64.b64encode(blob).decode())],
        )
        patch = native("verify-nuget-lock", request, "leaf", REVISION)
        require(set(patch) == {project_file, lock_path} and before | patch == after)
        require(not native("plan", dict(snapshot, files=before | patch))["groups"])
        require(restore(root, dotnet, env, config, prefix + "-frozen", before | patch,
                        lock_path, locked=True, project_file=project_file) == after)
        false_leaf = dict(request, trusted=[dict(approval, leaf=False)])
        native("verify-nuget-lock", false_leaf, "leaf", REVISION,
               hold=b"renovo: invalid NuGet leaf transaction\n")
        native("verify-nuget-lock", dict(request, files=after), "leaf", REVISION,
               hold=b"renovo: invalid NuGet leaf transaction\n")
        if branch:
            candidate = branch_replay(root, binary, prefix + "-git", request, after, project_file, lock_path,
                                      reviewed_restore=reviewed_restore, reviewed_stage=reviewed_stage)
            require(restore(root, dotnet, env, config, prefix + "-branch-frozen", candidate,
                            lock_path, locked=True, project_file=project_file) == after)
    result = dict(sdk=SDK, independent_locks=8, byte_matches=4, frozen_restores=4, holds=8)
    if branch:
        result.update(local_branches=4, branch_exact=4, branch_retries=4, branch_frozen_restores=4,
                      generic_stage_holds=4, local_withdrawals=4, generic_restore_holds=4)
    if reviewed_restore:
        result.update(reviewed_local_restores=4, restored_stage_holds=4, restored_commit_retries=4)
    if reviewed_stage:
        result.update(reviewed_local_stage_checks=4, withdrawn_reviewed_stage_holds=4)
        if reviewed_restore:
            result.update(restored_reviewed_stage_checks=4)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--branch", action="store_true", help="also check the explicit reviewed local branch")
    parser.add_argument("--restore", action="store_true", help="also check exact receipt-bound local restore (requires --branch)")
    parser.add_argument("--stage-check", action="store_true", help="also check exact receipt-bound local stage observation (requires --branch)")
    args = parser.parse_args()
    if (args.restore or args.stage_check) and not args.branch:
        parser.error("--restore or --stage-check requires --branch")
    try:
        with tempfile.TemporaryDirectory() as root:
            result = replay(Path(root), args.dotnet.resolve(strict=True), args.binary.resolve(strict=True), branch=args.branch, reviewed_restore=args.restore, reviewed_stage=args.stage_check)
        print(json.dumps(result, sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "NuGet leaf replay failed\n")


if __name__ == "__main__":
    main()
