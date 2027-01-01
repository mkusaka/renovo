"""Native exact canonical CPM dynamic owner roster and local lifecycle."""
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
from nuget_cpm_roster_source_candidate import OWNERS, restore_roster

ONE="RootApp.csproj"
TWO="src/service/Service.csproj"
THREE="tools/trace/Trace.csproj"
LOCK1="packages.lock.json"
LOCK2="src/service/packages.lock.json"
LOCK3="tools/trace/packages.lock.json"
CHANGES={PROPS,LOCK1,LOCK2}

FIXTURE = Path(__file__).resolve().parent.parent / "fixtures/nuget-cpm-source/roster-sdk-10.0.405.reference.json"
BAD = b"renovo: invalid canonical NuGet central package roster transaction\n"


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
    request = dict(revision=base, files=before, group=dict(name="leaf", updates=[dict(dep=dep,next=NEW)]),
                   trusted=trusted, archives=archives)
    expected = {path: after[path] for path in sorted(CHANGES)}
    require(native(["verify-nuget-cpm-roster", "leaf", base], request) == expected)
    require(native(["verify-nuget-cpm-roster", "leaf", base], request) == expected)
    native(["verify-nuget-cpm", "leaf", base], request, hold=b"renovo: invalid NuGet central package transaction\n")
    native(["verify-nuget-cpm-shared", "leaf", base], request, hold=b"renovo: invalid shared NuGet central package transaction\n")
    # The one- and two-owner dynamic path counterparts use independent
    # previously captured actual SDK bytes, rather than synthetic expected
    # lock maps produced by the new verifier itself.
    prior_cases = (("sdk-10.0.405.reference.json", "6d1747a336fc174ffeccfd603996e17b2b12cb5f6356638d99f6a82ddc475d79"),
                   ("shared-sdk-10.0.405.reference.json", "af2f60cacc217b394104581ef4824b503a37708327ea38d46b298985a26a8f6c"))
    for filename, digest in prior_cases:
        raw=(FIXTURE.parent/filename).read_bytes()
        require(hashlib.sha256(raw).hexdigest()==digest)
        prior=load(raw)
        body=dict(request,files=prior["before"])
        require(native(["verify-nuget-cpm-roster","leaf",base],body)=={path: prior["after"][path] for path in prior["changed_paths"]})
    controls = (
        lambda x: x["files"].update({"src/service/Directory.Packages.props": before[PROPS]}),
        lambda x: x["files"].pop(TWO),
        lambda x: x["files"].pop(LOCK2),
        lambda x: x["files"].pop(LOCK3),
        lambda x: x["files"].update({LOCK3: before[LOCK3].replace("2.0.0","2.0.1")}),
        lambda x: x["files"].update({"Another.csproj": before[ONE]}),
        lambda x: x["files"].update({"SRC/service/Service.csproj": before[TWO]}),
        lambda x: x["files"].update({TWO: before[TWO].replace('Include="Demo.Leaf"','Include="Demo.Leaf" Version="1.0.0"')}),
        lambda x: x["files"].update({TWO: before[TWO].replace('Include="Demo.Leaf"','Include="demo.leaf"')}),
        lambda x: x["files"].update({PROPS: before[PROPS].replace('Include="aa"','Include="AA"')}),
        lambda x: x["files"].update({LOCK2: before[LOCK2].replace('"version": 2','"version": 1')}),
        lambda x: x["files"].update({LOCK2: after[LOCK2]}),
        lambda x: x["files"].update({PROPS: after[PROPS]}),
        lambda x: x["trusted"].pop(),
        lambda x: x["archives"].pop(),
        lambda x: x["trusted"][0].update(leaf=False),
        lambda x: x["trusted"][0].update(content_hash=x["trusted"][1]["content_hash"]),
    )
    for mutate in controls:
        invalid = copy.deepcopy(request)
        mutate(invalid)
        native(["verify-nuget-cpm-roster", "leaf", base], invalid, hold=BAD)
    (directory / ONE).write_text(before[ONE] + "\n")
    initial_status, initial_index = git("status", "--porcelain"), git("write-tree")
    created = native(["branch-nuget-cpm-roster", "leaf", base], request)
    require(created["created"] is True)
    commit = created["commit"]
    tree = git("rev-parse", commit+"^{tree}").decode().strip()
    require(git("rev-parse", commit+"^").decode().strip() == base)
    changed = git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).decode().splitlines()
    require(set(changed) == CHANGES)
    actual = {path: git("show", f"{commit}:{path}").decode() for path in before}
    require(actual == after)
    retry = native(["branch-nuget-cpm-roster", "leaf", base], request)
    require(retry["created"] is False and retry["commit"] == commit)
    obs = dict(files=3, tree=tree, commit=commit, revision=base, reviewed_only=True, remote_stage=False)
    require(native(["stage-check-nuget-cpm-roster", "leaf", base, tree, commit], request) == obs)
    native(["stage-check", base, tree, commit], hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local", base, tree, commit])["restored"] is False)
    native(["stage-check-nuget-cpm-roster", "leaf", base, tree, commit], request,
           hold=b"renovo: canonical NuGet central package roster reviewed local stage check failed\n")
    native(["restore-local", base, tree, commit], hold=b"renovo: NuGet lock verification required\n")
    require(native(["restore-nuget-cpm-roster", "leaf", base, tree, commit], request) == dict(restored=True,commit=commit))
    require(native(["stage-check-nuget-cpm-roster", "leaf", base, tree, commit], request) == obs)
    require(git("status", "--porcelain") == initial_status and git("write-tree") == initial_index)
    require(git("rev-parse", "HEAD").decode().strip() == base)
    # A separate frozen restore of the actual committed candidate, not the
    # expected map, uses exactly the same inert archive recipe and SDK.
    if dotnet:
        sdk_env, config, _ = prepare(root, dotnet)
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
    require(native(["verify-nuget-cpm-roster", "leaf", extra_base], extra) == expected)
    native(["branch-nuget-cpm-roster", "leaf", extra_base], extra,
           hold=b"renovo: canonical NuGet central package roster branch publication failed\n")
    return dict(native_exact=True, local_branch=True, retry=True, reviewed_stage_checks=2,
                withdrawn_stage_hold=True, generic_hold=2, verified_restore=True, input_holds=len(controls)+2, hidden_owner_hold=True,
                actual_branch_frozen=bool(dotnet), changed=changed, tree=tree, commit=commit,
                unchanged=sorted(set(before)-CHANGES), prior_dynamic_readonly=2, unaffected_lock_exact=actual[LOCK3]==before[LOCK3], object_format=object_format, remote_stage=False, whole_original_project=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--dotnet", type=Path)
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    args = parser.parse_args()
    raw = FIXTURE.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == "025f07464da09c6aa77eeea9c800783465f0c583f49d541a1055b6371a1dc07f")
    with tempfile.TemporaryDirectory(prefix="renovo-cpm-roster-native-") as directory:
        result = replay(Path(directory), args.binary.resolve(strict=True),
                        args.dotnet.resolve(strict=True) if args.dotnet else None, load(raw), args.object_format)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
