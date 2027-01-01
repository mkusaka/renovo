"""Native exact CPM ordinary grouped package topology and leaf local lifecycle."""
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
from nuget_cpm_grouped_package_topology_source_candidate import prepare, PACKAGE, OWNERS, restore_roster, GRAPH, graph_archive, OTHER_NEW
from nuget_cpm_source_candidate import PROPS

ONE="src/app/App.csproj"
TWO="src/worker/Worker.csproj"
THREE="tools/trace/Trace.csproj"
LOCK1="src/app/packages.lock.json"
LOCK2="src/worker/packages.lock.json"
LOCK3="tools/trace/packages.lock.json"
CHANGES={PROPS,LOCK1,LOCK2,LOCK3}

FIXTURE = Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/grouped-package-topology-sdk-10.0.405.reference.json"
BAD = b"renovo: invalid NuGet central grouped package topology transaction\n"


def replay(root, binary, dotnet, source, object_format):
    before, after = source["before"], source["after"]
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
        trusted.append(dict(package=package, version=version, content_hash=row["content_hash"], framework=row["framework"], dependencies=row["dependencies"]))
        archives.append(dict(package=package, version=version, nupkg_base64=base64.b64encode(data).decode()))
    dep = dict(manager="nuget", datasource="nuget", file=PROPS, name=PACKAGE, current=OLD)
    other_dep=dict(manager="nuget",datasource="nuget",file=PROPS,name=OTHER,current=KEEP)
    snapshot = dict(files=before, config="{}", releases={f"nuget:{PACKAGE}":[NEW], f"nuget:{OTHER}":[OTHER_NEW]})
    extracted=native(["extract"],snapshot)
    require(dep in extracted and other_dep in extracted)
    native(["plan"], snapshot, hold=b"renovo: NuGet lock verification required\n")
    request = dict(revision=base, files=before, group=dict(name="leaf", updates=[dict(dep=dep,next=NEW),dict(dep=other_dep,next=OTHER_NEW)]),
                   trusted=trusted, archives=archives)
    expected = {path: after[path] for path in sorted(CHANGES)}
    require(native(["verify-nuget-cpm-grouped-package-topology", "leaf", base], request) == expected)
    require(native(["verify-nuget-cpm-grouped-package-topology", "leaf", base], request) == expected)
    native(["verify-nuget-cpm", "leaf", base], request, hold=b"renovo: invalid NuGet central package transaction\n")
    native(["verify-nuget-cpm-shared", "leaf", base], request, hold=b"renovo: invalid shared NuGet central package transaction\n")
    native(["verify-nuget-cpm-package-graph", "leaf", base], request, hold=b"renovo: invalid NuGet central package graph transaction\n")
    native(["verify-nuget-cpm-package-topology","leaf",base],request,hold=b"renovo: invalid NuGet central package topology transaction\n")
    reverse=copy.deepcopy(request)
    reverse["group"]["updates"].reverse()
    require(native(["verify-nuget-cpm-grouped-package-topology","leaf",base],reverse)==expected)

    controls = (
        lambda x: x["group"]["updates"].pop(),
        lambda x: x["group"]["updates"].append(copy.deepcopy(x["group"]["updates"][0])),
        lambda x: x["group"]["updates"][1]["dep"].update(current="2.0.1"),
        lambda x: x["group"]["updates"][1]["dep"].update(name="AA"),
        lambda x: x["group"]["updates"][1].update(next=KEEP),
        lambda x: next(row for row in x["trusted"] if row["package"]==OTHER and row["version"]==OTHER_NEW).update(dependencies={"Demo.Unknown":"4.0.0"}),

        lambda x: x["files"].update({"src/worker/Directory.Packages.props": before[PROPS]}),
        lambda x: x["files"].pop(TWO),
        lambda x: x["files"].pop(LOCK2),
        lambda x: x["files"].pop(LOCK3),
        lambda x: x["files"].update({LOCK3: before[LOCK3].replace("2.0.0","2.0.1")}),
        lambda x: x["files"].update({"Another.csproj": before[ONE]}),
        lambda x: x["files"].update({"SRC/worker/Worker.csproj": before[TWO]}),
        lambda x: x["files"].update({TWO: before[TWO].replace('Include="Demo.Top"','Include="Demo.Top" Version="1.0.0"')}),
        lambda x: x["files"].update({TWO: before[TWO].replace('Include="Demo.Top"','Include="demo.top"')}),
        lambda x: x["files"].update({PROPS: before[PROPS].replace('Include="aa"','Include="AA"')}),
        lambda x: x["files"].update({LOCK2: before[LOCK2].replace('"version": 2','"version": 1')}),
        lambda x: x["files"].update({LOCK2: after[LOCK2]}),
        lambda x: x["files"].update({PROPS: after[PROPS]}),
        lambda x: x["trusted"].pop(),
        lambda x: x["archives"].pop(),
        lambda x: x["trusted"][0].update(framework="net9.0"),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"Demo.Middle":"[2.0.0, )"}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"Demo.Unknown":"[2.1.0]"}),
        lambda x: next(row for row in x["trusted"] if row["package"]==PACKAGE and row["version"]==NEW).update(dependencies={"demo.middle":"[2.1.0]"}),

        lambda x: next(row for row in x["trusted"] if row["package"]=="Demo.Middle").update(dependencies={"Demo.Deep":"[4.0.0]"}),
        lambda x: x["files"].update({LOCK2: before[LOCK2].replace('"Demo.Middle": "[2.0.0]"','"Demo.Middle": "[4.0.0]"')}),
        lambda x: x["files"].update({LOCK2: before[LOCK2].replace('"Demo.Deep": "[3.0.0]"','"Demo.Top": "[1.0.0]"')}),
        lambda x: x["files"].update({LOCK2: before[LOCK2].replace('"Transitive"','"CentralTransitive"')}),
        lambda x: x["trusted"].append(copy.deepcopy(x["trusted"][0])),
        lambda x: x["archives"].append(copy.deepcopy(x["archives"][0])),
        lambda x: x["trusted"][0].update(content_hash=x["trusted"][1]["content_hash"]),
    )
    for mutate in controls:
        invalid = copy.deepcopy(request)
        mutate(invalid)
        native(["verify-nuget-cpm-grouped-package-topology", "leaf", base], invalid, hold=BAD)
    (directory / ONE).write_text(before[ONE] + "\n")
    initial_status, initial_index = git("status", "--porcelain"), git("write-tree")
    created = native(["branch-nuget-cpm-grouped-package-topology", "leaf", base], request)
    require(created["created"] is True)
    commit = created["commit"]
    tree = git("rev-parse", commit+"^{tree}").decode().strip()
    require(git("rev-parse", commit+"^").decode().strip() == base)
    changed = git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).decode().splitlines()
    require(set(changed) == CHANGES)
    actual = {path: git("show", f"{commit}:{path}").decode() for path in before}
    require(actual == after)
    retry = native(["branch-nuget-cpm-grouped-package-topology", "leaf", base], request)
    require(retry["created"] is False and retry["commit"] == commit)
    obs = dict(files=4, tree=tree, commit=commit, revision=base, reviewed_only=True, remote_stage=False)
    require(native(["stage-check-nuget-cpm-grouped-package-topology", "leaf", base, tree, commit], request) == obs)
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    native(["stage-check-nuget-cpm-grouped-package-topology", "leaf", base, tree, commit], request,
           hold=b"renovo: NuGet central grouped package topology reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(native(["restore-nuget-cpm-grouped-package-topology", "leaf", base, tree, commit], request) == dict(restored=True,commit=commit))
    require(native(["stage-check-nuget-cpm-grouped-package-topology", "leaf", base, tree, commit], request) == obs)
    require(git("status", "--porcelain") == initial_status and git("write-tree") == initial_index)
    require(git("rev-parse", "HEAD").decode().strip() == base)
    # A separate frozen restore of the actual committed candidate, not the
    # expected map, uses exactly the same inert archive recipe and SDK.
    if dotnet:
        require(restore_roster(root / "branch-frozen", dotnet, sdk_env, config, NEW, frozen=actual) == after)
    # Unreported third committed owner remains outside the finite branch
    # roster even if all supplied source bytes individually verify.
    (directory / ONE).write_bytes(before[ONE].encode())
    path = directory / "three/Third.csproj"
    path.parent.mkdir()
    path.write_bytes(before[TWO].encode())
    git("add", ".")
    git("commit", "-qm", "ordinary additional owner")
    extra_base = git("rev-parse", "HEAD").decode().strip()
    extra = dict(request, revision=extra_base)
    require(native(["verify-nuget-cpm-grouped-package-topology", "leaf", extra_base], extra) == expected)
    native(["branch-nuget-cpm-grouped-package-topology", "leaf", extra_base], extra,
           hold=b"renovo: NuGet central grouped package topology branch publication failed\n")
    return dict(native_exact=True, local_branch=True, retry=True, reviewed_stage_checks=2,
                withdrawn_stage_hold=True, generic_hold=2, verified_restore=True, input_holds=len(controls)+4, hidden_owner_hold=True,
                actual_branch_frozen=bool(dotnet), changed=changed, tree=tree, commit=commit,
                unchanged=sorted(set(before)-CHANGES),  all_owner_locks_exact=all(actual[p]==after[p] for p in (LOCK1,LOCK2,LOCK3)), group_order_exact=True, object_format=object_format, remote_stage=False, whole_original_project=False)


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
    require(hashlib.sha256(raw).hexdigest() == "37a48ee1dcafb935b9eca1e8aa0b806344700d5074d1f055c91925359c8973b3")
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-grouped-package-topology-native-") as directory:
        result = replay(Path(directory), args.binary.resolve(strict=True),
                        args.dotnet.resolve(strict=True) if args.dotnet else None, load(raw), args.object_format)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
