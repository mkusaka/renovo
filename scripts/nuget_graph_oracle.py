"""Independent NuGet graph-preserving replay using inert local NUPKGs only."""
import argparse
import base64
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
from xml.sax.saxutils import escape
import zipfile

from compare import require
import nuget_leaf_oracle as leaf

TOP = "Demo.Top"
MIDDLE = "Demo.Middle"
DEEP = "Demo.Deep"
OLD = "1.0.0"
NEW = "1.1.0"
CHANGED = "1.2.0"
BOUNDED_OLD = "1.3.0"
BOUNDED_NEW = "1.4.0"
MID_OLD = "2.0.0"
MID_NEW = "2.1.0"
LOCK = "packages.lock.json"
FRAMEWORK = "net10.0"


def archive(name, version, dependencies):
    graph = ""
    if dependencies:
        graph = ('<dependencies><group targetFramework="net10.0">' + "".join(
            f'<dependency id="{escape(package)}" version="{escape(constraint)}" />'
            for package, constraint in sorted(dependencies.items())
        ) + '</group></dependencies>')
    nuspec = (f'<package><metadata><id>{name}</id><version>{version}</version>'
              '<authors>Fixture</authors><description>Inert graph fixture</description>'
              f'{graph}</metadata></package>')
    output = io.BytesIO()
    with zipfile.ZipFile(output, "w") as z:
        for path, content in ((name + ".nuspec", nuspec), ("lib/net10.0/_._", "")):
            entry = zipfile.ZipInfo(path, date_time=(2020, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(entry, content)
    return output.getvalue()


def project(version, middle=None):
    direct = f'<PackageReference Include="{MIDDLE}" Version="{middle}" />' if middle else ""
    return ('<Project Sdk="Microsoft.NET.Sdk">\n<PropertyGroup><TargetFramework>net10.0</TargetFramework>'
            '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>\n'
            f'<ItemGroup>{direct}<PackageReference Include="{TOP}" Version="{version}" /></ItemGroup>\n'
            '</Project>\n')


def check_rows(files, version, middle, middle_direct, packages, blobs):
    document = json.loads(files[LOCK])
    require(document["version"] == 1 and list(document["dependencies"]) == [FRAMEWORK])
    rows = document["dependencies"][FRAMEWORK]
    require(list(rows) == ([MIDDLE, TOP, DEEP] if middle_direct else [TOP, DEEP, MIDDLE]))
    for pkg, pin in [(DEEP, "3.0.0"), (MIDDLE, middle), (TOP, version)]:
        direct = pkg == TOP or (middle_direct and pkg == MIDDLE)
        expected = dict(type="Direct" if direct else "Transitive",
                        resolved=pin, contentHash=leaf.content_hash(blobs[pkg, pin]))
        if direct:
            expected["requested"] = f"[{pin}, )"
        deps = packages[pkg, pin]
        if deps:
            expected["dependencies"] = deps
        require(rows[pkg] == expected)
    return rows


def fixtures(root, dotnet):
    env, config, _ = leaf.prepare(root, dotnet)
    packages = {
        (DEEP, "3.0.0"): {},
        (MIDDLE, MID_OLD): {DEEP: "[3.0.0]"},
        (MIDDLE, MID_NEW): {DEEP: "[3.0.0]"},
        (TOP, OLD): {MIDDLE: "[2.0.0]"},
        (TOP, NEW): {MIDDLE: "[2.0.0]"},
        (TOP, CHANGED): {MIDDLE: "2.1.0"},
        (TOP, BOUNDED_OLD): {MIDDLE: "[2.0.0, 3.0.0)"},
        (TOP, BOUNDED_NEW): {MIDDLE: "[2.0.0, 3.0.0)"},
    }
    blobs = {}
    for (package, version), deps in packages.items():
        blob = archive(package, version, deps)
        blobs[package, version] = blob
        (root / "feed" / f"{package.lower()}.{version}.nupkg").write_bytes(blob)
    cases = [(OLD, MID_OLD, False), (NEW, MID_OLD, False), (CHANGED, MID_NEW, False),
             (OLD, MID_OLD, True), (NEW, MID_OLD, True),
             (BOUNDED_OLD, MID_OLD, False), (BOUNDED_NEW, MID_OLD, False)]
    locks = {}
    for version, middle, direct in cases:
        label = f"graph-{version}-{'direct' if direct else 'transitive'}"
        files = leaf.restore(root, dotnet, env, config, label,
                             {leaf.PROJECT: project(version, middle if direct else None)}, LOCK)
        check_rows(files, version, middle, direct, packages, blobs)
        require(leaf.restore(root, dotnet, env, config, label + "-frozen",
                             files, LOCK, locked=True) == files)
        locks[version, direct] = files
    original = json.loads(locks[OLD, False][LOCK])["dependencies"][FRAMEWORK]
    updated = json.loads(locks[NEW, False][LOCK])["dependencies"][FRAMEWORK]
    changed = json.loads(locks[CHANGED, False][LOCK])["dependencies"][FRAMEWORK]
    require(original[DEEP] == updated[DEEP] and original[MIDDLE] == updated[MIDDLE])
    require(original[MIDDLE] != changed[MIDDLE] and original[DEEP] == changed[DEEP])
    return env, config, packages, blobs, locks


def mixed_fixture(root, dotnet):
    """NuGet sorts graph rows by ID ignoring case but dependency keys ordinally."""
    root.mkdir()
    env, config, _ = leaf.prepare(root, dotnet)
    deps = {"Beta.Pkg": "[1.0.0]", "alpha.Pkg": "[1.0.0]", "zeta.pkg": "[1.0.0]"}
    blobs = {(package, "1.0.0"): archive(package, "1.0.0", {}) for package in deps}
    for version in (OLD, NEW):
        blobs[TOP, version] = archive(TOP, version, deps)
    for (package, version), blob in blobs.items():
        (root / "feed" / f"{package.lower()}.{version}.nupkg").write_bytes(blob)
    locks = {}
    for version in (OLD, NEW):
        files = leaf.restore(root, dotnet, env, config, f"mixed-{version}",
                             {leaf.PROJECT: project(version)}, LOCK)
        rows = json.loads(files[LOCK])["dependencies"][FRAMEWORK]
        require(list(rows) == [TOP, "alpha.Pkg", "Beta.Pkg", "zeta.pkg"])
        require(list(rows[TOP]["dependencies"]) == list(deps))
        require(rows[TOP] == dict(type="Direct", requested=f"[{version}, )", resolved=version,
                                  contentHash=leaf.content_hash(blobs[TOP, version]), dependencies=deps))
        for package in deps:
            require(rows[package] == dict(type="Transitive", resolved="1.0.0",
                        contentHash=leaf.content_hash(blobs[package, "1.0.0"])))
        require(leaf.restore(root, dotnet, env, config, f"mixed-frozen-{version}",
                             files, LOCK, locked=True) == files)
        locks[version] = files
    return env, config, deps, blobs, locks


def graph_branch_replay(root, binary, label, request, patch, index, *, reviewed_stage=False, reviewed_restore=False):
    # Actual local Git candidate, using only the independently reviewed
    # original pair. No SDK cache/obj/feed metadata enters the repository.
    directory=root/label
    directory.mkdir()
    def write(path,raw):
        dest=directory/path
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(raw.encode())
    for path,source in request["files"].items():
        write(path,source)
    write("README.md","base\n")
    write("notes.txt","base\n")
    git_env=dict(PATH=os.environ["PATH"],HOME=str(root/"home"),GIT_CONFIG_NOSYSTEM="1",
                 GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT="0")
    def git_bytes(*args):
        out=subprocess.run(["git","-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
                            "-c","commit.gpgSign=false",*args],cwd=directory,env=git_env,
                           capture_output=True,check=True,timeout=30)
        return out.stdout
    def git(*args):
        return git_bytes(*args).decode().strip()
    def native(args,body=None,hold=None):
        out=subprocess.run([binary,*args],cwd=directory,env={"PATH":os.environ["PATH"]},
                          input=json.dumps(body).encode() if body is not None else b"",
                          capture_output=True,timeout=30)
        if hold:
            require(out.returncode==1 and not out.stdout and out.stderr==hold)
            return None
        require(not out.returncode and not out.stderr)
        return json.loads(out.stdout)
    git("init","-q","-b","main","--object-format="+("sha1" if index%2==0 else "sha256"))
    git("add",".")
    git("commit","-qm","independent graph review")
    base=git("rev-parse","HEAD")
    body=dict(request,revision=base)
    for path in patch:
        write(path,"dirty reviewed input\n")
    write("README.md","dirty readme\n")
    write("notes.txt","staged note\n")
    git("add","notes.txt")
    status,index_tree=git("status","--porcelain"),git("write-tree")
    first=native(["branch-nuget-graph","graph",base],body)
    require(first["created"] is True)
    commit=first["commit"]
    tree=git("rev-parse",commit+"^{tree}")
    require(git("rev-parse",commit+"^")==base and first["branch"]==f"renovo/{base}/{tree}")
    require(set(git("diff","--name-only",base,commit).splitlines())==set(patch))
    candidate={}
    for path,original in body["files"].items():
        observed=git_bytes("show",f"{commit}:{path}").decode()
        require(observed==patch.get(path,original))
        candidate[path]=observed
    repeated=native(["branch-nuget-graph","graph",base],body)
    require(repeated["created"] is False and repeated["commit"]==commit)
    reviewed=["stage-check-nuget-graph","graph",base,tree,commit]
    recover=["restore-nuget-graph","graph",base,tree,commit]
    stage_receipt=dict(files=2,tree=tree,commit=commit,revision=base,reviewed_only=True,remote_stage=False)
    if reviewed_stage:
        refs=git("show-ref")
        require(native(reviewed,body)==stage_receipt and git("show-ref")==refs)
    if reviewed_restore:
        native(recover,body,hold=b"renovo: NuGet graph restoration failed\n")
    native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local",base,tree,commit])["restored"] is False)
    if reviewed_stage:
        native(reviewed,body,hold=b"renovo: NuGet graph reviewed local stage check failed\n")
    native(["restore-local",base,tree,commit],hold=b"renovo: NuGet lock verification required\n")
    require(git("rev-parse",f"refs/renovo/recovery/{base}/{tree}")==commit)
    native(["branch-nuget-graph","graph",base],body,hold=b"renovo: NuGet graph branch publication failed\n")
    if reviewed_restore:
        require(native(recover,body)==dict(restored=True,commit=commit))
        if reviewed_stage:
            require(native(reviewed,body)==stage_receipt)
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        repeated=native(["branch-nuget-graph","graph",base],body)
        require(repeated["created"] is False and repeated["commit"]==commit)
        native(recover,body,hold=b"renovo: NuGet graph restoration failed\n")
    require(git("status","--porcelain")==status and git("write-tree")==index_tree
            and git("rev-parse","HEAD")==base)
    return candidate


def replay(root, dotnet, binary=None, graph=False, *, branch=False, reviewed_stage=False, reviewed_restore=False):
    require(not (reviewed_stage or reviewed_restore) or branch)
    env, config, packages, blobs, locks = fixtures(root, dotnet)
    mixed_root = root / "mixed"
    mixed_env, mixed_config, mixed_deps, mixed_blobs, mixed_locks = mixed_fixture(mixed_root, dotnet)
    metrics = dict(independent_locks=9, frozen_reference=9, unchanged_transitive=2,
                   changed_transitive=1, mixed_case_rows=2)
    if binary is None:
        return metrics

    def invoke(command, body, *args, hold=None):
        out = subprocess.run([binary, command, *args], cwd=root, env={}, capture_output=True,
                             timeout=30, input=json.dumps(body).encode())
        if hold:
            require(out.returncode == 1 and not out.stdout and out.stderr == hold)
            return None
        require(not out.returncode and not out.stderr)
        return json.loads(out.stdout)

    leaf_hold = b"renovo: invalid NuGet leaf transaction\n"
    graph_hold = b"renovo: invalid NuGet graph transaction\n"
    branch_count=0
    for source, target, direct in [(OLD, NEW, False), (OLD, CHANGED, False),
                                   (OLD, NEW, True), (BOUNDED_OLD, BOUNDED_NEW, False)]:
        before = locks[source, direct]
        receipt = dict(file=leaf.PROJECT, package=TOP, version=target,
                       content_hash=leaf.content_hash(blobs[TOP, target]))
        dep = dict(manager="nuget", datasource="nuget", file=leaf.PROJECT,
                   name=TOP, current=source)
        releases = {f"nuget:{TOP}": [target], f"nuget:{MIDDLE}": [MID_OLD]}
        snapshot = dict(files=before, config="{}", releases=releases)
        deps = invoke("extract", snapshot)
        expected = [dep]
        if direct:
            expected.append(dict(dep, name=MIDDLE, current=MID_OLD))
        require(sorted(deps, key=lambda row: row["name"]) ==
                sorted(expected, key=lambda row: row["name"]))
        invoke("plan", snapshot, hold=b"renovo: NuGet lock verification required\n")
        data = dict(revision=leaf.REVISION, files=before,
                    group=dict(name="graph", updates=[dict(dep=dep, next=target)]),
                    trusted=[dict(receipt, leaf=False)],
                    archives=[dict(package=TOP, version=target,
                                   nupkg_base64=base64.b64encode(blobs[TOP, target]).decode())])
        # A legacy explicit leaf verifier must still hold either assertion.
        invoke("verify-nuget-lock", data, "graph", leaf.REVISION, hold=leaf_hold)
        invoke("verify-nuget-lock", dict(data, trusted=[dict(receipt, leaf=True)]),
               "graph", leaf.REVISION, hold=leaf_hold)
        if not graph:
            continue
        request = dict(data, trusted=[dict(receipt, framework=FRAMEWORK,
                                          dependencies=packages[TOP, target])])
        if target == CHANGED:
            invoke("verify-nuget-graph", request, "graph", leaf.REVISION, hold=graph_hold)
            if branch:
                invoke("branch-nuget-graph", request, "graph", leaf.REVISION, hold=graph_hold)
            continue
        patch = invoke("verify-nuget-graph", request, "graph", leaf.REVISION)
        require(patch == locks[target, direct])
        require(not invoke("plan", dict(snapshot, files=patch))["groups"])
        require(leaf.restore(root, dotnet, env, config, f"graph-native-frozen-{target}-{direct}",
                             patch, LOCK, locked=True) == patch)
        invoke("verify-nuget-graph", dict(request, files=patch), "graph", leaf.REVISION,
               hold=graph_hold)
        if branch:
            candidate=graph_branch_replay(root,binary,f"graph-local-{target}-{direct}",request,patch,branch_count,
                                          reviewed_stage=reviewed_stage,reviewed_restore=reviewed_restore)
            require(leaf.restore(root,dotnet,env,config,f"graph-local-frozen-{target}-{direct}",
                                 candidate,LOCK,locked=True)==candidate)
            branch_count+=1
    source = mixed_locks[OLD]
    desc = dict(manager="nuget", datasource="nuget", file=leaf.PROJECT, name=TOP, current=OLD)
    snapshot = dict(files=source, config="{}", releases={f"nuget:{TOP}": [NEW]})
    require(invoke("extract", snapshot) == [desc])
    invoke("plan", snapshot, hold=b"renovo: NuGet lock verification required\n")
    blob = mixed_blobs[TOP, NEW]
    receipt = dict(file=leaf.PROJECT, package=TOP, version=NEW, content_hash=leaf.content_hash(blob))
    data = dict(revision=leaf.REVISION, files=source,
                group=dict(name="graph", updates=[dict(dep=desc, next=NEW)]),
                trusted=[dict(receipt, leaf=False)],
                archives=[dict(package=TOP, version=NEW, nupkg_base64=base64.b64encode(blob).decode())])
    for asserted in (False, True):
        invoke("verify-nuget-lock", dict(data, trusted=[dict(receipt, leaf=asserted)]),
               "graph", leaf.REVISION, hold=leaf_hold)
    if graph:
        request=dict(data, trusted=[dict(receipt, framework=FRAMEWORK,dependencies=mixed_deps)])
        patch = invoke("verify-nuget-graph", request, "graph", leaf.REVISION)
        require(patch == mixed_locks[NEW] and not invoke("plan", dict(snapshot, files=patch))["groups"])
        require(leaf.restore(mixed_root, dotnet, mixed_env, mixed_config, "mixed-native-frozen",
                             patch, LOCK, locked=True) == patch)
        if branch:
            candidate=graph_branch_replay(mixed_root,binary,"mixed-local",request,patch,branch_count,
                                          reviewed_stage=reviewed_stage,reviewed_restore=reviewed_restore)
            require(leaf.restore(mixed_root,dotnet,mixed_env,mixed_config,"mixed-local-frozen",
                                 candidate,LOCK,locked=True)==candidate)
            branch_count+=1
    metrics.update(leaf_holds=10, extract_matches=5, ordinary_holds=5)
    if graph:
        metrics.update(graph_byte_matches=4, graph_frozen=4, replans_empty=4,
                       changed_graph_hold=1, stale_graph_holds=3)
    if branch:
        require(branch_count==4)
        metrics.update(reviewed_local_graph_branches=4,branch_exact_pairs=4,branch_frozen=4,
                       branch_retries=4,generic_stage_holds=4,withdrawals=4,
                       generic_restore_holds=4,withdrawn_republish_holds=4,changed_graph_branch_hold=1)
    if reviewed_stage:
        metrics.update(reviewed_graph_stage_checks=4,withdrawn_reviewed_graph_stage_holds=4)
    if reviewed_restore:
        metrics.update(reviewed_graph_restores=4,restored_generic_graph_stage_holds=4,
                       restored_graph_commit_retries=4,live_graph_restore_holds=8)
        if reviewed_stage:
            metrics.update(restored_reviewed_graph_stage_checks=4)
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dotnet", type=Path, required=True)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--graph", action="store_true")
    parser.add_argument("--branch",action="store_true",help="also compare explicit reviewed graph local branches")
    parser.add_argument("--stage-check",action="store_true",help="also compare reviewed local graph inspection (requires --branch)")
    parser.add_argument("--restore",action="store_true",help="also compare reviewed local graph recovery (requires --branch)")
    args = parser.parse_args()
    if (args.stage_check or args.restore) and not args.branch:
        parser.error("--stage-check or --restore requires --branch")
    if args.branch and (not args.graph or args.binary is None):
        parser.error("--branch requires --graph and --binary")
    try:
        require(not args.graph or args.binary is not None)
        with tempfile.TemporaryDirectory() as root:
            result = replay(Path(root), args.dotnet.resolve(strict=True),
                            args.binary.resolve(strict=True) if args.binary else None, args.graph, branch=args.branch,
                            reviewed_stage=args.stage_check,reviewed_restore=args.restore)
        print(json.dumps(result, sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "NuGet graph replay failed\n")


if __name__ == "__main__":
    main()
