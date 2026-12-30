import json
import unittest
from types import SimpleNamespace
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
        def report(action):
            return SimpleNamespace(stdout=json.dumps([dict(group="read-only", number=None,
                expected_head=None, action=action)]))
        for sha in ["b" * 64, "a" * 40]:
            run.reset_mock()
            run.side_effect = [report("hold_incomplete"), report("create")]
            env = {**self.env, "GITHUB_SHA": sha}
            check("renovo", env)
            self.assertNotIn("SCM_READ_TOKEN", env)
            self.assertEqual(run.call_count, 2)
            payloads = []
            for call in run.call_args_list:
                self.assertEqual(call.args, (["renovo", "github-scm"],))
                self.assertEqual(call.kwargs["env"], {})
                payload = json.loads(call.kwargs["input"])
                self.assertEqual(payload["base_sha"], sha)
                self.assertEqual(payload["records"], [])
                self.assertEqual(payload["bearer"], "synthetic")
                payloads.append(payload)
            self.assertEqual([p.pop("complete") for p in payloads], [False, True])
            self.assertEqual(payloads[0], payloads[1])
        run.side_effect = [report("hold_incomplete")] * 2
        with self.assertRaises(ValueError):
            check("renovo", self.env)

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
