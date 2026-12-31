"""Replay exact synthetic known-lock manifest-only pending candidates locally."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

FIXTURE = Path(__file__).resolve().parents[1] / "tests/support/node_pending_companions.json"
HOLD = b"renovo: pending JavaScript manifest requires paired lock verification\n"


def run(binary, fixture, legacy):
    results = []
    for case in fixture["cases"]:
        for mode in ("complete", "hidden"):
            with tempfile.TemporaryDirectory(prefix="renovo-pending-node-") as temp:
                root = Path(temp)
                repo = root / "repo"
                home = root / "home"
                repo.mkdir()
                home.mkdir()
                env = {"PATH": "/usr/bin:/bin", "HOME": str(home),
                       "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
                       "GIT_TERMINAL_PROMPT": "0"}
                def git(*args):
                    return subprocess.run(["git", "-c", "user.name=Fixture", "-c",
                        "user.email=fixture@example.invalid", *args], cwd=repo, env=env,
                        capture_output=True, timeout=10, check=True).stdout
                def cli(args, request=None):
                    return subprocess.run([binary, *args], cwd=repo, env=env,
                        input=json.dumps(request).encode() if request is not None else b"",
                        capture_output=True, timeout=10)
                def accepted(out):
                    assert out.returncode == 0 and not out.stderr, out.stderr
                    return json.loads(out.stdout)
                def stage_result(out):
                    if legacy:
                        accepted(out)
                    else:
                        assert out.returncode == 1 and not out.stdout and out.stderr == HOLD, out.stderr
                git("init", "-q", "-b", "main")
                (repo / "package.json").write_bytes(case["manifest"].encode())
                (repo / case["path"]).write_bytes(case["lock"].encode())
                git("add", "package.json", case["path"])
                git("commit", "-qm", "synthetic old fixture")
                base = git("rev-parse", "HEAD").decode().strip()
                files = {"package.json": case["manifest"]}
                if mode == "complete":
                    files[case["path"]] = case["lock"]
                deps = accepted(cli(["extract"], {"files": files, "config": "{}", "releases": {}}))
                releases = {}
                for dep in deps:
                    version = ("1.1.0" if dep["name"] == "demo"
                               else re.search(r"[0-9]+\.[0-9]+\.[0-9]+", dep["current"]).group(0))
                    releases[dep["datasource"] + ":" + dep.get("package_name",
                             dep.get("packageName", dep["name"]))] = [version]
                snapshot = {"revision": base, "files": files,
                            "config": "{packageRules:[{groupName:'weekly'}]}", "releases": releases}
                plan = accepted(cli(["plan"], snapshot))
                assert [g["name"] for g in plan["groups"]] == ["weekly"] and not plan["warnings"]
                patch = accepted(cli(["patch", "weekly"], snapshot))
                assert list(patch) == ["package.json"]
                published = accepted(cli(["branch", "weekly", base], snapshot))
                commit = published["commit"]
                tree = git("rev-parse", commit + "^{tree}").decode().strip()
                assert git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit) == b"package.json\n"
                assert git("show", f"{commit}:{case['path']}") == case["lock"].encode()
                assert json.loads(git("show", f"{commit}:package.json"))["dependencies"]["demo"] == "1.1.0"
                stage_result(cli(["stage-check", base, tree, commit]))
                accepted(cli(["withdraw-local", base, tree, commit]))
                stage_result(cli(["restore-local", base, tree, commit]))
                assert git("rev-parse", "HEAD").decode().strip() == base
                assert git("status", "--porcelain") == b""
                if not legacy:
                    assert git("rev-parse", f"refs/renovo/recovery/{base}/{tree}").decode().strip() == commit
                results.append({"manager": case["manager"], "snapshot": mode, "patch": "pending",
                    "branch": "pending", "lock_bytes_preserved": True,
                    "stage": "accepted" if legacy else "held", "withdraw": "accepted",
                    "restore": "accepted" if legacy else "held", "head_unchanged": True})
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--legacy", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    result = run(binary, json.loads(FIXTURE.read_bytes()), args.legacy)
    print(json.dumps({"binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
                      "cases": result}, sort_keys=True))


if __name__ == "__main__":
    main()
