"""Time trusted Renovo builds on disposable SHA-1 and SHA-256 Git repositories."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns


def require(condition):
    if not condition:
        raise ValueError("Git scale check failed")


def environment(home):
    git = shutil.which("git")
    require(git is not None)
    date = "2000-01-01T00:00:00+0000"
    return dict(HOME=str(home), PATH=str(Path(git).parent) + os.pathsep + os.defpath,
                LC_ALL="C", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                GIT_TERMINAL_PROMPT="0", GIT_NO_LAZY_FETCH="1", GIT_NO_REPLACE_OBJECTS="1",
                GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)


def unique(pairs):
    record = dict(pairs)
    require(len(record) == len(pairs))
    return record


def measure(invoke, binaries, command, expected, repeats):
    timings = {key: [] for key in binaries}
    reference = None
    for run in range(repeats + 1):
        for key in (reversed(binaries) if run and run % 2 == 0 else binaries):
            start = perf_counter_ns()
            raw = invoke(binaries[key], *command)
            elapsed = perf_counter_ns() - start
            if run:
                timings[key].append(elapsed)
            result = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
            require(isinstance(result, dict) and result == expected)
            if "files" in result:
                require(type(result["files"]) is type(expected["files"]))
            if reference is None:
                reference = raw
            require(raw == reference)
    return {"sha256": hashlib.sha256(reference).hexdigest(),
            "median_ms": {key: round(median(values) / 1_000_000, 3)
                          for key, values in timings.items()}}


MAX_WORKSPACES = 8192


def workspace_entries(count, workspaces):
    """Index-only companions and independent neighboring pnpm workspaces."""
    require(1 <= count <= 256 and 1 <= workspaces <= MAX_WORKSPACES)
    for index in range(count):
        owner = f"tree/{index:04}"
        yield f"{owner}/package.json", b"{}\n"
        yield f"{owner}/app/package-lock.json", b"{}\n"
    for index in range(workspaces):
        owner = f"tree/{index:04}-extra"
        for name, data in [
            ("package.json", b"{}\n"),
            ("pnpm-workspace.yaml", b"packages: ['apps/*']\n"),
            ("pnpm-lock.yaml", b"lockfileVersion: '9.0'\n"),
            ("bun.lockb", b"marker"),
            ("notes.md", b"notes\n"),
            ("assets/icon.svg", b"<svg/>"),
        ]:
            yield f"{owner}/{name}", data


def add_companions(invoke, count, workspaces):
    blobs = {}
    entries = bytearray()
    for path, data in workspace_entries(count, workspaces):
        if data not in blobs:
            blobs[data] = invoke("git", "hash-object", "-w", "--stdin", data=data).strip()
        entries.extend(b"100644 " + blobs[data] + b"\t" + path.encode("ascii") + b"\0")
    invoke("git", "update-index", "-z", "--index-info", data=entries)


def trial(binaries, algorithm, count, repeats, *, workspaces=0):
    require(algorithm in ("sha1", "sha256") and 1 <= count <= 256 and 1 <= repeats <= 25)
    require(0 <= workspaces <= MAX_WORKSPACES)
    with TemporaryDirectory() as temp:
        home = Path(temp)
        repo = home / "repository"
        repo.mkdir()
        env = environment(home)

        def invoke(*args, data=None):
            return subprocess.run(args, cwd=repo, env=env, check=True,
                                  stdin=subprocess.DEVNULL if data is None else None, input=data,
                                  capture_output=True, timeout=120).stdout

        def git(*args):
            return invoke("git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                          "-c", "core.hooksPath=/dev/null", *args).decode("ascii").strip()

        git("init", "-q", "--initial-branch=main", "--object-format=" + algorithm)
        files = {f"item {n:03}": f"base {n}\n" for n in range(count)}
        if workspaces:
            files = {f"tree/{n:04}/app/package.json": '{"dependencies":{"demo":"1.0.0"}}\n'
                     for n in range(count)}
        for name, contents in files.items():
            (repo / name).parent.mkdir(parents=True, exist_ok=True)
            (repo / name).write_text(contents, encoding="utf-8")
        git("add", ".")
        if workspaces:
            add_companions(invoke, count, workspaces)
        git("commit", "-qm", "base")
        base = git("rev-parse", "HEAD")
        for n, name in enumerate(files):
            changed = files[name].replace("1.0.0", "1.0.1") if workspaces else f"changed {n}\n"
            (repo / name).write_text(changed, encoding="utf-8")
        # Index-only companions must remain tracked and absent from the checkout.
        git("add", "--", *files)
        tree = git("write-tree")
        commit = git("commit-tree", tree, "-p", base, "-m", "review")
        git("update-ref", f"refs/heads/renovo/{base}/{tree}", commit)
        # Deliberately keep HEAD, the index and the working copy different.
        (repo / next(iter(files))).write_bytes(b"unstaged\n")

        def state():
            contents = {}
            for directory, names, leaves in os.walk(repo):
                if ".git" in names:
                    names.remove(".git")
                for leaf in leaves:
                    path = Path(directory) / leaf
                    contents[path.relative_to(repo)] = path.read_bytes()
            return (git("symbolic-ref", "HEAD"), git("show-ref"),
                    (repo / ".git/index").read_bytes(), contents)

        before = state()
        snapshot = measure(invoke, binaries, ["snapshot", *files],
                           dict(files=files, revision=base, config="{}", releases={}), repeats)
        require(state() == before)
        stage = measure(invoke, binaries, ["stage-check", base, tree, commit],
                        dict(files=count, revision=base, tree=tree, commit=commit), repeats)
        require(state() == before)
        return {"snapshot": snapshot, "stage-check": stage}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--files", type=int, default=256)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--workspaces", type=int, default=0,
                        help="add up to 8192 neighboring trees to a staged package.json review")
    args = parser.parse_args()
    try:
        binaries = {}
        if args.baseline is not None:
            binaries["baseline"] = args.baseline.resolve(strict=True)
        binaries["candidate"] = args.binary.resolve(strict=True)
        require(all(path.is_file() and os.access(path, os.X_OK) for path in binaries.values()))
        results = {algorithm: trial(binaries, algorithm, args.files, args.runs, workspaces=args.workspaces)
                   for algorithm in ("sha1", "sha256")}
        report = dict(schema=1, files=args.files, runs=args.runs, results=results)
        if args.workspaces:
            report.update(workspaces=args.workspaces, tracked_paths=3 * args.files + 6 * args.workspaces)
        print(json.dumps(report, sort_keys=True))
    except (OSError, ValueError, RecursionError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Git scale check failed\n")


if __name__ == "__main__":
    main()
