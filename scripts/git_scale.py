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


PENDING_NODE_LOCK = b"renovo: pending JavaScript manifest requires paired lock verification\n"
MAX_WORKSPACES = 8192
WORKSPACE_MODES = ("unowned", "pending", "paired")


def measure_hold(invoke, binaries, command, repeats):
    """A deliberate pending hold is not a successful stage receipt."""
    timings = {key: [] for key in binaries}
    for run in range(repeats + 1):
        for key in (reversed(binaries) if run and run % 2 == 0 else binaries):
            start = perf_counter_ns()
            result = invoke(binaries[key], *command)
            elapsed = perf_counter_ns() - start
            require(result.returncode == 1 and result.stdout == b"" and
                    result.stderr == PENDING_NODE_LOCK)
            if run:
                timings[key].append(elapsed)
    return {"returncode": 1,
            "stdout_sha256": hashlib.sha256(b"").hexdigest(),
            "stderr_sha256": hashlib.sha256(PENDING_NODE_LOCK).hexdigest(),
            "median_ms": {key: round(median(values) / 1_000_000, 3)
                          for key, values in timings.items()}}


def workspace_entries(count, workspaces, *, known_owner=True, lock=b"{}\n"):
    """Index-only companions and independent neighboring pnpm workspaces."""
    require(1 <= count <= 256 and 1 <= workspaces <= MAX_WORKSPACES)
    for index in range(count):
        owner = f"tree/{index:04}"
        yield f"{owner}/package.json", b"{}\n"
        if known_owner:
            yield f"{owner}/app/package-lock.json", lock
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


def add_index_entries(invoke, paths):
    blobs = {}
    entries = bytearray()
    for path, data in paths:
        if data not in blobs:
            blobs[data] = invoke("git", "hash-object", "-w", "--stdin", data=data).strip()
        entries.extend(b"100644 " + blobs[data] + b"\t" + path.encode("ascii") + b"\0")
    invoke("git", "update-index", "-z", "--index-info", data=entries)


def add_companions(invoke, count, workspaces, *, known_owner=True, lock=b"{}\n"):
    add_index_entries(invoke, workspace_entries(count, workspaces,
                                               known_owner=known_owner, lock=lock))


def paired_fixture():
    """Use the checked-in actual npm graph old/new pair as frozen bytes."""
    path = Path(__file__).resolve().parents[1] / "tests/support/npm_graph.json"
    record = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
    old, new = record["request"]["files"], record["expected"]
    require(set(old) == set(new) == {"package.json", "package-lock.json"})
    require(all(type(old[key]) is type(new[key]) is str and old[key] != new[key]
                for key in old))
    return old, new


def trial(binaries, algorithm, count, repeats, *, workspaces=0, workspace_mode="unowned"):
    require(algorithm in ("sha1", "sha256") and 1 <= count <= 256 and 1 <= repeats <= 25)
    require(0 <= workspaces <= MAX_WORKSPACES and workspace_mode in WORKSPACE_MODES)
    require(bool(workspaces) or workspace_mode == "unowned")
    require(workspace_mode != "paired" or count <= 128)  # <=256 changed paths
    with TemporaryDirectory() as temp:
        home = Path(temp)
        repo = home / "repository"
        repo.mkdir()
        env = environment(home)

        def invoke_status(*args, data=None):
            return subprocess.run(args, cwd=repo, env=env, check=False,
                                  stdin=subprocess.DEVNULL if data is None else None, input=data,
                                  capture_output=True, timeout=120)

        def invoke(*args, data=None):
            result = invoke_status(*args, data=data)
            result.check_returncode()
            return result.stdout

        def git(*args):
            return invoke("git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                          "-c", "core.hooksPath=/dev/null", *args).decode("ascii").strip()

        git("init", "-q", "--initial-branch=main", "--object-format=" + algorithm)
        files = {f"item {n:03}": f"base {n}\n" for n in range(count)}
        old_pair, new_pair = paired_fixture() if workspace_mode == "paired" else (None, None)
        if workspaces:
            manifest = old_pair["package.json"] if old_pair else '{"dependencies":{"demo":"1.0.0"}}\n'
            files = {f"tree/{n:04}/app/package.json": manifest for n in range(count)}
        for name, contents in files.items():
            (repo / name).parent.mkdir(parents=True, exist_ok=True)
            (repo / name).write_text(contents, encoding="utf-8")
        git("add", ".")
        if workspaces:
            add_companions(invoke, count, workspaces,
                           known_owner=workspace_mode != "unowned",
                           lock=old_pair["package-lock.json"].encode() if old_pair else b"{}\n")
        git("commit", "-qm", "base")
        base = git("rev-parse", "HEAD")
        for n, name in enumerate(files):
            if new_pair:
                changed = new_pair["package.json"]
            else:
                changed = files[name].replace("1.0.0", "1.0.1") if workspaces else f"changed {n}\n"
            (repo / name).write_text(changed, encoding="utf-8")
        # Index-only companions must remain tracked and absent from the checkout.
        git("add", "--", *files)
        if new_pair:
            add_index_entries(invoke, ((f"tree/{n:04}/app/package-lock.json",
                                        new_pair["package-lock.json"].encode())
                                       for n in range(count)))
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
        command = ["stage-check", base, tree, commit]
        if workspace_mode == "pending":
            stage = measure_hold(invoke_status, binaries, command, repeats)
            label = "stage-check-hold"
        else:
            changed_count = count * (2 if workspace_mode == "paired" else 1)
            stage = measure(invoke, binaries, command,
                            dict(files=changed_count, revision=base, tree=tree, commit=commit), repeats)
            label = "stage-check"
        require(state() == before)
        return {"snapshot": snapshot, label: stage}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--files", type=int, default=256)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--workspaces", type=int, default=0,
                        help="add up to 8192 neighboring trees to a staged package.json review")
    parser.add_argument("--workspace-stage", choices=WORKSPACE_MODES, default="unowned",
                        help="unowned positive, known pending hold, or paired positive (max128 files)")
    args = parser.parse_args()
    try:
        binaries = {}
        if args.baseline is not None:
            binaries["baseline"] = args.baseline.resolve(strict=True)
        binaries["candidate"] = args.binary.resolve(strict=True)
        require(all(path.is_file() and os.access(path, os.X_OK) for path in binaries.values()))
        results = {algorithm: trial(binaries, algorithm, args.files, args.runs, workspaces=args.workspaces,
                                    workspace_mode=args.workspace_stage)
                   for algorithm in ("sha1", "sha256")}
        report = dict(schema=1, files=args.files, runs=args.runs, results=results)
        if args.workspaces:
            report.update(workspaces=args.workspaces, workspace_stage=args.workspace_stage,
                          tracked_paths=(2 if args.workspace_stage == "unowned" else 3) * args.files
                          + 6 * args.workspaces)
        print(json.dumps(report, sort_keys=True))
    except (OSError, ValueError, RecursionError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Git scale check failed\n")


if __name__ == "__main__":
    main()
