"""Compare Classic's local link diagnostics with Renovo using an offline archive."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compare import load, require
from yarn_oracle import fixture, receipts

SRI = "prL3kGtyG7o9Z9Sv8IPfBNrWTDmXB4Qbes8A9rEzt6wkJV8mUvoirjU0Mp3GGAU06Y0XQyA3/2/RQFVuK7MTfg=="
CASES = [
    ("1.2.3", "1.2.3", True, "linked"),
    ("1.2.4", "1.2.3", True, "mismatch"),
    ("^1.0.0", "1.2.3", True, "linked"),
    ("workspace:*", "1.2.3", True, "mismatch"),
    ("*", "1.2.3", True, "linked"),
    ("1.2.3", None, True, "ignored"),
    ("1.2.3", "1.2.3", False, "nonprivate"),
]


def unpack(archive, root):
    with archive.open("rb") as source:
        data = source.read(3_000_000)
    require(base64.b64encode(hashlib.sha512(data).digest()).decode() == SRI)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        members = tar.getmembers()
        require(len(members) == len({m.name for m in members}))
        require(sum(m.size for m in members) < 12_000_000)
        require(all(m.isfile() and m.name.startswith("package/") and ".." not in Path(m.name).parts
                    for m in members))
        tar.extractall(root, filter="data")
    return root / "package/bin/yarn.js"


def scenario(original, selector, version, private):
    files = original.copy()
    manifest = load(files["package.json"])
    manifest.update(private=private, workspaces=["pkgs/*"])
    files["package.json"] = json.dumps(manifest)
    files["pkgs/app/package.json"] = json.dumps(
        dict(name="app", version="0.1.0", dependencies={"lib": selector}))
    lib = dict(name="lib")
    if version:
        lib["version"] = version
    files["pkgs/lib/package.json"] = json.dumps(lib)
    return dict(files=files, config='{"groupName":"weekly"}',
                releases={"npm:demo": ["1.1.0"], "npm:@org/two": ["1.0.0"], "npm:lib": ["1.2.3"]})


def observe(node, cli, work, files):
    for path, body in files.items():
        file = work / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(body)
    result = subprocess.run([node, cli, "--no-default-rc", "--offline", "--ignore-scripts",
                             "--silent", "workspaces", "info"], cwd=work,
                            env={"HOME": str(work.parent), "PATH": str(Path(node).parent)},
                            capture_output=True, timeout=30)
    if result.returncode != 0:
        require(b"can only be enabled in private projects" in result.stderr)
        return "nonprivate"
    info = load(result.stdout)
    require(info["app"]["location"] == "pkgs/app")
    links = info["app"]["workspaceDependencies"]
    mismatches = info["app"]["mismatchedWorkspaceDependencies"]
    if "lib" not in info:
        require(not links and not mismatches and b"Missing version" in result.stderr)
        return "ignored"
    require(info["lib"]["location"] == "pkgs/lib")
    require((links, mismatches) in [(["lib"], []), ([], ["lib"])])
    return "linked" if links else "mismatch"


def replay(binary, archive):
    node = shutil.which("node")
    require(node is not None)
    original = fixture(receipts(), ())
    with TemporaryDirectory() as temp:
        root = Path(temp)
        cli = unpack(archive, root)
        for selector, version, private, expected in CASES:
            payload = scenario(original, selector, version, private)
            observed = observe(node, cli, root / "project", payload["files"])
            require(observed == expected)
            result = subprocess.run([binary, "plan"], cwd=root, env={}, check=True,
                                    input=json.dumps(payload).encode(), capture_output=True, timeout=30)
            owner, = load(result.stdout)["workspaces"]
            require(not result.stderr and owner["manager"] == "yarn")
            require(owner["members"] == ["pkgs/app/package.json", "pkgs/lib/package.json"])
            hold = ["shared_resolution_disabled"]
            if observed != "linked":
                hold.append("unverified_yarn_workspace")
            require(owner["shared_lock"]["blockers"] == hold)
    return dict(classic="1.22.22", cases=len(CASES))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.binary.resolve(), args.archive)))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError, tarfile.TarError):
        parser.exit(1, "Yarn workspace comparison failed\n")
