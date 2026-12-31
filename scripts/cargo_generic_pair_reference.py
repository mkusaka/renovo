"""Disposable committed Cargo owner path replay, not a solver or receipt."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import require


def run_case(binary, fixture, object_format, case):
    with tempfile.TemporaryDirectory(prefix="renovo-cargo-owner-") as work:
        root = Path(work)
        repo, home = root / "repo", root / "home"
        repo.mkdir()
        home.mkdir()
        env = {
            "HOME": str(home),
            "PATH": "/usr/bin:/bin",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_AUTHOR_NAME": "Fixture",
            "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
            "GIT_COMMITTER_NAME": "Fixture",
            "GIT_COMMITTER_EMAIL": "fixture@example.invalid",
        }

        def git(*args):
            run = subprocess.run(["/usr/bin/git", *args], cwd=repo, env=env,
                                 input=b"", capture_output=True, check=True, timeout=10)
            return run.stdout.decode().strip()

        def cli(*args):
            run = subprocess.run([str(binary), *args], cwd=repo, env=env,
                                 input=b"", capture_output=True, timeout=10)
            require(run.returncode in (0, 1))
            require(bool(run.stdout) == (run.returncode == 0))
            return run.returncode, run.stdout

        def write(path, body):
            destination = repo / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(body)

        originals = fixture["request"]["files"]
        old_manifest = originals["Cargo.toml"]
        new_manifest = old_manifest.replace('fixture-leaf = "1.0.0"', 'fixture-leaf = "1.1.0"')
        old_lock, new_lock = originals["Cargo.lock"], fixture["expected"]["Cargo.lock"]
        require(old_manifest != new_manifest and old_lock != new_lock)
        git("init", "-q", "-b", "main", "--object-format=" + object_format)
        write("Cargo.toml", '[workspace]\nmembers = ["member"]\n')
        write("member/Cargo.toml", old_manifest)
        write("Cargo.lock", old_lock)
        write("other/Cargo.lock", old_lock)
        write("README.md", "original\n")
        nearest = case in ("nearest", "nearest-extra-root")
        if nearest:
            write("member/Cargo.lock", old_lock)
        git("add", ".")
        git("commit", "-qm", "base")
        base = git("rev-parse", "HEAD")
        if case == "manifest-mode-only":
            git("update-index", "--chmod=+x", "member/Cargo.toml")
        elif case != "unrelated-lock-only":
            write("member/Cargo.toml", new_manifest)
            git("add", "member/Cargo.toml")
        owner = "member/Cargo.lock" if nearest else "Cargo.lock"
        if case == "deleted-root":
            git("rm", "--cached", owner)
        elif case == "linked-root":
            blob = git("hash-object", "-w", "README.md")
            git("update-index", "--cacheinfo", "120000", blob, owner)
        elif case == "mode-only-root":
            git("update-index", "--chmod=+x", owner)
        elif case != "unrelated-lock-only":
            write(owner, new_lock)
            git("add", owner)
        if case == "nearest-extra-root":
            write("Cargo.lock", new_lock)
            git("add", "Cargo.lock")
        if case in ("other-lock", "unrelated-lock-only"):
            write("other/Cargo.lock", new_lock)
            git("add", "other/Cargo.lock")
        if case == "with-unrelated":
            write("README.md", "unrelated edit\n")
            git("add", "README.md")
        tree = git("write-tree")
        commit = git("commit-tree", tree, "-p", base, "-m", "fixture")
        branch = f"refs/heads/renovo/{base}/{tree}"
        recovery = f"refs/renovo/recovery/{base}/{tree}"
        git("update-ref", branch, commit)
        status = cli("stage-check", base, tree, commit)
        require(cli("withdraw-local", base, tree, commit)[0] == 0)
        recovered = cli("restore-local", base, tree, commit)
        if recovered[0] == 0:
            require(git("rev-parse", branch) == commit)
            require(cli("stage-check", base, tree, commit)[0] == status[0])
        else:
            require(git("rev-parse", recovery) == commit)
        require(git("rev-parse", "HEAD") == base)
        return [status[0], recovered[0]]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path)
    args = parser.parse_args()
    require(args.before is not None or args.after is not None)
    path = Path(__file__).resolve().parent.parent / "tests/support/cargo_lock_only_caret_review.json"
    fixture = json.loads(path.read_bytes())
    cases = (
        "shared", "nearest", "nearest-extra-root", "other-lock",
        "unrelated-lock-only", "deleted-root", "linked-root", "mode-only-root",
        "manifest-mode-only", "with-unrelated",
    )
    positive = ("shared", "nearest", "with-unrelated")
    mode_negative = ("deleted-root", "linked-root", "mode-only-root", "manifest-mode-only")
    rows = {}
    for object_format in ("sha1", "sha256"):
        for case in cases:
            row = {}
            if args.before:
                before = run_case(args.before.resolve(strict=True), fixture, object_format, case)
                require(before == ([1, 0] if case in mode_negative else [0, 0]))
                row["before"] = before
            if args.after:
                after = run_case(args.after.resolve(strict=True), fixture, object_format, case)
                require(after == ([0, 0] if case in positive else [1, 1]))
                row["after"] = after
            rows[f"{object_format}/{case}"] = row
    print(json.dumps(rows, sort_keys=True))


if __name__ == "__main__":
    main()
