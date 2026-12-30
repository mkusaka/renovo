"""Exercise create, replay, inspection and conditional rollback in a disposable clone."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import sys
import npm_workspace_oracle
import workspace_review
from wire import verify as verify_protocol


def require(value):
    if not value:
        raise ValueError("unexpected branch state")


def rehearse_retirement(run, binary, snapshot, head):
    """Model a trusted supervisor withdrawing approval when an update disappears."""
    base = snapshot["revision"]
    planned, = json.loads(run(binary, "plan", data=snapshot))["groups"]
    job, = planned["jobs"]
    update, = job["updates"]
    require(planned["name"] == "weekly" and update["next"] == "1.1.1")
    prior = dict(name=planned["name"], updates=[update])
    # The next target and PR are synthetic. No new artifact is produced.
    target = dict(prior, updates=[dict(update, next="1.1.2")])
    pr = dict(number=3, head=head, group=prior, bot_owned=True, manually_edited=False)
    state = dict(base=base, complete=True, desired=[target], open=[pr],
                 policy=dict(dependencyDashboard=True, dependencyDashboardApproval=True))

    def observe(expected, **changes):
        request = dict(state, **changes)
        report = json.loads(run(binary, "lifecycle", data=request))
        require(report["expected_base"] == base)
        require(report["decisions"] == [dict(group=target["name"], action=expected,
                                             number=3 if request["open"] else None,
                                             expected_head=head if request["open"] else None)])
        return report["dashboard_update"]

    state["dashboard"] = observe("request_approval")
    row, = state["dashboard"]
    require(row["approval_required"] is True)
    saved = [dict(base=base, group=target)]
    state["approvals"] = saved
    state["dashboard"] = observe("update")
    row, = state["dashboard"]
    require(row["approval_required"] is False)
    require(observe("hold_incomplete", complete=False, desired=[]) is None)
    require(observe("update") is None)
    require(observe("close", desired=[]) == [])
    state.update(dashboard=[], approvals=[])
    for opened, action in (([pr], "update"), ([], "create")):
        row, = observe("request_approval", open=opened)
        require(row["approval_required"] is True)
        # Negative control: only the controller knows this approval was retired.
        row, = observe(action, open=opened, approvals=saved)
        require(row["approval_required"] is False)


def linked_publication(binary, request, object_format):
    """Branch only in a separate disposable repo containing the reviewed fixtures."""
    paths = ["api/package.json", "package-lock.json", "package.json", "web/package.json"]
    files = request["files"]
    if "ui/package.json" in files:
        paths.insert(3, "ui/package.json")
    require(sorted(files) == paths and object_format in ("sha1", "sha256"))
    with tempfile.TemporaryDirectory() as scratch:
        repo = Path(scratch)
        env = {"PATH": "/usr/bin:/bin", "HOME": scratch, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_TERMINAL_PROMPT": "0", "GIT_CONFIG_GLOBAL": "/dev/null"}

        def run(*args, data=None, error=None):
            result = subprocess.run(args, cwd=repo, env=env, capture_output=True, timeout=30,
                                    input=json.dumps(data).encode() if data is not None else b"")
            if error:
                require(result.returncode == 1 and not result.stdout
                        and result.stderr == f"renovo: {error}\n".encode())
            else:
                require(result.returncode == 0)
            return result.stdout

        def git(*args):
            return run("git", *args).decode().strip()

        git("init", "-q", "-b", "main", "--object-format=" + object_format)
        for name in paths:
            (repo / name).parent.mkdir(exist_ok=True)
            (repo / name).write_text(files[name])
        git("add", "--", *paths)
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-qm", "Linked workspace")
        base = git("rev-parse", "HEAD")
        index = (repo / ".git/index").read_bytes()
        command = (binary, "branch-workspace", "weekly", base)
        reviewed = dict(request, revision=base)
        cutoff = 1_704_081_600  # January 1, 2024 at 04:00 UTC
        config = json.dumps(dict(groupName="weekly", minimumGroupSize=2, schedule=["monthly"],
                                 timezone="UTC", minimumReleaseAge="1 day",
                                 minimumReleaseAgeBuffer="30 minutes"))

        def eligible(now, missing=False):
            return workspace_review.current(
                lambda snapshot: run(binary, "plan", data=snapshot), reviewed, base=base, config=config,
                releases={"npm:picocolors": ["1.1.1"]}, now=now,
                published={} if missing else {"npm:picocolors": {"1.1.1": cutoff - 88200}})

        refs = git("show-ref")
        require(not eligible(cutoff - 1))
        require(not eligible(cutoff, missing=True))
        require(git("show-ref") == refs)
        for drop in range(2):
            run(*command, data=dict(reviewed, trusted=[reviewed["trusted"][drop]]),
                error="invalid workspace transaction")
        # Whitespace is irrelevant to JSON validation but part of the
        # immutable Git blob. A valid in-memory transaction must still hold.
        stale = dict(reviewed, files={**files, "api/package.json": files["api/package.json"] + "\n"})
        require(json.loads(run(binary, "verify-workspace", "weekly", base, data=stale)) ==
                dict(verified=True, members=len(paths) - 2, updates=2))
        run(*command, data=stale, error="workspace publication failed")
        require(git("show-ref") == refs)
        require(eligible(cutoff))
        first = json.loads(run(*command, data=reviewed))
        commit = first["commit"]
        tree = git("rev-parse", commit + "^{tree}")
        branch = f"renovo/{base}/{tree}"
        require(first == dict(branch=branch, commit=commit, created=True))
        require(eligible(cutoff + 3599))
        require(json.loads(run(*command, data=reviewed)) == dict(first, created=False))
        require(not eligible(cutoff + 3600))
        require(git("show-ref").splitlines() == [f"{base} refs/heads/main", f"{commit} refs/heads/{branch}"])
        require(git("rev-list", "--parents", "-n", "1", commit).split() == [commit, base])
        require(git("ls-tree", "-r", "--name-only", commit).splitlines() == paths)
        expected = {**files, **request["candidates"]}
        for path in ("api/package.json", "web/package.json"):
            require(files[path].count("1.1.0") == 1)
            expected[path] = files[path].replace("1.1.0", "1.1.1")
        for path in paths:
            require(run("git", "show", commit + ":" + path) == expected[path].encode())
            require((repo / path).read_text() == files[path])
        staged = json.loads(run(binary, "stage-check", base, tree, commit))
        require(staged["files"] == 3 and staged["tree"] == tree)
        require(git("rev-parse", "HEAD") == base and (repo / ".git/index").read_bytes() == index)


def rehearse(binary, archive=None, object_format="sha1"):
    binary = str(Path(binary).resolve(strict=True))
    require(verify_protocol(binary) == 15)
    with tempfile.TemporaryDirectory() as empty:
        audit = subprocess.run([binary, "check-provider", binary], env={}, cwd=empty,
                               input=Path("fixtures/mixed.json").read_bytes(),
                               capture_output=True, timeout=75, check=True)
        require(json.loads(audit.stdout) == dict(schema=1, manifests=2, groups=1,
                                                 dependencies=2, edits=2, custom_dependencies=0))
    manifest = '{"name":"probe","version":"0.1.0","dependencies":{"picocolors":"1.1.0"}}\n'
    tree = Path("fixtures/npm")
    original = (tree / "base.json").read_text()
    expected = (tree / "expected.json").read_bytes()
    receipt = json.loads((tree / "release.json").read_bytes())
    with tempfile.TemporaryDirectory() as root:
        repo = Path(root) / "repo"
        repo.mkdir()
        env = {"PATH": "/usr/bin:/bin", "HOME": root, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_TERMINAL_PROMPT": "0", "GIT_CONFIG_GLOBAL": "/dev/null"}

        def run(*args, data=None, ok=True):
            proc = subprocess.run(args, cwd=repo, env=env, capture_output=True,
                                  input=json.dumps(data).encode(), timeout=20)
            require((proc.returncode == 0) == ok)
            return proc.stdout

        def git(*args):
            return run("git", *args).decode().strip()

        if sys.platform == "linux":
            ledger = Path(root) / "ledger"
            ledger.mkdir(mode=0o700)
            clean = {"schema": 1, "absent": 0, "running": 0, "paused": 0,
                     "exited": 0, "other": 0}
            require(json.loads(run(binary, "sandbox-status", str(ledger))) == clean)
            require(not run(binary, "tracked-artifacts", str(ledger), data={}, ok=False))
            require(not list(ledger.iterdir()))
            ledger.chmod(0o755)
            require(not run(binary, "sandbox-status", str(ledger), ok=False))

        git("init", "-q", "-b", "main", "--object-format=" + object_format)
        files = {"web/package.json": manifest, "web/package-lock.json": original}
        (repo / "web").mkdir()
        for name, text in files.items():
            (repo / name).write_text(text)
        git("add", "web")
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-qm", "Fixture")
        base = git("rev-parse", "HEAD")
        index = (repo / ".git/index").read_bytes()
        snapshot = {"revision": base, "files": files, "releases": {"npm:picocolors": ["1.1.1"]},
                    "config": "{packageRules:[{matchManagers:['npm'],groupName:'weekly'}]}"}
        payload = {"snapshot": snapshot, "trusted": [receipt]}
        command = (binary, "branch-npm", "weekly", base)
        if archive is not None:
            require(0 < archive.stat().st_size <= 8 << 20)
            compressed = archive.read_bytes()
            digest = base64.b64encode(hashlib.sha512(compressed).digest()).decode()
            require(receipt["integrity"] == "sha512-" + digest)
            command = (binary, "branch-npm-verified", "weekly", base)
            run(*command, data=payload, ok=False)
            payload["archives"] = [{"package": receipt["package"], "tgz_base64":
                                    base64.b64encode(compressed).decode()}]
            # This second snapshot has no Git backing. Use a synthetic
            # identity of the same width only for in-memory verification.
            revision = "a" * len(base)
            linked = npm_workspace_oracle.linked_workspace(receipt, payload["archives"], revision)
            verify = (binary, "verify-workspace", "weekly", revision)
            require(json.loads(run(*verify, data=linked)) == dict(verified=True, members=2, updates=2))
            candidate = json.loads(linked["candidates"]["package-lock.json"])
            candidate["packages"]["node_modules/api"]["resolved"] = "web"
            linked["candidates"]["package-lock.json"] = json.dumps(candidate)
            require(not run(*verify, data=linked, ok=False))
            sibling = npm_workspace_oracle.linked_workspace(receipt, payload["archives"], revision, sibling=True)
            require(json.loads(run(*verify, data=sibling)) == dict(verified=True, members=2, updates=2))
            linked_publication(binary, sibling, object_format)
            candidate = json.loads(sibling["candidates"]["package-lock.json"])
            candidate["packages"]["api"]["dependencies"]["web"] = "0.1.1"
            sibling["candidates"]["package-lock.json"] = json.dumps(candidate)
            require(not run(*verify, data=sibling, ok=False))
            development = npm_workspace_oracle.linked_workspace(
                receipt, payload["archives"], revision, sibling=True, development=True)
            linked_publication(binary, development, object_format)
            candidate = json.loads(development["candidates"]["package-lock.json"])
            api = candidate["packages"]["api"]
            api["dependencies"].update(api.pop("devDependencies"))
            development["candidates"]["package-lock.json"] = json.dumps(candidate)
            require(not run(*verify, data=development, ok=False))
            wrapped = npm_workspace_oracle.chained_workspace(
                receipt, payload["archives"], revision, packages_object=True)
            linked_publication(binary, wrapped, object_format)
            chained = npm_workspace_oracle.chained_workspace(receipt, payload["archives"], revision)
            # A resolver may not collapse the approved packages object to its array.
            require(not run(*verify, data=dict(wrapped, candidates=chained["candidates"]), ok=False))
            caret = npm_workspace_oracle.chained_workspace(receipt, payload["archives"], revision, caret=True)
            linked_publication(binary, caret, object_format)
            # Local ranges are immutable even when an exact pin would still resolve.
            require(not run(*verify, data=dict(caret, candidates=chained["candidates"]), ok=False))
            linked_publication(binary, chained, object_format)
            # The unedited intermediary has no grant to change a local link.
            candidate = json.loads(chained["candidates"]["package-lock.json"])
            candidate["packages"]["ui"]["dependencies"]["web"] = "0.1.1"
            chained["candidates"]["package-lock.json"] = json.dumps(candidate)
            require(not run(*verify, data=chained, ok=False))
            require(not git("branch", "--list", "renovo/*"))
        first = json.loads(run(*command, data=payload))
        ref = "refs/heads/" + first["branch"]
        commit = first["commit"]
        require(first["created"] and git("rev-parse", ref) == commit)
        rehearse_retirement(run, binary, snapshot, commit)
        # Discard the first response and resubmit the approved request.
        retry = json.loads(run(*command, data=payload))
        require(not retry["created"] and retry["commit"] == commit)
        require(run("git", "show", commit + ":web/package-lock.json") == expected)
        tree_id = git("rev-parse", commit + "^{tree}")
        checked = json.loads(run(binary, "stage-check", base, tree_id, commit))
        require(checked["files"] == 2 and checked["tree"] == tree_id)
        run(binary, "stage-check", base, base, commit, ok=False)
        # Refuse rollback when the observed tip does not match the expected tip.
        run(binary, "withdraw-local", base, tree_id, base, ok=False)
        require(git("rev-parse", ref) == commit)
        run(binary, "withdraw-local", base, tree_id, commit)
        require(not git("branch", "--list", "renovo/*"))
        require(git("rev-parse", "refs/renovo/recovery/" + base + "/" + tree_id) == commit)
        run(binary, "restore-local", base, tree_id, commit)
        run("git", "update-ref", "-d", ref, base, ok=False)
        require(git("rev-parse", ref) == commit)
        git("update-ref", "-d", ref, commit)
        require(not git("branch", "--list", "renovo/*") and git("rev-parse", "HEAD") == base)
        require(index == (repo / ".git/index").read_bytes())
        require(all((repo / name).read_text() == text for name, text in files.items()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--archive", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(npm_workspace_oracle.replay(args.binary)))
    except npm_workspace_oracle.ReplayMismatch as error:
        parser.exit(1, f"{error}\n")
    except (OSError, ValueError):
        parser.exit(1, "npm workspace replay failed\n")
    try:
        for object_format in ("sha1", "sha256"):
            rehearse(args.binary, args.archive, object_format)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Local publication rehearsal failed\n")
    print("Local publication rehearsal passed")
