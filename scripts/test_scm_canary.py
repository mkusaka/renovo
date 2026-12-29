import json
import unittest
from unittest.mock import patch
from scm_canary import check


class RemoteRead(unittest.TestCase):
    def setUp(self):
        self.env = dict(GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/main",
                        GITHUB_REPOSITORY="mkusaka/renovo", GITHUB_REPOSITORY_ID="10",
                        GITHUB_REPOSITORY_OWNER_ID="11", GITHUB_ACTOR_ID="12",
                        GITHUB_SHA="a"*40, SCM_READ_TOKEN="synthetic")

    @patch("scm_canary.subprocess.run")
    def test_scoped(self, run):
        run.return_value.stdout = json.dumps([dict(group="read-only", number=None,
                                                   expected_head=None, action="hold_incomplete")])
        check("renovo", {**self.env, "GITHUB_SHA": "b"*64})
        self.assertEqual(json.loads(run.call_args.kwargs["input"])["base_sha"], "b"*64)
        check("renovo", self.env)
        self.assertEqual(run.call_args.args, (["renovo", "github-scm"],))
        self.assertEqual(run.call_args.kwargs["env"], {})
        self.assertNotIn("SCM_READ_TOKEN", self.env)
        payload = json.loads(run.call_args.kwargs["input"])
        self.assertFalse(payload["complete"])
        self.assertEqual(payload["records"], [])
        self.assertEqual(payload["bearer"], "synthetic")

    @patch("scm_canary.subprocess.run")
    def test_reject(self, run):
        for key in ("GITHUB_REPOSITORY", "GITHUB_REF", "GITHUB_EVENT_NAME", "GITHUB_SHA"):
            with self.assertRaises(ValueError):
                check("renovo", {**self.env, key: "unapproved"})
        run.assert_not_called()
        run.return_value.stdout = b'[]'
        with self.assertRaises(ValueError):
            check("renovo", {**self.env, "GITHUB_SHA": "b"*64})
        self.assertEqual(json.loads(run.call_args.kwargs["input"])["base_sha"], "b"*64)
