"""Test the linked workspace rehearsal with a CLI double and real disposable Git refs."""
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from npm_workspace_oracle import chained_workspace, linked_workspace
from rehearse import linked_publication
from workspace_review import current


RUN = subprocess.run


class LinkedPublication(unittest.TestCase):
    def exercise(self, fmt, fault=None, *, development=False, chain=False):
        if chain:
            request = chained_workspace({"package": "picocolors"}, [], "a" * 40)
            self.assertEqual([r["file"] for r in request["trusted"]], ["api/package.json", "web/package.json"])
        else:
            request = linked_workspace({"package": "picocolors"}, [], "a" * 40,
                                       sibling=True, development=development)
        original = json.dumps(request)
        calls = []
        tip = {}
        times = []

        def dispatch(argv, **options):
            if argv[0] == "git":
                self.assertNotIn(argv[1], ("clone", "fetch", "pull", "push"))
                return RUN(argv, **options)
            self.assertEqual(argv[0], "fixture")
            repo = Path(options["cwd"])
            calls.append(repo)

            def git(*args, data=b""):
                proc = RUN(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                            *args], input=data, cwd=repo, env=options["env"], capture_output=True,
                           check=True, timeout=20)
                return proc.stdout.decode().strip()

            def ok(body):
                return subprocess.CompletedProcess(argv, 0, json.dumps(body).encode(), b"")

            if argv[1] == "stage-check":
                self.assertEqual(argv[3:], (tip["tree"], tip["commit"]))
                return ok(dict(files=2 if fault == "count" else 3, tree=tip["tree"]))
            payload = json.loads(options["input"])
            base = git("rev-parse", "HEAD")
            if argv[1] == "plan":
                self.assertEqual(set(payload), {"revision", "files", "config", "time", "releases"})
                self.assertEqual(payload["revision"], base)
                self.assertEqual(payload["files"], request["files"])
                self.assertEqual(payload["releases"], {"npm:picocolors": ["1.1.1"]})
                config = json.loads(payload["config"])
                self.assertEqual(config, dict(groupName="weekly", minimumGroupSize=2, schedule=["monthly"],
                                              timezone="UTC", minimumReleaseAge="1 day",
                                              minimumReleaseAgeBuffer="30 minutes"))
                now = payload["time"]["now"]
                published = payload["time"]["published"]
                times.append((now, bool(published)))
                if published:
                    self.assertEqual(published, {"npm:picocolors": {"1.1.1": 1703993400}})
                paths = ["api/package.json", "web/package.json"]
                shared = dict(affected_groups={"weekly": paths}, conflicts=[], blockers=["shared_resolution_disabled"])
                owner = dict(manager="npm", root=".", manifest="package.json", lockfile="package-lock.json",
                             members=request["members"])
                groups = []
                if (published and 1704081600 <= now < 1704085200) or fault == "early":
                    owner["shared_lock"] = shared
                    jobs = [dict(manager="npm", workspace=row["dep"]["file"].split("/")[0], updates=[row])
                            for row in request["group"]["updates"]]
                    groups.append(dict(name="weekly", checked_files=paths, jobs=jobs))
                    if fault == "drift" and tip:
                        jobs[1]["updates"] = [dict(jobs[1]["updates"][0], next="1.1.2")]
                    if fault == "warnings":
                        return ok(dict(schema=1, groups=groups, warnings=["missing release timestamp"], workspaces=[owner]))
                    if fault == "competing-lock":
                        shared["conflicts"].append("yarn.lock")
                warnings = [] if published else ["npm:picocolors: missing release timestamp"]
                return ok(dict(schema=1, groups=groups, warnings=warnings, workspaces=[owner]))
            self.assertEqual(argv[2:], ("weekly", base))
            self.assertEqual(payload["revision"], base)
            self.assertEqual(len(base), 40 if fmt == "sha1" else 64)
            stale = payload["files"] != request["files"]
            if argv[1] == "verify-workspace":
                self.assertTrue(stale)
                return ok(dict(verified=True, members=3 if chain else 2, updates=2))
            self.assertEqual(argv[1], "branch-workspace")
            if stale or len(payload["trusted"]) == 1:
                error = "workspace publication failed" if stale else "invalid workspace transaction"
                if stale and fault == "stale-ref":
                    git("branch", "unexpected")
                return subprocess.CompletedProcess(argv, 1, b"", f"renovo: {error}\n".encode())
            self.assertEqual(payload, dict(request, revision=base))
            if tip:
                return ok(dict(commit=tip["commit"], branch=tip["branch"], created=fault == "retry"))
            edits = dict(payload["candidates"])
            for member in ("api/package.json", "web/package.json"):
                edits[member] = payload["files"][member].replace("1.1.0", "1.1.1")
            if fault == "intermediary":
                edits["ui/package.json"] = payload["files"]["ui/package.json"] + "\n"
            if fault == "redirect":
                api = json.loads(edits["api/package.json"])
                api["devDependencies" if development else "dependencies"]["web"] = "0.1.1"
                edits["api/package.json"] = json.dumps(api)
            if fault == "role":
                api = json.loads(edits["api/package.json"])
                api["dependencies"].update(api.pop("devDependencies"))
                edits["api/package.json"] = json.dumps(api)
            private = repo / ".git" / "test-index"
            env = dict(options["env"], GIT_INDEX_FILE=str(private))
            options["env"] = env
            git("read-tree", base)
            for name, text in edits.items():
                blob = git("hash-object", "-w", "--stdin", data=text.encode())
                git("update-index", "--cacheinfo", "100644", blob, name)
            tree = git("write-tree")
            commit = git("commit-tree", tree, "-p", base, "-m", "Reviewed fixture")
            branch = f"renovo/{base}/{tree}"
            git("update-ref", "refs/heads/" + branch, commit)
            tip.update(tree=tree, commit=commit, branch=branch)
            return ok(dict(commit=commit, branch=branch, created=True))

        with patch("subprocess.run", side_effect=dispatch):
            linked_publication("fixture", request, fmt)
        self.assertEqual(json.dumps(request), original)
        self.assertEqual(len(calls), 12)
        self.assertEqual(times, [(1704081599, True), (1704081600, False), (1704081600, True),
                                 (1704085199, True), (1704085200, True)])
        self.assertFalse(calls[0].exists())

    def test_changed_approval_or_clock_does_not_reach_the_planner(self):
        base = "a" * 40
        request = linked_workspace({}, [], base, sibling=True)
        for revision, now in (("b" * 40, 1), (base, True), (base, -1)):
            with self.subTest(revision=revision, now=now), self.assertRaises(ValueError):
                current(lambda _: self.fail("unexpected planner call"), request, base=revision,
                        now=now, config="{}", releases={}, published={})

    def test_both_git_formats_preserve_the_reviewed_tree(self):
        for fmt in ("sha1", "sha256"):
            with self.subTest(fmt=fmt):
                self.exercise(fmt)
                self.exercise(fmt, development=True)
                self.exercise(fmt, chain=True)

    def test_rejects_changed_link_unexpected_ref_and_ambiguous_retries(self):
        for fault in ("stale-ref", "retry", "redirect", "count", "early", "drift", "competing-lock", "warnings"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.exercise("sha1", fault)
        with self.assertRaises(ValueError):
            self.exercise("sha256", "role", development=True)
        with self.assertRaises(ValueError):
            self.exercise("sha1", "intermediary", chain=True)
