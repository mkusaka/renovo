"""Native exact ordinary explicit custom/inherited lock topology local lifecycle."""
import argparse
import base64
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from nuget_leaf_oracle import content_hash, OLD, NEW, KEEP, OTHER, archive as leaf_archive
from nuget_cpm_package_topology_source_candidate import prepare, PACKAGE, GRAPH, graph_archive
from nuget_leaf_oracle import restore


FIXTURE = Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/non-cpm-inherited-custom-topology-sdk-10.0.405.reference.json"
BAD = b"renovo: invalid NuGet static lock package topology transaction\n"


def replay(root, binary, dotnet, source, case, object_format):
    before,after=case["before"],case["after"]
    project_path,lock_path=case["project_path"],case["lock_path"]
    changes={project_path,lock_path}
    directory = root / "repo"
    directory.mkdir()
    home = root / "git-home"
    home.mkdir()
    env = {"HOME": str(home), "PATH": os.environ["PATH"], "GIT_CONFIG_GLOBAL": os.devnull,
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"}

    def git(*args):
        return subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                               "-c", "commit.gpgSign=false", *args], cwd=directory, env=env,
                              capture_output=True, check=True, timeout=20).stdout

    def native(args, body=None, *, hold=None):
        result = subprocess.run([binary, *args], cwd=directory, env=env,
                                input=json.dumps(body).encode() if body is not None else b"",
                                capture_output=True, timeout=30)
        if hold is not None:
            require(result.returncode == 1 and not result.stdout and result.stderr == hold)
            return None
        require(result.returncode == 0 and not result.stderr)
        if args == ["extract"]:
            extracted = json.loads(result.stdout)
            require(isinstance(extracted, list))
            return extracted
        return load(result.stdout)

    for path, contents in before.items():
        target = directory / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(contents.encode())
    (directory / "README.md").write_text("base readme\n")
    (directory / "notes.txt").write_text("base note\n")
    git("init", "-q", "-b", "main", f"--object-format={object_format}")
    git("add", ".")
    git("commit", "-qm", "independent old shared CPM source")
    base = git("rev-parse", "HEAD").decode().strip()
    if dotnet is not None:
        sdk_env, config, packages = prepare(root, dotnet)
    else:
        # These are byte-exact deterministic fixture archives. Do not
        # invoke, locate or infer availability of any SDK in fixed mode.
        packages={(name,version):
                  (leaf_archive(name,version) if name==OTHER else graph_archive(name,version,deps))
                  for (name,version),deps in GRAPH.items()}
    trusted, archives = [], []
    for row in source["archives"]:
        package, version = row["package"], row["version"]
        data = packages[package,version]
        require(hashlib.sha256(data).hexdigest() == row["sha256"] and len(data) == row["size"])
        require(content_hash(data) == row["content_hash"])
        trusted.append(dict(file=project_path, package=package, version=version, content_hash=row["content_hash"], framework=row["framework"], dependencies=row["dependencies"]))
        archives.append(dict(package=package, version=version, nupkg_base64=base64.b64encode(data).decode()))
    dep = dict(manager="nuget", datasource="nuget", file=project_path, name=PACKAGE, current=OLD)
    snapshot = dict(files=before, config="{}", releases={f"nuget:{PACKAGE}":[NEW], f"nuget:{OTHER}":[KEEP]})
    require(dep in native(["extract"], snapshot))
    native(["plan"], snapshot, hold=b"renovo: NuGet lock verification required\n")
    request = dict(revision=base, files=before, group=dict(name="leaf", updates=[dict(dep=dep,next=NEW)]),
                   trusted=trusted, archives=archives)
    expected = {path: after[path] for path in sorted(changes)}
    require(native(["verify-nuget-static-package-topology", "leaf", base], request) == expected)
    require(native(["verify-nuget-static-package-topology", "leaf", base], request) == expected)
    native(["verify-nuget-graph", "leaf", base], request, hold=b"renovo: invalid NuGet graph transaction\n")
    native(["verify-nuget-package-topology", "leaf", base], request, hold=b"renovo: invalid NuGet package topology transaction\n")
    controls = [
        lambda x: x["files"].pop(project_path),
        lambda x: x["files"].pop(lock_path),
        lambda x: x["files"].update({"Other.csproj": before[project_path]}),
        lambda x: x["files"].update({project_path: after[project_path]}),
        lambda x: x["files"].update({lock_path: after[lock_path]}),
        lambda x: x["files"].update({lock_path: before[lock_path].replace('"version": 1','"version": 2')}),
        lambda x: x["files"].update({lock_path: before[lock_path].replace('"Transitive"','"CentralTransitive"')}),
        lambda x: x["files"].update({lock_path: before[lock_path].replace('"Demo.Middle": "[2.0.0]"','"Demo.Middle": "[4.0.0]"')}),
        lambda x: x["trusted"].pop(),
        lambda x: x["archives"].pop(),
        lambda x: x["trusted"][0].update(file="Other.csproj"),
        lambda x: x["trusted"][0].update(framework="net9.0"),
        lambda x: x["trusted"][0].update(content_hash=x["trusted"][1]["content_hash"]),
        lambda x: x["trusted"].append(copy.deepcopy(x["trusted"][0])),
        lambda x: x["archives"].append(copy.deepcopy(x["archives"][0])),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"Demo.Middle":"[2.0.0, )"}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"Demo.Unknown":"[2.1.0]"}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"demo.middle":"[2.1.0]"}),
    ]
    if "Directory.Build.props" in before:
        controls.extend((
            lambda x: x["files"].pop("Directory.Build.props"),
            lambda x: x["files"].update({"Directory.Build.props": before["Directory.Build.props"].replace("locks/","other/")}),
            lambda x: x["files"].update({"Directory.Build.props": '<Project><Import Project="unknown.props"/></Project>'}),
        ))
    else:
        controls.extend((
            lambda x: x["files"].update({project_path: before[project_path].replace("locks/App.lock.json","other/App.lock.json")}),
            lambda x: x["files"].update({project_path: before[project_path].replace("locks/App.lock.json","$(OtherPath)")}),
        ))
    for mutate in controls:
        invalid = copy.deepcopy(request)
        mutate(invalid)
        native(["verify-nuget-static-package-topology", "leaf", base], invalid, hold=BAD)
    (directory / project_path).write_text(before[project_path] + "\n")
    (directory / "README.md").write_text("ordinary dirty readme\n")
    (directory / "notes.txt").write_text("ordinary staged note\n")
    git("add", "notes.txt")
    initial_status, initial_index = git("status", "--porcelain"), git("write-tree")
    created = native(["branch-nuget-static-package-topology", "leaf", base], request)
    require(created["created"] is True)
    commit = created["commit"]
    tree = git("rev-parse", commit+"^{tree}").decode().strip()
    require(git("rev-parse", commit+"^").decode().strip() == base)
    changed = git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).decode().splitlines()
    require(set(changed) == changes)
    actual = {path: git("show", f"{commit}:{path}").decode() for path in before}
    require(actual == after)
    require(git("show",f"{commit}:README.md")==b"base readme\n")
    require(git("show",f"{commit}:notes.txt")==b"base note\n")
    retry = native(["branch-nuget-static-package-topology", "leaf", base], request)
    require(retry["created"] is False and retry["commit"] == commit)
    obs = dict(files=2, tree=tree, commit=commit, revision=base, reviewed_only=True, remote_stage=False)
    require(native(["stage-check-nuget-static-package-topology", "leaf", base, tree, commit], request) == obs)
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    native(["stage-check-nuget-static-package-topology", "leaf", base, tree, commit], request,
           hold=b"renovo: NuGet static lock package topology reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(native(["restore-nuget-static-package-topology", "leaf", base, tree, commit], request) == dict(restored=True,commit=commit))
    require(native(["stage-check-nuget-static-package-topology", "leaf", base, tree, commit], request) == obs)
    require(git("status", "--porcelain") == initial_status and git("write-tree") == initial_index)
    require((directory/"README.md").read_text()=="ordinary dirty readme\n")
    require((directory/"notes.txt").read_text()=="ordinary staged note\n")
    require(git("rev-parse", "HEAD").decode().strip() == base)
    # A separate frozen restore of the actual committed candidate, not the
    # expected map, uses exactly the same inert archive recipe and SDK.
    if dotnet:
        require(restore(root, dotnet, sdk_env, config, "branch-frozen", actual, lock_path, project_file=project_path, locked=True) == after)
    # Unreported third committed owner remains outside the finite branch
    # roster even if all supplied source bytes individually verify.
    (directory / project_path).write_bytes(before[project_path].encode())
    path = directory / "three/Third.csproj"
    path.parent.mkdir()
    path.write_bytes(before[project_path].encode())
    git("add", ".")
    git("commit", "-qm", "ordinary additional owner")
    extra_base = git("rev-parse", "HEAD").decode().strip()
    extra = dict(request, revision=extra_base)
    require(native(["verify-nuget-static-package-topology", "leaf", extra_base], extra) == expected)
    native(["branch-nuget-static-package-topology", "leaf", extra_base], extra,
           hold=b"renovo: NuGet static lock package topology branch publication failed\n")
    return dict(native_exact=True, local_branch=True, retry=True, reviewed_stage_checks=2,
                withdrawn_stage_hold=True, generic_hold=2, verified_restore=True, input_holds=len(controls)+2, hidden_owner_hold=True,
                actual_branch_frozen=bool(dotnet), changed=changed, tree=tree, commit=commit,
                unchanged=sorted(set(before)-changes),  non_target_committed_exact=True, dirty_non_target_preserved=True, retained_aa_exact=load(actual[lock_path].encode())["dependencies"]["net10.0"][OTHER]==load(before[lock_path].encode())["dependencies"]["net10.0"][OTHER], object_format=object_format, remote_stage=False, whole_original_project=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    source_mode = parser.add_mutually_exclusive_group(required=True)
    source_mode.add_argument("--dotnet", type=Path)
    source_mode.add_argument("--fixed-capture-only", action="store_true",
                             help="Replay retained source and exact archive recipes without any SDK invocation")
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    args = parser.parse_args()
    raw = FIXTURE.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == "92dd25338245420f5a000af48291e849de6bbf85e195e87671e5099293d9d22d")
    result={}
    source=load(raw)
    for name,case in source["cases"].items():
        with tempfile.TemporaryDirectory(prefix="renovo-non-cpm-static-package-topology-native-") as directory:
            result[name]=replay(Path(directory),args.binary.resolve(strict=True),
                                args.dotnet.resolve(strict=True) if args.dotnet else None,source,case,args.object_format)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
