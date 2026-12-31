"""Native exact source and reviewed local lifecycle for the inert CPM fixture."""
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
from nuget_leaf_oracle import archive, content_hash, prepare, restore, PACKAGE, OLD, NEW, KEEP, OTHER
from nuget_cpm_source_candidate import LOCK, PROJECT, PROPS

FIXTURE = Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/sdk-10.0.405.reference.json"
BAD = b"renovo: invalid NuGet central package transaction\n"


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
        (directory / path).write_bytes(contents.encode())
    git("init", "-q", "-b", "main", f"--object-format={object_format}")
    git("add", ".")
    git("commit", "-qm", "independent old CPM source")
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
    request = dict(revision=base, files=before, group=dict(name="leaf", updates=[dict(dep=dep,next=NEW)]),
                   trusted=trusted, archives=archives)
    expected = {path: after[path] for path in (PROPS, LOCK)}
    require(native(["verify-nuget-cpm", "leaf", base], request) == expected)
    require(native(["verify-nuget-cpm", "leaf", base], request) == expected)
    native(["verify-nuget-lock", "leaf", base], request, hold=b"renovo: invalid NuGet leaf transaction\n")
    for mutate in (
        lambda x: x["files"].update({"Another.csproj": before[PROJECT]}),
        lambda x: x["files"].update({PROJECT: before[PROJECT].replace('Include="Demo.Leaf"','Include="Demo.Leaf" Version="1.0.0"')}),
        lambda x: x["files"].update({PROPS: before[PROPS].replace('Include="aa"','Include="AA"')}),
        lambda x: x["files"].update({LOCK: before[LOCK].replace('"version": 2','"version": 1')}),
        lambda x: x["files"].update({PROPS: after[PROPS]}),
        lambda x: x["trusted"].pop(),
        lambda x: x["archives"].pop(),
        lambda x: x["trusted"][0].update(leaf=False),
        lambda x: x["trusted"][0].update(content_hash=x["trusted"][1]["content_hash"]),
    ):
        invalid = copy.deepcopy(request)
        mutate(invalid)
        native(["verify-nuget-cpm", "leaf", base], invalid, hold=BAD)
    (directory / PROJECT).write_text(before[PROJECT] + "\n")
    initial_status, initial_index = git("status", "--porcelain"), git("write-tree")
    created = native(["branch-nuget-cpm", "leaf", base], request)
    require(created["created"] is True)
    commit = created["commit"]
    tree = git("rev-parse", commit+"^{tree}").decode().strip()
    require(git("rev-parse", commit+"^").decode().strip() == base)
    changed = git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).decode().splitlines()
    require(set(changed) == {PROPS, LOCK})
    actual = {path: git("show", f"{commit}:{path}").decode() for path in before}
    require(actual == after)
    retry = native(["branch-nuget-cpm", "leaf", base], request)
    require(retry["created"] is False and retry["commit"] == commit)
    obs = dict(files=2, tree=tree, commit=commit, revision=base, reviewed_only=True, remote_stage=False)
    require(native(["stage-check-nuget-cpm", "leaf", base, tree, commit], request) == obs)
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    native(["stage-check-nuget-cpm", "leaf", base, tree, commit], request,
           hold=b"renovo: NuGet central package reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(native(["restore-nuget-cpm", "leaf", base, tree, commit], request) == dict(restored=True,commit=commit))
    require(native(["stage-check-nuget-cpm", "leaf", base, tree, commit], request) == obs)
    require(git("status", "--porcelain") == initial_status and git("write-tree") == initial_index)
    require(git("rev-parse", "HEAD").decode().strip() == base)
    # A separate frozen restore of the actual committed candidate, not the
    # expected map, uses exactly the same inert archive recipe and SDK.
    if dotnet:
        sdk_env, config, _ = prepare(root, dotnet)
        require(restore(root, dotnet, sdk_env, config, "branch-frozen", actual, LOCK, locked=True) == after)
    return dict(native_exact=True, local_branch=True, retry=True, reviewed_stage_checks=2,
                withdrawn_stage_hold=True, generic_hold=2, verified_restore=True, input_holds=10,
                actual_branch_frozen=bool(dotnet), changed=changed, tree=tree, commit=commit,
                unchanged=PROJECT, object_format=object_format, remote_stage=False, whole_original_project=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--dotnet", type=Path)
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    args = parser.parse_args()
    raw = FIXTURE.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == "6d1747a336fc174ffeccfd603996e17b2b12cb5f6356638d99f6a82ddc475d79")
    with tempfile.TemporaryDirectory(prefix="renovo-nuget-cpm-native-") as directory:
        result = replay(Path(directory), args.binary.resolve(strict=True),
                        args.dotnet.resolve(strict=True) if args.dotnet else None, load(raw), args.object_format)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
