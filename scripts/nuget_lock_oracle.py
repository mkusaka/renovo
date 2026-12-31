"""Synthetic NuGet snapshots shared by the pinned XML probe and offline CLI replay."""
import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import require, unique

CENTRAL = ("<Project><PropertyGroup><NuGetLockFilePath>$(MSBuildThisFileDirectory)"
           "/locks/$(MSBuildProjectName).packages.lock.json</NuGetLockFilePath>"
           "</PropertyGroup></Project>")
PARENT = """<Project><Import Project="$([MSBuild]::GetPathOfFileAbove('Directory.Build.props', '$(MSBuildThisFileDirectory)../'))" /></Project>"""
PROJECT = ('<Project><ItemGroup><PackageReference Include="Alpha" Version="1.0.0" />'
           '</ItemGroup></Project>')
OVERRIDE = PROJECT.replace("<Project>", "<Project><PropertyGroup><nugetlockfilepath>"
                           "$(MSBuildProjectDirectory)/own.json</nugetlockfilepath></PropertyGroup>")
RESET = PROJECT.replace("<Project>", "<Project><PropertyGroup><NuGetLockFilePath /></PropertyGroup>")
LOCK = '{"version":1,"dependencies":{}}'
LOCAL = '<PropertyGroup><NuGetLockFilePath>local.json</NuGetLockFilePath></PropertyGroup>'
IMPORT = PARENT.removeprefix("<Project>").removesuffix("</Project>")

# Isolate the cases in distinct subtrees so the read-only upstream process
# can use a single synthetic localDir without seeing unrelated parent props.
FILES = {
    "plain/App.csproj": PROJECT,
    "plain/packages.Other.lock.json": LOCK,
    "named/App Web.Core.csproj": PROJECT,
    "named/packages.App_Web.Core.lock.json": LOCK,
    "sibling/App.csproj": PROJECT,
    "sibling/packages.lock.json": LOCK,
    "shared/Directory.Build.props": CENTRAL,
    "shared/a/A.csproj": PROJECT,
    "shared/b/B.csproj": PROJECT,
    "shared/locks/A.packages.lock.json": LOCK,
    "shared/locks/B.packages.lock.json": LOCK,
    "shared/nested/Directory.Build.props": PARENT,
    "shared/nested/C.csproj": PROJECT,
    "shared/locks/C.packages.lock.json": LOCK,
    "override/Directory.Build.props": CENTRAL,
    "override/src/D.csproj": OVERRIDE,
    "override/src/own.json": LOCK,
    "override/locks/D.packages.lock.json": LOCK,
    "reset/Directory.Build.props": CENTRAL,
    "reset/src/E.csproj": RESET,
    "reset/src/packages.lock.json": LOCK,
    "reset/locks/E.packages.lock.json": LOCK,
    # Keep both potential lock locations. Choosing the wrong props file
    # must change the result, not just happen to find an existing lock.
    "nearest/Directory.Build.props": CENTRAL,
    "nearest/src/Directory.Build.props": "<Project/>",
    "nearest/src/F.csproj": PROJECT,
    "nearest/src/packages.lock.json": LOCK,
    "nearest/locks/F.packages.lock.json": LOCK,
    "nearest/empty/Directory.Build.props": "<Project/>",
    "nearest/empty/G.csproj": PROJECT,
    "nearest/locks/G.packages.lock.json": LOCK,
    "before/Directory.Build.props": CENTRAL,
    "before/src/Directory.Build.props": "<Project>" + IMPORT + LOCAL + "</Project>",
    "before/src/H.csproj": PROJECT,
    "before/src/local.json": LOCK,
    "before/src/packages.lock.json": LOCK,
    "before/locks/H.packages.lock.json": LOCK,
    "after/Directory.Build.props": CENTRAL,
    "after/src/Directory.Build.props": "<Project>" + LOCAL + IMPORT + "</Project>",
    "after/src/I.csproj": PROJECT,
    "after/src/local.json": LOCK,
    "after/src/packages.lock.json": LOCK,
    "after/locks/I.packages.lock.json": LOCK,
}
PROJECTS = tuple(name for name in FILES if name.endswith(".csproj"))
PINNED = {
    "sibling/App.csproj": "sibling/packages.lock.json",
    "reset/src/E.csproj": "reset/src/packages.lock.json",
    "nearest/src/F.csproj": "nearest/src/packages.lock.json",
    "before/src/H.csproj": "before/src/packages.lock.json",
    "after/src/I.csproj": "after/src/packages.lock.json",
}
# Expectations from the separate reviewed upstream candidate, not the
# reference pin. Its path resolver yields a default even when absent.
CANDIDATE_PATHS = {
    "plain/App.csproj": "plain/packages.lock.json",
    "named/App Web.Core.csproj": "named/packages.lock.json",
    "sibling/App.csproj": "sibling/packages.lock.json",
    "shared/a/A.csproj": "shared/locks/A.packages.lock.json",
    "shared/b/B.csproj": "shared/locks/B.packages.lock.json",
    "shared/nested/C.csproj": "shared/locks/C.packages.lock.json",
    "override/src/D.csproj": "override/src/own.json",
    "reset/src/E.csproj": "reset/src/packages.lock.json",
    "nearest/src/F.csproj": "nearest/src/packages.lock.json",
    "nearest/empty/G.csproj": "nearest/empty/packages.lock.json",
    "before/src/H.csproj": "before/src/local.json",
    "after/src/I.csproj": "after/locks/I.packages.lock.json",
}


