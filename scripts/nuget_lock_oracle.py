"""Synthetic NuGet snapshots shared by the pinned XML probe and offline CLI replay."""
import json
import subprocess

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

# Isolate the cases in distinct subtrees so the read-only upstream process
# can use a single synthetic localDir without seeing unrelated parent props.
FILES = {
    "plain/App.csproj": PROJECT,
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
}
PROJECTS = tuple(name for name in FILES if name.endswith(".csproj"))
PINNED = {"sibling/App.csproj": "sibling/packages.lock.json", "reset/src/E.csproj": "reset/src/packages.lock.json"}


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
