import json
from pathlib import Path
import unittest
from unittest.mock import Mock

from candidate_jobs import audit, BUILDS, DISPATCH
from release_checks import REPO, REPO_ID


class CandidateJobs(unittest.TestCase):
    def setUp(self):
        self.revision = "d" * 64
        repo = dict(id=REPO_ID, full_name=REPO)
        self.run = dict(head_sha=self.revision, id=100, path=".github/workflows/candidate.yml",
                        workflow_id=472729722, head_branch="main", status="completed", conclusion="success",
                        event="workflow_dispatch", repository=repo, head_repository=repo, run_attempt=2)
        self.summary = json.dumps(dict(revision=self.revision, signing_run=dict(id=100, attempt=2),
                                       sha256=dict(x86_64="1"*64, aarch64="2"*64))).encode()
        self.rows = {
            name: dict(name=name, id=i, run_id=100, run_attempt=2, head_sha=self.revision,
                       status="completed", conclusion="success",
                       steps=[dict(name=label, number=j, status="completed", conclusion="success")
                              for j, label in enumerate(steps, 1)])
            for i, (name, steps) in enumerate(DISPATCH.items(), 1)
        }

    def review(self, *, changed=None):
        jobs = dict(total_count=len(self.rows), jobs=list(self.rows.values()))
        get = Mock(side_effect=[self.run, jobs, changed or self.run])
        return audit(self.revision, 100, summary=self.summary, get=get)

    def test_push_is_limited_to_builds(self):
        self.run["event"] = "push"
        for name, job in self.rows.items():
            if name in BUILDS:
                job["steps"][-1]["conclusion"] = "skipped"
            else:
                job["conclusion"] = "skipped"
        with self.assertRaises(ValueError):
            self.review()
        self.summary = None
        report = self.review()
        self.assertEqual(set(report["jobs"]), set(BUILDS))
        self.assertEqual(report["event"], "push")

    def test_complete_dispatch_and_verification_retry(self):
        self.assertEqual(len(self.review()["jobs"]), 8)
        self.run["run_attempt"] = 3
        self.rows["verify-pair"]["run_attempt"] = 3
        self.assertEqual(self.review()["attempt"], 3)
        self.rows["attest (aarch64)"]["run_attempt"] = 3
        with self.assertRaises(ValueError):
            self.review()

    def test_no_stale_or_unrelated_run(self):
        for field, value in dict(event="push", head_sha="e"*64, head_branch="other", id=101,
                                 workflow_id=1, run_attempt=3, status="in_progress",
                                 head_repository={}, path="other", conclusion="failure").items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.review(changed=dict(self.run, **{field: value}))

    def test_all_required_steps_must_execute(self):
        for name, row in self.rows.items():
            for step in row["steps"]:
                step["conclusion"] = "skipped"
                with self.subTest(name=name, step=step["name"]), self.assertRaises(ValueError):
                    self.review()
                step["conclusion"] = "success"

    def test_coherent_attempts(self):
        for name in ("verify (aarch64)", "verify-pair", "review"):
            self.rows[name]["run_attempt"] = 1
            with self.subTest(job=name), self.assertRaises(ValueError):
                self.review()
            self.rows[name]["run_attempt"] = 2
        self.summary = self.summary.replace(b"100", b"101")
        with self.assertRaises(ValueError):
            self.review()

    def test_step_labels_track_candidate_workflow(self):
        lines = (Path(__file__).resolve().parents[1] / ".github/workflows/candidate.yml").read_text().splitlines()
        for name, labels in DISPATCH.items():
            start = lines.index("  " + name.split()[0] + ":")
            required = []
            for line in lines[start + 1:]:
                if line.strip() and not line.startswith("    "):
                    break
                key = line.strip().removeprefix("- ")
                for prefix in ("name: ", "run: ", "uses: "):
                    if key.startswith(prefix):
                        label = ("" if prefix == "name: " else "Run ") + key[len(prefix):].split(" #")[0]
                        if label in labels:
                            required.append(label)
            self.assertEqual(tuple(required), labels)
