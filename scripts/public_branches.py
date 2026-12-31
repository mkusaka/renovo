"""Rehearse manifest branch creation and conditional rollback without remotes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from threading import Barrier, BrokenBarrierError
import json
import os
from pathlib import Path
import subprocess
import tempfile

from public_corpus import (GO_ARTIFACT_HOLD, REVIEWED_ARTIFACT_HOLD, checked_toolchain_patch,
                           expect_refusal, go_group_rows, pinned_plan, probes, read_files,
                           reviewed_group_rows, reviewed_manifest, toolchain)


NODE_STAGE_HOLD = b"renovo: pending JavaScript manifest requires paired lock verification\n"

def require(condition):
    if not condition:
        raise ValueError("unexpected local Git state")


def contested_move(binary, root, env, action, base, tree, tip):
    """Check one winner for four clients replaying the same approved transition."""
    gate = Barrier(4, timeout=25)

    def attempt():
        gate.wait()
        return subprocess.run((binary, action, base, tree, tip), cwd=root, env=env,
                              input=b"", capture_output=True, timeout=25)

    with ThreadPoolExecutor(max_workers=4) as pool:
        clients = [pool.submit(attempt) for _ in range(4)]
        replies = [client.result() for client in clients]
    winner, = [reply for reply in replies if reply.returncode == 0]
    require(not winner.stderr)
    for reply in replies:
        if reply is not winner:
            require(reply.returncode == 1 and not reply.stdout and reply.stderr in (
                b"renovo: candidate unavailable or changed\n",
                b"renovo: conflicting candidate or recovery ref\n",
                b"renovo: git operation rejected\n",
            ))
    return json.loads(winner.stdout)


def selected_git(path):
    binary = Path(path).resolve(strict=True)
    require(binary.is_file() and os.access(binary, os.X_OK))
    return binary


def trial(binary, files, object_format="sha1", *, contested=False, git_binary=None,
          go_plan_sha256=None, reviewed_plan_sha256=None, expected_holds=None,
          node_pending=None):
    files = {name: value for name, value in files.items() if name != "renovate.json5"}
    with tempfile.TemporaryDirectory() as home:
        root = Path(home) / "trial"
        root.mkdir()
        paths = "/usr/bin:/bin"
        if git_binary is not None:
            # Only the chosen local Git executable is added to the trusted
            # system search path, never the caller's entire tool directory.
            tools = Path(home) / "tools"
            tools.mkdir(mode=0o700)
            (tools / "git").symlink_to(selected_git(git_binary))
            paths = str(tools) + os.pathsep + paths
        env = {"PATH": paths, "HOME": home, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_TERMINAL_PROMPT": "0"}

        def run(*args, data=None, success=True):
            result = subprocess.run(args, input=data or b"", env=env, cwd=root,
                                    capture_output=True, timeout=25)
            require(result.returncode == 0 if success else result.returncode > 0)
            return result.stdout

        def rejected_retry(name, reason):
            retry = subprocess.run((binary, "branch", name, base), cwd=root, env=env,
                                   input=json.dumps(snapshot).encode(), capture_output=True, timeout=25)
            require(retry.returncode == 1 and not retry.stdout and
                    retry.stderr == b"renovo: " + reason + b"\n")

        def git(*args):
            return run("git", *args).decode().strip()

        def rejected_stage(tree, tip):
            held = subprocess.run((binary, "stage-check", base, tree, tip), cwd=root,
                                  env=env, input=b"", capture_output=True, timeout=25)
            require(held.returncode == 1 and not held.stdout and
                    held.stderr == b"renovo: remote state differs from approval\n")

        def symbolic_retry(name, slot, *, stage=None):
            # A dangling symbolic ref is invisible to for-each-ref. Check
            # the link itself and rule out a write through it to its target.
            target = "refs/heads/rehearsal-missing"
            git("symbolic-ref", slot, target)
            rejected_retry(name, b"symbolic or unreadable candidate ref")
            if stage is not None:
                rejected_stage(*stage)
            require(git("symbolic-ref", "--no-recurse", slot) == target)
            require(not git("for-each-ref", "--format=%(refname)", target))
            git("symbolic-ref", "--delete", slot)

        git("init", "-q", "--template=", "--object-format=" + object_format, "-b", "main")
        for name, content in files.items():
            path = (root / name).resolve()
            require(path.is_relative_to(root) and ".git" not in path.relative_to(root).parts)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content.encode())
        git("add", "--", ".")
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-qm", "Public snapshot")
        base = git("rev-parse", "HEAD")
        index = (root / ".git/index").read_bytes()
        snapshot = {"revision": base, "files": files, "releases": {},
                    "config": "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}"}

        def command(*args):
            return json.loads(run(binary, *args, data=json.dumps(snapshot).encode()))

        snapshot["releases"] = probes(command("extract"))
        guarded_go = go_plan_sha256 is not None
        guarded_reviewed = reviewed_plan_sha256 is not None
        require(not (guarded_go and guarded_reviewed))
        if guarded_go or guarded_reviewed:
            require(type(expected_holds) is int and expected_holds > 0)
            if guarded_go:
                require(set(files) == {"go.mod", "go.sum"})
                pin = go_plan_sha256
            else:
                reviewed_manifest(files)
                pin = reviewed_plan_sha256
            plan = pinned_plan(run(binary, "plan", data=json.dumps(snapshot).encode()), pin)
        else:
            require(expected_holds is None)
            plan = command("plan")
        require(not plan["warnings"])
        if node_pending is not None:
            require(not guarded_go and not guarded_reviewed)
            require(set(node_pending) == {"lock", "groups"})
            require(node_pending["lock"] in ("yarn.lock", "pnpm-lock.yaml"))
            require("package.json" in files and node_pending["lock"] in files)
            require(type(node_pending["groups"]) is int and node_pending["groups"] > 0)
        created = held_count = pending_count = staged = 0
        for group in plan["groups"]:
            name = group["name"]
            denial = None
            if guarded_go:
                rows = go_group_rows(group)
                if any(not toolchain(row["dep"]) for row in rows):
                    denial = GO_ARTIFACT_HOLD
            elif guarded_reviewed:
                reviewed_group_rows(group, files)
                denial = REVIEWED_ARTIFACT_HOLD
            if denial is not None:
                before_refs = run("git", "for-each-ref", "--format=%(refname) %(objectname)")
                for args in (("patch", name), ("branch", name, base)):
                    denied = subprocess.run((binary, *args), cwd=root, env=env,
                                            input=json.dumps(snapshot).encode(), capture_output=True, timeout=25)
                    expect_refusal(denied, denial)
                    require(run("git", "for-each-ref", "--format=%(refname) %(objectname)") == before_refs)
                    require(git("rev-parse", "HEAD") == base and index == (root / ".git/index").read_bytes())
                    require(all((root / path).read_bytes() == value.encode() for path, value in files.items()))
                    require({str(path.relative_to(root)) for path in root.rglob("*")
                             if path.is_file() and ".git" not in path.relative_to(root).parts} == set(files))
                held_count += 1
                continue
            patch = command("patch", name)
            if guarded_go:
                checked_toolchain_patch(patch, files["go.mod"], rows)
            first = command("branch", name, base)
            second = command("branch", name, base)
            tip = first["commit"]
            ref = "refs/heads/" + first["branch"]
            require(first["created"] and not second["created"] and second["commit"] == tip)
            require(git("rev-parse", ref) == tip and git("rev-parse", tip + "^") == base)
            changed = git("diff", "--name-only", base, tip).splitlines()
            require(sorted(patch) == sorted(changed) and patch)
            tree = git("rev-parse", tip + "^{tree}")
            # The fixture roster pins root-only owned manifest edits versus
            # unrelated workflow changes independently of the command's exit.
            pending = node_pending is not None and "package.json" in group["checked_files"]
            if node_pending is not None:
                require(group["checked_files"] in (["package.json"], [".github/workflows/ci.yml"]))
                require(changed == group["checked_files"])
            if pending:
                lock = node_pending["lock"]
                require(run("git", "show", base + ":" + lock) == files[lock].encode())
                require(run("git", "show", tip + ":" + lock) == files[lock].encode())
                before_refs = run("git", "for-each-ref", "--format=%(refname) %(objectname)")
                denied = subprocess.run((binary, "stage-check", base, tree, tip), cwd=root, env=env,
                                        input=b"", capture_output=True, timeout=25)
                expect_refusal(denied, NODE_STAGE_HOLD)
                require(run("git", "for-each-ref", "--format=%(refname) %(objectname)") == before_refs)
            else:
                inspected = json.loads(run(binary, "stage-check", base, tree, tip))
                require(inspected == dict(files=len(changed), tree=tree, revision=base, commit=tip))
            for file, value in patch.items():
                require(run("git", "show", tip + ":" + file) == value.encode())
            run("git", "update-ref", "-d", ref, base, success=False)
            require(git("rev-parse", ref) == tip)
            if pending:
                recovery = f"refs/renovo/recovery/{base}/{tree}"
                if contested and pending_count == 0:
                    result = contested_move(binary, root, env, "withdraw-local", base, tree, tip)
                else:
                    result = json.loads(run(binary, "withdraw-local", base, tree, tip))
                require(result == {"restored": False, "commit": tip})
                require(git("rev-parse", recovery) == tip)
                require(not git("for-each-ref", "--format=%(refname)", ref))
                before_refs = run("git", "for-each-ref", "--format=%(refname) %(objectname)")
                denied = subprocess.run((binary, "restore-local", base, tree, tip), cwd=root, env=env,
                                        input=b"", capture_output=True, timeout=25)
                expect_refusal(denied, NODE_STAGE_HOLD)
                require(run("git", "for-each-ref", "--format=%(refname) %(objectname)") == before_refs)
                rejected_retry(name, b"conflicting candidate or recovery ref")
                require(run("git", "for-each-ref", "--format=%(refname) %(objectname)") == before_refs)
                require(git("rev-parse", "HEAD") == base and index == (root / ".git/index").read_bytes())
                require(all((root / path).read_bytes() == value.encode() for path, value in files.items()))
                # Fixture owns this recovery slot; CAS cleanup is not a product restore.
                git("update-ref", "-d", recovery, tip)
                created += 1
                pending_count += 1
                continue
            if staged == 0:
                # An independent writer advances the ref to the same tree
                # with a different parent. Neither retry nor stale rollback
                # may take ownership of the writer's commit.
                advanced = git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                               "commit-tree", tree, "-p", tip, "-m", "Independent update")
                git("update-ref", ref, advanced, tip)
                rejected_retry(name, b"branch diverged")
                require(git("rev-parse", ref) == advanced)
                run("git", "update-ref", "-d", ref, tip, success=False)
                require(git("rev-parse", ref) == advanced)
                # The fixture writer restores its own update conditionally.
                git("update-ref", ref, tip, advanced)
                recovery = f"refs/renovo/recovery/{base}/{tree}"
                for restore, action in enumerate(("withdraw-local", "restore-local")):
                    if contested:
                        result = contested_move(binary, root, env, action, base, tree, tip)
                    else:
                        result = json.loads(run(binary, action, base, tree, tip))
                    require(result == {"restored": bool(restore), "commit": tip})
                    present, absent = (ref, recovery) if restore else (recovery, ref)
                    require(git("rev-parse", present) == tip)
                    require(not git("for-each-ref", "--format=%(refname)", absent))
                    if not restore:
                        rejected_retry(name, b"conflicting candidate or recovery ref")
                        rejected_stage(tree, tip)
                        require(git("rev-parse", recovery) == tip)
                        require(not git("for-each-ref", "--format=%(refname)", ref))
                        # An interrupted external restoration can leave two
                        # direct refs at the same approved commit.
                        git("update-ref", "--no-deref", ref, tip, "0" * len(tip))
                        for blocked_action in ("restore-local", "withdraw-local"):
                            held = subprocess.run((binary, blocked_action, base, tree, tip),
                                                  cwd=root, env=env, input=b"",
                                                  capture_output=True, timeout=25)
                            require(held.returncode == 1 and not held.stdout and
                                    held.stderr == b"renovo: conflicting candidate or recovery ref\n")
                            require(git("rev-parse", ref) == git("rev-parse", recovery) == tip)
                        rejected_stage(tree, tip)
                        rejected_retry(name, b"conflicting candidate or recovery ref")
                        require(git("rev-parse", ref) == git("rev-parse", recovery) == tip)
                        git("update-ref", "--no-deref", "-d", ref, tip)
                require(json.loads(run(binary, "stage-check", base, tree, tip)) == inspected)
                reused = command("branch", name, base)
                require(not reused["created"] and reused["commit"] == tip)
                symbolic_retry(name, recovery, stage=(tree, tip))
                require(git("rev-parse", ref) == tip)
            git("update-ref", "-d", ref, tip)
            if staged == 0:
                symbolic_retry(name, ref)
            created += 1
            staged += 1
        require(not git("remote") and git("branch", "--format=%(refname)") == "refs/heads/main")
        require(git("rev-parse", "HEAD") == base and index == (root / ".git/index").read_bytes())
        require(all((root / key).read_bytes() == value.encode() for key, value in files.items()))
        require(created + held_count == len(plan["groups"]))
        if guarded_go:
            require(held_count == expected_holds and created > 0)
        elif guarded_reviewed:
            require(held_count == expected_holds and created == 0)
        if node_pending is not None:
            require(pending_count == node_pending["groups"] and staged == created - pending_count)
        else:
            require(pending_count == 0)
        return created


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    parser.add_argument("--git-binary", type=Path,
                        help="trusted Git executable for alternate toolchain comparison")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if args.git_binary is not None:
        try:
            args.git_binary = selected_git(args.git_binary)
        except (OSError, ValueError):
            parser.exit(1, "Invalid Git executable.\n")
    cases = json.loads(Path("fixtures/public-corpus.json").read_bytes())
    failed = 0
    for name, case in cases.items():
        try:
            count = trial(binary, read_files(args.root / name, case["files"]), args.object_format,
                          contested=True, git_binary=args.git_binary,
                          go_plan_sha256=case.get("go_plan_sha256"), reviewed_plan_sha256=case.get("reviewed_plan_sha256"),
                          expected_holds=case["expected"].get("held"),
                          node_pending=case.get("node_pending"))
            require(count == case["expected"]["patched"])
            if "node_pending" in case:
                print(name, count, "pending_stage_holds", case["node_pending"]["groups"], flush=True)
            else:
                print(name, count, flush=True)
        except subprocess.TimeoutExpired:
            failed += 1
            print(name, "rehearsal timeout", flush=True)
        except (OSError, KeyError, ValueError, BrokenBarrierError, subprocess.SubprocessError):
            failed += 1
            print(name, "rehearsal failed", flush=True)
    return int(not cases or bool(failed))


if __name__ == "__main__":
    raise SystemExit(main())

