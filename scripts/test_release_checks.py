import unittest

from release_checks import check, REPO


class ReleaseChecks(unittest.TestCase):
    def setUp(self):
        self.sha = "d" * 64
        self.main = dict(ref="refs/heads/main", object=dict(type="commit", sha=self.sha))
        self.row = dict(head_sha=self.sha, head_branch="main", repository=dict(full_name=REPO),
                        run_number=2, event="push", status="completed", conclusion="success", id=900)
        self.count = 2

    def fetch(self, path):
        if path == "/git/ref/heads/main":
            return self.main
        self.assertIn("head_sha=" + self.sha, path)
        name = path.split("/")[3]
        prefix = ".github/workflows/" + name
        rows = [dict(self.row, path=prefix), dict(self.row, path=prefix, run_number=1, id=899)]
        if name == "reference.yml":
            rows[0].update(self.changes)
            return dict(total_count=self.count, workflow_runs=rows)
        self.assertEqual(name, "ci.yml")
        return dict(total_count=2, workflow_runs=rows)

    def test_both_runs_and_final_ref(self):
        self.changes = dict(id=901)
        self.assertEqual(check(self.sha, self.fetch)["runs"], {"ci.yml": 900, "reference.yml": 901})
        self.main["object"]["sha"] = "a" * 64
        with self.assertRaises(ValueError):
            check(self.sha, self.fetch)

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
