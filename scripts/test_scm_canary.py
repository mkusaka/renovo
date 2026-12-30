import json
import subprocess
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
            return SimpleNamespace(stderr=b"", stdout=json.dumps([dict(group="read-only", number=None,
                expected_head=None, action=action)]))
        for sha in ["b" * 64, "a" * 40]:
            run.reset_mock()
            denied = SimpleNamespace(returncode=1, stdout=b"",
                                     stderr=b"renovo: GitHub snapshot is stale or incomplete\n")
            run.side_effect = [report("hold_incomplete"), report("create"), report("hold_incomplete"),
                               denied, denied, denied]
            env = {**self.env, "GITHUB_SHA": sha}
            check("renovo", env)
            self.assertNotIn("SCM_READ_TOKEN", env)
            self.assertEqual(run.call_count, 6)
            payloads = []
            for call in run.call_args_list:
                self.assertEqual(call.args, (["renovo", "github-scm"],))
                self.assertEqual(call.kwargs["env"], {})
                payload = json.loads(call.kwargs["input"])
                self.assertEqual(len(payload["base_sha"]), len(sha))
                self.assertEqual(payload["bearer"], "synthetic")
                payloads.append(payload)
            self.assertEqual(payloads[0]["base_sha"], sha)
            self.assertEqual(payloads[1]["records"], [])
            probe = dict(number=(1 << 64) - 1, group=payloads[1]["desired"][0],
                         branch="renovo/read-only/" + sha, head=sha)
            self.assertEqual(payloads[2], {**payloads[1], "records": [probe]})
            for item, key in zip(payloads[3:], ("repository_id", "owner_id", "base_sha"), strict=True):
                self.assertEqual({k for k in item if item[k] != payloads[1][k]}, {key})
            self.assertEqual([p.pop("complete") for p in payloads[:2]], [False, True])
            self.assertEqual(payloads[0], payloads[1])
        for change in [dict(returncode=0), dict(stdout=b"[]"), dict(stderr=b"transport failure")]:
            bad = SimpleNamespace(**{**vars(denied), **change})
            run.side_effect = [report("hold_incomplete"), report("create"), report("hold_incomplete"), bad]
            with self.assertRaises(ValueError):
                check("renovo", dict(self.env))
        run.side_effect = [report("hold_incomplete")] * 2
        with self.assertRaises(ValueError):
            check("renovo", self.env)

    @patch("scm_canary.subprocess.run")
    def test_missing_record_requires_explicit_absence_and_hold(self, run):
        hold = dict(group="read-only", number=None, expected_head=None, action="hold_incomplete")
        for change in (dict(action="create"), dict(action="hold_foreign"),
                       dict(number=(1 << 64) - 1), dict(expected_head="a" * 40)):
            run.reset_mock()
            run.side_effect = [
                SimpleNamespace(stderr=b"", stdout=json.dumps([row]))
                for row in (hold, {**hold, "action": "create"}, {**hold, **change})
            ]
            with self.assertRaises(ValueError):
                check("renovo", dict(self.env))
            self.assertEqual(run.call_count, 3)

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

    @patch("scm_canary.subprocess.run")
    def test_preflight_consumes_token_on_all_rejections(self, run):
        for key, invalid in (
            ("GITHUB_REF", ("refs/heads/other",)),
            ("GITHUB_SHA", ("0" * 40, "0" * 64)),
            ("GITHUB_ACTOR_ID", ("0", "+1", "01", " 1", str(2 ** 64))),
            ("GITHUB_REPOSITORY_ID", ("0", str(2 ** 64 - 1))),
            ("GITHUB_REPOSITORY_OWNER_ID", ("-1", str(2 ** 64 - 1))),
            ("SCM_READ_TOKEN", ("", "a" * 4097, "header\n", "value key")),
        ):
            for value in invalid:
                env = {**self.env, key: value}
                with self.assertRaises(ValueError):
                    check("renovo", env)
                self.assertNotIn("SCM_READ_TOKEN", env)
        missing = dict(self.env)
        del missing["GITHUB_SHA"]
        with self.assertRaises(KeyError):
            check("renovo", missing)
        self.assertNotIn("SCM_READ_TOKEN", missing)
        run.assert_not_called()

    @patch("scm_canary.subprocess.run")
    def test_pipe_failure_does_not_trigger_a_second_invocation(self, run):
        for error in (BrokenPipeError(), subprocess.TimeoutExpired("renovo", 120),
                      subprocess.CalledProcessError(1, "renovo")):
            run.reset_mock()
            run.side_effect = error
            env = dict(self.env)
            with self.assertRaises(type(error)):
                check("renovo", env)
            self.assertNotIn("SCM_READ_TOKEN", env)
            run.assert_called_once()
            self.assertEqual(run.call_args.kwargs["env"], {})
            self.assertEqual(run.call_args.args, (["renovo", "github-scm"],))
