import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from release_checks import check, query, REPO, REQUIRED, REQUIRED_STEPS


class ReleaseChecks(unittest.TestCase):
    def setUp(self):
        self.sha = "d" * 64
        self.main = dict(ref="refs/heads/main", object=dict(type="commit", sha=self.sha))
        self.row = dict(head_sha=self.sha, head_branch="main", repository=dict(full_name=REPO, id=1516288288),
                        head_repository=dict(full_name=REPO, id=1516288288),
                        run_number=2, run_attempt=1, event="push", status="completed", conclusion="success", id=900)
        self.count = 2
        self.changes = {}
        self.older = {}
        self.jobs = {}
        for run, names in [(900, ("test", "scm-observation")),
                           (901, ("verify", "compare", "coverage", "fuzz", "upstream"))]:
            rows = [dict(id=run*10+i, name=n, run_id=run, run_attempt=1, head_sha=self.sha, status="completed",
                         steps=[dict(name=label, number=j, status="completed", conclusion="success")
                                for j, label in enumerate(REQUIRED_STEPS.get(n, ()), 1)],
                         conclusion="skipped" if n=="upstream" else "success")
                    for i, n in enumerate(names)]
            self.jobs[run] = dict(total_count=len(rows), jobs=rows)

    def test_required_labels_track_checked_in_workflows(self):
        # Catch accidental display-name drift before the next signing review.
        workflows = Path(__file__).resolve().parents[1] / ".github" / "workflows"
        self.assertEqual(set(REQUIRED_STEPS), {job for names in REQUIRED.values() for job in names})
        for workflow, jobs in REQUIRED.items():
            lines = (workflows / workflow).read_text(encoding="utf-8").splitlines()
            for job in jobs:
                labels = []
                for line in lines[lines.index(f"  {job}:") + 1:]:
                    if line.strip() and not line.startswith("    "):
                        break
                    if line.startswith("      - name: "):
                        labels.append(line.removeprefix("      - name: "))
                    elif line.startswith("      - run: "):
                        labels.append("Run " + line.removeprefix("      - run: "))
                self.assertEqual(tuple(label for label in labels if label in REQUIRED_STEPS[job]),
                                 REQUIRED_STEPS[job])
                for step in REQUIRED_STEPS[job]:
                    with self.subTest(workflow=workflow, job=job, label=step):
                        self.assertEqual(labels.count(step), 1)

    def test_review_inventory_and_isolation_receipt_match_the_checked_in_commands(self):
        root = Path(__file__).resolve().parents[1]
        count = sum(map(len, REQUIRED_STEPS.values()))
        self.assertIn(f"checks {count} named steps", (root / "docs/release.md").read_text())
        labels = [name for name in REQUIRED_STEPS["test"] if "loopback TLS brokers" in name]
        label, = labels
        workflow = (root / ".github/workflows/ci.yml").read_text()
        step = workflow.split(f"      - name: {label}\n", 1)[1].split("\n      - ", 1)[0]
        self.assertEqual([line.strip() for line in step.splitlines() if line.strip()], [
            "run: |",
            "RENOVO_PAIRED_IMAGE=$(bash scripts/paired_oci.sh target/release/renovo)",
            "export RENOVO_PAIRED_IMAGE",
            "cargo test --locked --test paired_oci -- --ignored",
            "python3 -IB scripts/paired_split.py",
            "RENOVO_TLS_IMAGE=$(bash scripts/paired_oci.sh target/release/renovo --tls-broker)",
            "export RENOVO_TLS_IMAGE",
            "python3 -IB scripts/paired_split.py --tls-broker",
        ])

    def test_green_jobs_cannot_substitute_for_missing_or_skipped_steps(self):
        for group in self.jobs.values():
            for job in group["jobs"]:
                original = job["steps"]
                for i, step in enumerate(original):
                    rest = original[:i] + original[i + 1:]
                    for replacement in (None, rest, rest + [dict(step, conclusion="skipped")],
                                        rest + [dict(step, status="queued")], rest + [dict(step, number=True)],
                                        original + [dict(step, number=99)], original + [dict(step, name="other")]):
                        job["steps"] = replacement
                        with self.assertRaises(ValueError):
                            check(self.sha, self.fetch)
                    job["steps"] = original

    def test_review_uses_step_numbers_even_if_the_api_reorders_rows(self):
        steps = self.jobs[900]["jobs"][0]["steps"]
        steps.reverse()
        check(self.sha, self.fetch)
        build = next(step for step in steps if step["name"] == "Build a path-remapped preview")
        scale = next(step for step in steps if step["name"] == "Run python3 -B scripts/scale_gate.py")
        build["number"], scale["number"] = scale["number"], build["number"]
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)

    def fetch(self, path):
        if path == "/git/ref/heads/main":
            return self.main
        for run, result in self.jobs.items():
            if path == f"/actions/runs/{run}/jobs?filter=latest&per_page=100":
                return result
        self.assertIn("head_sha=" + self.sha, path)
        name = path.split("/")[3]
        prefix = ".github/workflows/" + name
        rows = [dict(self.row, path=prefix), dict(self.row, path=prefix, run_number=1, id=899)]
        for row in rows:
            row["workflow_id"] = {"ci.yml": 472677535, "reference.yml": 472745028}[name]
        if name == "reference.yml":
            rows[0]["id"] = 901
            rows[0].update(self.changes)
            rows[1]["id"] = 898
            rows[1].update(self.older)
            return dict(total_count=self.count, workflow_runs=rows)
        self.assertEqual(name, "ci.yml")
        return dict(total_count=2, workflow_runs=rows)

    def test_rerun_or_replacement_during_collection_rejects_stale_results(self):
        for change in (dict(run_attempt=2), dict(id=902), dict(status="queued"),
                       dict(run_number=3), dict(conclusion="cancelled")):
            def moving(path):
                response = self.fetch(path)
                if "/runs/901/jobs" in path:
                    self.changes = change
                return response

            self.changes = {}
            with self.subTest(change=change), self.assertRaises(ValueError):
                check(self.sha, moving)

    def test_previous_attempt_only_cannot_confirm_a_green_rerun(self):
        self.changes = dict(run_attempt=2)
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)
        # Even a fresh optional job does not refresh any required result.
        optional = self.jobs[901]["jobs"][-1]
        self.assertEqual(optional["name"], "upstream")
        optional["run_attempt"] = 2
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)
        for job in self.jobs[901]["jobs"]:
            job["run_attempt"] = 2
        result = check(self.sha, self.fetch)
        self.assertEqual(set(result["job_attempts"]["reference.yml"].values()), {2})

    def test_attempt_identity_and_partial_retries(self):
        self.changes = dict(run_attempt=2)
        job = self.jobs[901]["jobs"][0]
        job["run_attempt"] = 2
        result = check(self.sha, self.fetch)
        self.assertEqual(result["runs"]["reference.yml"], 901)
        self.assertEqual(result["run_attempts"], {"ci.yml": 1, "reference.yml": 2})
        self.assertEqual(result["job_attempts"]["reference.yml"],
                         {"verify": 2, "compare": 1, "coverage": 1, "fuzz": 1})
        self.assertEqual(set(result["jobs"]), set(result["job_attempts"]))
        for value in (None, 0, -1, True, 1.0, "1", 3):
            job["run_attempt"] = value
            with self.assertRaises(ValueError):
                check(self.sha, self.fetch)
        job["run_attempt"] = 1
        for value in (None, 0, -1, True, 1.0, "1"):
            self.changes = dict(run_attempt=value)
            with self.assertRaises(ValueError):
                check(self.sha, self.fetch)

    def test_both_runs_and_final_ref(self):
        self.assertEqual(check(self.sha, self.fetch)["runs"], {"ci.yml": 900, "reference.yml": 901})
        self.main["object"]["sha"] = "a" * 64
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)

    def test_job_receipts_exclude_schedule_only_job(self):
        jobs = check(self.sha, self.fetch)["jobs"]
        self.assertEqual(jobs["ci.yml"], {"test": 9000, "scm-observation": 9001})
        self.assertEqual(jobs["reference.yml"], {"verify": 9010, "compare": 9011,
                                                  "coverage": 9012, "fuzz": 9013})

    def test_job_ids_and_revisions_are_bound_across_workflows(self):
        row = self.jobs[901]["jobs"][0]
        for revision in [None, "c" * 64, self.sha.upper()]:
            row["head_sha"] = revision
            with self.subTest(revision=revision), self.assertRaises(ValueError):
                check(self.sha, self.fetch)
        row["head_sha"] = self.sha
        row["id"] = self.jobs[900]["jobs"][0]["id"]
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)

    def test_workflow_success_cannot_replace_required_job_evidence(self):
        for run, result in self.jobs.items():
            row = result["jobs"][1]
            for change in (dict(id=True), dict(id=result["jobs"][0]["id"]), dict(run_id=7),
                           dict(status="pending"), dict(name=None), dict(name="other"),
                           dict(name=result["jobs"][0]["name"]), dict(conclusion="failure"),
                           dict(conclusion="skipped")):
                result["jobs"][1] = dict(row, **change)
                with self.subTest(run=run, change=change), self.assertRaises(ValueError):
                    check(self.sha, self.fetch)
            result["jobs"][1] = row
            result["total_count"] += 1
            with self.assertRaises(ValueError):
                check(self.sha, self.fetch)
            result["total_count"] -= 1

    def test_no_fallback_to_older_success(self):
        for item in [dict(conclusion="failure"), dict(status="queued"), dict(head_sha="a"*64),
                     dict(repository=dict(full_name="example/fork")), dict(event="pull_request"),
                     dict(head_branch="other"), dict(run_number=1), dict(path="unrelated")]:
            self.changes = item
            with self.assertRaises(ValueError):
                check(self.sha, self.fetch)
        self.changes = {}
        self.count = 101
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)

    def test_short_revision_and_failed_older_run_are_allowed(self):
        self.sha = "1a" * 20
        self.main["object"]["sha"] = self.row["head_sha"] = self.sha
        for page in self.jobs.values():
            for row in page["jobs"]:
                row["head_sha"] = self.sha
        self.older = dict(conclusion="failure")
        self.assertEqual(check(self.sha, self.fetch)["runs"], {"ci.yml": 900, "reference.yml": 901})

    def test_invalid_revisions_do_not_query_github(self):
        for revision in (None, 1, "", "0" * 40, "0" * 64, "a" * 41, "F" * 64, self.sha + "\n"):
            with self.subTest(revision=revision), self.assertRaises(ValueError):
                check(revision, lambda _: self.fail("unexpected query"))

    def test_rejects_coercible_counts_and_malformed_collections(self):
        row = self.fetch("/actions/workflows/ci.yml/runs?head_sha=" + self.sha)["workflow_runs"][0]
        for result in (None, [], {}, dict(total_count=0, workflow_runs=[]),
                       dict(total_count=1, workflow_runs=[None]), dict(total_count=1, workflow_runs={}),
                       dict(total_count=True, workflow_runs=[row]), dict(total_count=1.0, workflow_runs=[row])):
            with self.subTest(result=result):
                fetch = Mock(return_value=result)
                with self.assertRaises(ValueError):
                    check(self.sha, fetch)
                fetch.assert_called_once()

    def test_unique_run_ids_across_and_within_workflows(self):
        for identity in (None, 0, -1, True, 1.0, "1", 900, 899, 898):
            self.changes = dict(id=identity)
            with self.subTest(identity=identity), self.assertRaises(ValueError):
                check(self.sha, self.fetch)

    def test_old_rows_also_require_valid_identity(self):
        for change in (dict(id=False), dict(id=901), dict(run_number=True),
                       dict(run_number=1.0), dict(repository=None), dict(repository={})):
            self.older = change
            with self.subTest(change=change), self.assertRaises(ValueError):
                check(self.sha, self.fetch)

    def test_recreated_workflow_or_repository_cannot_inherit_signing_authority(self):
        for key in ("repository", "head_repository"):
            for identity in (None, {}, dict(full_name=REPO, id=7), dict(full_name=REPO, id=1516288288.0),
                             dict(full_name="other/renovo", id=1516288288)):
                self.changes = {key: identity}
                with self.subTest(key=key, identity=identity), self.assertRaises(ValueError):
                    check(self.sha, self.fetch)
        for workflow in (None, 472677535, 472745028.0, "472745028"):
            self.changes = dict(workflow_id=workflow)
            with self.subTest(workflow=workflow), self.assertRaises(ValueError):
                check(self.sha, self.fetch)

    def test_ref_requires_a_commit_object(self):
        for response in (None, [], {}, dict(ref="refs/heads/main", object=None),
                         dict(ref="refs/heads/main", object=dict(type="tag", sha=self.sha))):
            self.main = response
            with self.subTest(response=response), self.assertRaises(ValueError):
                check(self.sha, self.fetch)

    @patch("release_checks.subprocess.run")
    def test_ambiguous_or_invalid_json_is_not_evidence(self, run):
        for raw in (b'{"total_count":2,"total_count":1}', b'{"object":{"sha":"a","sha":"b"}}',
                    b'{"id":NaN}', b'{"id":Infinity}', b'{"id":-Infinity}', b'{}{}', b'\xff'):
            run.return_value.stdout = raw
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                query("/git/ref/heads/main")
