"""Native ordinary CPM repository with exact regular non-target preservation."""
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
from nuget_leaf_oracle import archive, content_hash, prepare, PACKAGE, OLD, NEW, KEEP, OTHER
from nuget_cpm_source_candidate import PROPS
from nuget_cpm_repository_source_candidate import OWNERS, EXTRAS, restore_roster

ONE="src/core/Core.csproj"
TWO="src/right/Right.csproj"
LEFT="src/left/Left.csproj"
THREE="tools/trace/Trace.csproj"
LOCK1="src/core/packages.lock.json"
LOCK2="src/right/packages.lock.json"
LOCKLEFT="src/left/packages.lock.json"
LOCK3="tools/trace/packages.lock.json"
CHANGES={PROPS,LOCK1,LOCK2,LOCKLEFT}

FIXTURE = Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/repository-sdk-10.0.405.reference.json"
BAD = b"renovo: invalid NuGet central package repository transaction\n"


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
    trusted, archives = [], []
    for row in source["archives"]:
        package, version = row["package"], row["version"]
        data = archive(package, version)
        require(hashlib.sha256(data).hexdigest() == row["sha256"] and len(data) == row["size"])
        require(content_hash(data) == row["content_hash"])
        trusted.append(dict(package=package, version=version, content_hash=row["content_hash"], leaf=True))
        archives.append(dict(package=package, version=version, nupkg_base64=base64.b64encode(data).decode()))
    dep = dict(manager="nuget", datasource="nuget", file=PROPS, name=PACKAGE, current=OLD)
    snapshot = dict(files=before, config="{}", releases={f"nuget:{PACKAGE}":[NEW], f"nuget:{OTHER}":[KEEP]})
    require(dep in native(["extract"], snapshot))
    native(["plan"], snapshot, hold=b"renovo: NuGet lock verification required\n")
    relevant={path:contents for path,contents in before.items() if path not in EXTRAS}
    request = dict(revision=base, files=relevant, group=dict(name="leaf", updates=[dict(dep=dep,next=NEW)]),
                   trusted=trusted, archives=archives)
    expected = {path: after[path] for path in sorted(CHANGES)}
    require(native(["verify-nuget-cpm-repository", "leaf", base], request) == expected)
    require(native(["verify-nuget-cpm-repository", "leaf", base], request) == expected)
    native(["verify-nuget-cpm", "leaf", base], request, hold=b"renovo: invalid NuGet central package transaction\n")
    native(["verify-nuget-cpm-shared", "leaf", base], request, hold=b"renovo: invalid shared NuGet central package transaction\n")
    native(["verify-nuget-cpm-roster", "leaf", base], request, hold=b"renovo: invalid canonical NuGet central package roster transaction\n")
    native(["verify-nuget-cpm-project-graph", "leaf", base], request, hold=b"renovo: invalid NuGet central package project graph transaction\n")
    native(["verify-nuget-cpm-project-chain", "leaf", base], request, hold=b"renovo: invalid NuGet central package project chain transaction\n")
    # Existing exact-tree shared-target read-only map still passes but its
    # local branch intentionally rejects this repository with extra files.
    require(native(["verify-nuget-cpm-project-fanout","leaf",base],request)==expected)
    native(["branch-nuget-cpm-project-fanout","leaf",base],request,
           hold=b"renovo: NuGet central package shared target graph branch publication failed\n")
    # Actual previous linear and one-edge input fixtures remain accepted in
    # their original modes and the shared-target topology's common core.
    for filename,digest,command in (
        ("project-chain-sdk-10.0.405.reference.json","0849dd21b8052cf412fa92c28af042f9005489d5f6132677ec5ae1b6064d683b","verify-nuget-cpm-project-chain"),
        ("project-graph-sdk-10.0.405.reference.json","a9a44448993a9b01f27a743055faa21d17bf0bf1d64cddf7795768ccd8208af0","verify-nuget-cpm-project-graph"),
    ):
        raw=(FIXTURE.parent/filename).read_bytes()
        require(hashlib.sha256(raw).hexdigest()==digest)
        previous=load(raw)
        body=dict(request,files=previous["before"])
        expected_previous={path:previous["after"][path] for path in previous["changed_paths"]}
        require(native([command,"leaf",base],body)==expected_previous)
        require(native(["verify-nuget-cpm-repository","leaf",base],body)==expected_previous)
    controls = (
        lambda x: x["files"].pop(ONE),
        lambda x: x["files"].pop(LEFT),
        lambda x: x["files"].pop(LOCKLEFT),
        lambda x: x["files"].pop(LOCK2),
        lambda x: x["files"].pop(LOCK3),
        lambda x: x["files"].update({TWO:before[TWO].replace("../core/Core.csproj","../missing/Missing.csproj")}),
        lambda x: x["files"].update({TWO:before[TWO].replace('</ItemGroup>','<ProjectReference Include="../left/Left.csproj" /></ItemGroup>')}),
        lambda x: x["files"].update({ONE:before[ONE].replace('</ItemGroup>','<ProjectReference Include="../right/Right.csproj" /></ItemGroup>')}),
        lambda x: x["files"].update({TWO:before[TWO].replace('<PackageReference Include="Demo.Leaf" />','<PackageReference Include="aa" />')}),
        lambda x: x["files"].update({LOCK2:before[LOCK2].replace('"core":','"Core":')}),
        lambda x: x["files"].update({LOCK2:before[LOCK2].replace('"Demo.Leaf": "[1.0.0, )"','"Demo.Leaf": "1.0.0"')}),
        lambda x: x["files"].update({LOCKLEFT:before[LOCKLEFT].replace("CentralTransitive","Transitive")}),
        lambda x: x["files"].update({LOCK2:after[LOCK2]}),
        lambda x: x["files"].update({LOCK3:before[LOCK3].replace("2.0.0","2.0.1")}),
        lambda x: x["files"].update({PROPS:after[PROPS]}),
        lambda x: x["trusted"].pop(),
        lambda x: x["archives"].pop(),
        lambda x: x["trusted"][0].update(leaf=False),
        lambda x: x["trusted"][0].update(content_hash=x["trusted"][1]["content_hash"]),
    )
    for mutate in controls:
        invalid = copy.deepcopy(request)
        mutate(invalid)
        native(["verify-nuget-cpm-repository", "leaf", base], invalid, hold=BAD)
    (directory / "README.md").write_text(before["README.md"]+"dirty local notes\n")
    (directory / "src/core/Core.cs").write_text(before["src/core/Core.cs"]+"// dirty local source\n")
    initial_status, initial_index = git("status", "--porcelain"), git("write-tree")
    created = native(["branch-nuget-cpm-repository", "leaf", base], request)
    require(created["created"] is True)
    commit = created["commit"]
    tree = git("rev-parse", commit+"^{tree}").decode().strip()
    require(git("rev-parse", commit+"^").decode().strip() == base)
    changed = git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).decode().splitlines()
    require(set(changed) == CHANGES)
    actual = {path: git("show", f"{commit}:{path}").decode() for path in before}
    require(actual == after)
    require(set(git("ls-tree","-r","--name-only",commit).decode().splitlines())==set(before))
    require(all(actual[path]==before[path] for path in EXTRAS))
    retry = native(["branch-nuget-cpm-repository", "leaf", base], request)
    require(retry["created"] is False and retry["commit"] == commit)
    obs = dict(files=4, tree=tree, commit=commit, revision=base, reviewed_only=True, remote_stage=False)
    require(native(["stage-check-nuget-cpm-repository", "leaf", base, tree, commit], request) == obs)
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    native(["stage-check-nuget-cpm-repository", "leaf", base, tree, commit], request,
           hold=b"renovo: NuGet central package repository reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(native(["restore-nuget-cpm-repository", "leaf", base, tree, commit], request) == dict(restored=True,commit=commit))
    require(native(["stage-check-nuget-cpm-repository", "leaf", base, tree, commit], request) == obs)
    require(git("status", "--porcelain") == initial_status and git("write-tree") == initial_index)
    require(git("rev-parse", "HEAD").decode().strip() == base)
    # A separate frozen restore of the actual committed candidate, not the
    # expected map, uses exactly the same inert archive recipe and SDK.
    if dotnet:
        sdk_env, config, _ = prepare(root, dotnet)
        require(restore_roster(root / "branch-frozen", dotnet, sdk_env, config, NEW, frozen=actual) == after)
    # Isolated ordinary committed-roster controls on this temporary fixture;
    # each is removed before the next so unrelated failure cannot mask it.
    (directory / "README.md").write_bytes(before["README.md"].encode())
    (directory / "src/core/Core.cs").write_bytes(before["src/core/Core.cs"].encode())
    controls_committed={"three/Third.csproj":relevant[TWO],
                        "src/core/Directory.Build.props":"<Project/>\n",
                        "unclassified.txt":"ordinary unclassified file\n",
                        "readme.md":"case-distinct regular note\n"}
    for path,contents in controls_committed.items():
        target=directory/path
        target.parent.mkdir(parents=True,exist_ok=True)
        target.write_bytes(contents.encode())
        git("add",path)
        git("commit","-qm","ordinary committed additional scope control")
        extra_base=git("rev-parse","HEAD").decode().strip()
        extra=dict(request,revision=extra_base)
        require(native(["verify-nuget-cpm-repository","leaf",extra_base],extra)==expected)
        native(["branch-nuget-cpm-repository","leaf",extra_base],extra,
               hold=b"renovo: NuGet central package repository branch publication failed\n")
        target.unlink()
        git("add","-u",path)
        git("commit","-qm","remove isolated ordinary scope control")
    git("update-index","--chmod=+x","src/core/Core.cs")
    git("commit","-qm","ordinary unsupported executable source mode")
    extra_base=git("rev-parse","HEAD").decode().strip()
    native(["branch-nuget-cpm-repository","leaf",extra_base],dict(request,revision=extra_base),
           hold=b"renovo: NuGet central package repository branch publication failed\n")
    return dict(native_exact=True, local_branch=True, retry=True, reviewed_stage_checks=2,
                withdrawn_stage_hold=True, generic_hold=2, verified_restore=True, input_holds=len(controls)+5, hidden_owner_hold=True, committed_scope_holds=5, exact_predecessor_branch_hold=True, extra_regular_preserved=len(EXTRAS),
                actual_branch_frozen=bool(dotnet), changed=changed, tree=tree, commit=commit,
                unchanged=sorted(set(before)-CHANGES), prior_graph_readonly=2, direct_overlap_lock_exact=actual[LOCK2]==after[LOCK2], project_transitive_lock_exact=actual[LOCKLEFT]==after[LOCKLEFT], unaffected_lock_exact=actual[LOCK3]==before[LOCK3], object_format=object_format, remote_stage=False, whole_original_project=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--dotnet", type=Path)
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    args = parser.parse_args()
    raw = FIXTURE.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == "01f9ab96a3b6b3d48611fe86888f717cbc6fdcc9ad44abf2150c117a61d612a9")
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-repository-native-") as directory:
        result = replay(Path(directory), args.binary.resolve(strict=True),
                        args.dotnet.resolve(strict=True) if args.dotnet else None, load(raw), args.object_format)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