def stage(root):
    for path, source in FILES.items():
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(source, encoding="utf-8")


def verify_rows(rows):
    expected = [[path, [["nuget", "Alpha", "1.0.0"]], [PINNED[path]] if path in PINNED else []]
                for path in PROJECTS]
    require(rows == expected)


def replay(binary):
    for path in PROJECTS:
        # Keep sibling projects in the reference fixture, but select exactly
        # one project for the native update and keep all its lock evidence.
        files = {p: source for p, source in FILES.items() if p == path or p not in PROJECTS}
        snapshot = dict(files=files, config="{}", releases={"nuget:Alpha": ["1.1.0"]})

        def invoke(*args, held=False):
            result = subprocess.run([binary, *args], input=json.dumps(snapshot).encode(),
                                    capture_output=True, env={}, timeout=30)
            if held:
                require(result.returncode == 1 and not result.stdout
                        and result.stderr == b"renovo: NuGet lock verification required\n")
                return None
            require(result.returncode == 0 and not result.stderr)
            return json.loads(result.stdout, object_pairs_hook=unique)

        require(invoke("extract") == [dict(manager="nuget", datasource="nuget", name="Alpha",
                                            current="1.0.0", file=path)])
        if path != "plain/App.csproj":
            invoke("plan", held=True)
            invoke("patch", "nuget:Alpha", held=True)
            continue
        group, = invoke("plan")["groups"]
        require(group["name"] == "nuget:Alpha" and group["checked_files"] == [path])
        patched = invoke("patch", group["name"])
        require(patched == {path: PROJECT.replace("1.0.0", "1.1.0")})
        files.update(patched)
        require(invoke("plan")["groups"] == [])
    return len(PROJECTS)


def checked_git(binary, fmt):
    # Keep both Git and the CLI in an isolated disposable repository. Exercise
    # committed siblings and central settings absent from the submitted snapshot.
    with TemporaryDirectory() as root:
        root = Path(root)
        env = {"HOME": str(root), "PATH": "/usr/bin:/bin", "GIT_CONFIG_GLOBAL": "/dev/null",
               "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"}

        def git(*args):
            argv = ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                    "-c", "commit.gpgSign=false", *args]
            return subprocess.run(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                                  capture_output=True, timeout=20, check=True).stdout.decode().strip()

        def invoke(*args, request=None, refusal=None):
            result = subprocess.run([binary, *args], cwd=root, env=env, timeout=20, capture_output=True,
                                    input=json.dumps(request).encode() if request is not None else b"")
            if refusal:
                require(result.returncode == 1 and not result.stdout and result.stderr == refusal)
                return None
            require(result.returncode == 0 and not result.stderr)
            return json.loads(result.stdout, object_pairs_hook=unique)

        git("init", "-q", "-b", "main", "--object-format=" + fmt)
        stage(root)
        git("add", ".")
        git("commit", "-qm", "base")
        base = git("rev-parse", "HEAD")
        require(len(base) == {"sha1": 40, "sha256": 64}[fmt])
        for path in FILES:
            if path not in PROJECTS:
                (root / path).unlink()
        cases = {
            "plain/App.csproj": None,
            "named/App Web.Core.csproj": b"renovo: unsupported project layout\n",
            "sibling/App.csproj": b"renovo: unsupported project layout\n",
            "shared/a/A.csproj": b"renovo: NuGet lock verification required\n",
            "shared/nested/C.csproj": b"renovo: NuGet lock verification required\n",
        }
        for path, refusal in cases.items():
            payload = dict(revision=base, files={path: PROJECT}, config="{}",
                           releases={"nuget:Alpha": ["1.1.0"]})
            refs = git("branch", "--list", "renovo/*")
            created = invoke("branch", "nuget:Alpha", base, request=payload, refusal=refusal)
            if refusal:
                require(git("branch", "--list", "renovo/*") == refs)
                # Recreate a pre-guard candidate without moving HEAD.
                git("read-tree", base)
                (root / path).write_text(PROJECT.replace("1.0.0", "1.1.0"), encoding="utf-8")
                git("add", path)
                tree = git("write-tree")
                tip = git("commit-tree", tree, "-p", base, "-m", "prior")
                git("update-ref", f"refs/heads/renovo/{base}/{tree}", tip, "0" * len(base))
                invoke("stage-check", base, tree, tip, refusal=b"renovo: remote state differs from approval\n")
            else:
                require(created["created"] is True)
                tip = created["commit"]
                tree = git("rev-parse", tip + "^{tree}")
                require(invoke("stage-check", base, tree, tip)
                        == dict(files=1, revision=base, tree=tree, commit=tip))
            require(git("rev-parse", "HEAD") == base)
        return len(cases)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        executable = args.binary.resolve(strict=True)
        print(json.dumps({"snapshots": replay(executable), "sha1": checked_git(executable, "sha1"),
                          "sha256": checked_git(executable, "sha256")}))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "NuGet lock comparison failed\n")
