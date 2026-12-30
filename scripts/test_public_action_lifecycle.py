"""Offline provenance and negative controls for the historical Actions PR projection."""
from copy import deepcopy
import json
import subprocess
import unittest
from unittest.mock import patch

import public_action_lifecycle as history
import public_action_scm as scm


class ActionLifecycle(unittest.TestCase):
    def setUp(self):
        cases = history.load((history.FIXTURES / "public-actions-history.json").read_bytes())
        self.cases = {k: row for k, row in cases.items() if k.startswith("ghactivity-")}
        self.assertEqual(set(self.cases), {"ghactivity-pr477", "ghactivity-pr487"})

    def test_trending_tags_have_no_historical_runs_to_support_a_pass(self):
        cases = history.load((history.FIXTURES / "public-actions-history.json").read_bytes())
        self.assertEqual(set(history.TAGS), {"trending-pr374", "trending-pr379"})
        for key, change in history.TAGS.items():
            case = cases[key]
            source = history.evidence(key, case)
            controls = list(history.tag_controls(key, case, change))
            self.assertEqual([status for _, status in controls], [
                "hold_changed", "hold_pull_request", "hold_checks",
                "hold_checks", "hold_approval", "hold_incomplete",
            ])
            first = controls[0][0]["observed"]
            for phase in ("before", "after"):
                self.assertEqual(first[phase], source["pull"])
            self.assertEqual(first["review_pages"], [[]])
            for request, _ in controls:
                self.assertEqual(request["observed"]["runs"], {"total_count": 0, "check_runs": []})
                self.assertEqual(request["observed"]["after"]["id"], source["pull"]["id"])
                self.assertNotIn("bearer", request)
                update, = request["expected"]["group"]["updates"]
                self.assertEqual((update["dep"]["name"], update["dep"]["current"], update["next"]), change)
                self.assertEqual(update["dep"]["file"], case["path"])
            approved = controls[3][0]["observed"]["review_pages"][0][0]
            self.assertEqual(approved["commit_id"], source["pull"]["head"]["sha"])
            self.assertIsNone(controls[4][0]["approval"])
            self.assertFalse(controls[5][0]["observed"]["complete"])
            for wrong in ((change[0], change[1], "v99"), history.TAGS[
                    "trending-pr379" if key == "trending-pr374" else "trending-pr374"]):
                with self.assertRaises(ValueError):
                    list(history.tag_controls(key, case, wrong))

    def test_real_checks_stay_head_bound_and_do_not_replace_approval(self):
        heads, runs = set(), set()
        for key, case in self.cases.items():
            data = history.evidence(key, case)
            original = deepcopy(data)
            heads.add(data["pull"]["head"]["sha"])
            runs.update(row["id"] for row in data["runs"]["check_runs"])
            controls = list(history.controls(data, case["path"], "a" * 40, "c" * 40))
            self.assertEqual([status for _, status in controls], [
                "hold_changed", "hold_pull_request", "hold_reviews", "checks_passed",
                "hold_checks", "hold_checks", "hold_checks", "hold_checks", "hold_approval", "hold_incomplete",
            ])
            first = controls[0][0]["observed"]
            self.assertEqual(first["before"], data["pull"])
            self.assertEqual(first["after"], data["pull"])
            self.assertEqual(first["runs"], data["runs"])
            self.assertEqual(first["review_pages"], [[]])
            self.assertEqual(controls[2][0]["observed"]["review_pages"], [[]])
            self.assertEqual(controls[3][0]["observed"]["runs"], data["runs"])
            review = controls[3][0]["observed"]["review_pages"][0][0]
            self.assertEqual(review["user"]["type"], "User")
            missing = controls[7][0]["observed"]["runs"]
            self.assertEqual(missing["total_count"], len(missing["check_runs"]))
            self.assertEqual(missing["total_count"], len(history.REQUIRED) - 1)
            stale = controls[8][0]["approval"]["scope"]["group"]["updates"]
            self.assertEqual(len({update["next"] for update in stale}), 1)
            self.assertNotIn(stale[0]["next"], ("a" * 40, "c" * 40))
            self.assertEqual(data, original)
            for request, _ in controls:
                self.assertNotIn("bearer", request)
                updates = request["expected"]["group"]["updates"]
                self.assertEqual([row["dep"]["file"] for row in updates], [case["path"]] * 2)
                self.assertEqual([row["next"] for row in updates], ["c" * 40] * 2)
        self.assertEqual((len(heads), len(runs)), (2, 14))

    def test_scope_and_fixture_drift_prevent_dispatch(self):
        key, case = next(iter(self.cases.items()))
        with patch.object(history, "check") as run:
            with self.assertRaises(ValueError):
                history.replay("unused", key, dict(case, merge="c" * 40), "a" * 40, "b" * 40)
            with patch.object(history, "DIGEST", "0" * 64), self.assertRaises(ValueError):
                history.replay("unused", key, case, "a" * 40, "b" * 40)
            run.assert_not_called()

    def test_replay_requires_exact_head_bound_cli_report(self):
        for key, case in self.cases.items():
            data = history.evidence(key, case)
            snapshot, status = next(history.controls(data, case["path"], "a" * 40, "b" * 40))
            pull = data["pull"]
            expected = dict(repository_id=pull["base"]["repo"]["id"], number=pull["number"],
                            expected_base=pull["base"]["sha"], expected_head=pull["head"]["sha"],
                            status="hold_changed")
            argv = ["renovo", "github-lifecycle"]
            with patch("public_lifecycle.subprocess.run") as cli:
                cli.return_value = subprocess.CompletedProcess(argv, 0, json.dumps(expected).encode(), b"")
                history.check("renovo", snapshot, status)
                cli.assert_called_once_with(argv, env={}, timeout=10, check=True,
                                            input=json.dumps(snapshot).encode(), capture_output=True)
                for changes in ({"status": "checks_passed"}, {"expected_head": "f" * 40},
                                {"number": 1}, {"unexpected": True}):
                    cli.return_value.stdout = json.dumps(dict(expected, **changes)).encode()
                    with self.assertRaises(ValueError):
                        history.check("renovo", snapshot, status)
                cli.return_value.stdout = json.dumps(expected).encode()
                cli.return_value.stderr = b"private diagnostic"
                with self.assertRaises(ValueError):
                    history.check("renovo", snapshot, status)

    def test_replay_dispatches_every_control(self):
        with patch.object(history, "check") as run:
            for key, case in self.cases.items():
                self.assertEqual(history.replay("unused", key, case, "a" * 40, "b" * 40), 10)
            self.assertEqual(run.call_count, 20)

    def test_historical_scm_identity_requires_a_matching_branch(self):
        for key, case in self.cases.items():
            data = history.evidence(key, case)
            original = deepcopy(data)
            request, _ = next(history.controls(data, case["path"], "a" * 40, "c" * 40))
            scope = request["expected"]
            rows = list(scm.cases(data, scope))
            self.assertEqual([action for _, action in rows[:12]], [
                scm.BAD, "hold_foreign", "unchanged", "hold_foreign", "hold_foreign",
                scm.IDENTITY, scm.IDENTITY, scm.IDENTITY, "hold_manual", "hold_incomplete",
                "hold_incomplete", scm.BAD,
            ])
            self.assertEqual(data, original)
            self.assertEqual(rows[0][0]["pages"][0][0]["state"], "closed")
            self.assertEqual(rows[1][0]["pages"][0][0]["head"]["ref"], data["pull"]["head"]["ref"])
            self.assertEqual(rows[2][0]["pages"][0][0]["head"]["ref"], scope["branch"])
            for sample, _ in rows:
                self.assertNotIn("bearer", sample)
                self.assertEqual(sample["repository_id"], scope["repository_id"])
            for sample, _ in rows[:12]:
                self.assertEqual(sample["desired"], [scope["group"]])
            with self.assertRaises(ValueError):
                list(scm.cases(data, dict(scope, repository_id=1)))

    def test_recovery_and_retirement_require_current_scope_and_ownership(self):
        for key, case in self.cases.items():
            data = history.evidence(key, case)
            request, _ = next(history.controls(data, case["path"], "a" * 40, "c" * 40))
            scope = request["expected"]
            rows = list(scm.cases(data, scope))[12:]
            samples, decisions = zip(*rows)
            self.assertEqual([d["action"] for d in decisions], [
                "hold_incomplete", "hold_incomplete", "create", "unchanged", "hold_incomplete",
                "hold_incomplete", "hold_foreign", "hold_manual", "close",
            ])
            self.assertEqual([(bool(s["records"]), bool(s["pages"][0])) for s in samples[:3]],
                             [(False, True), (True, False), (False, False)])
            for decision in decisions[:3]:
                self.assertIsNone(decision["number"])
                self.assertIsNone(decision["expected_head"])
            for sample, decision in rows[3:]:
                self.assertEqual(decision["number"], scope["number"])
                self.assertEqual(decision["expected_head"], sample["pages"][0][0]["head"]["sha"])
                self.assertEqual(sample["records"][0]["head"], scope["head"])
            self.assertEqual(samples[3]["desired"][0]["updates"], scope["group"]["updates"][::-1])
            self.assertEqual(len(samples[4]["desired"][0]["updates"]), 1)
            self.assertFalse(samples[4]["complete"])
            self.assertEqual(samples[5], dict(samples[-1], complete=False))
            self.assertNotEqual(decisions[-2]["expected_head"], scope["head"])
            self.assertTrue(all(s["desired"] == [] for s in samples[5:]))

    def test_historical_scm_rejects_partial_denials(self):
        key, case = next(iter(self.cases.items()))
        for code, out, err in [(0, b"", scm.BAD), (1, b"[]", scm.BAD), (1, b"", b"transport failure")]:
            result = subprocess.CompletedProcess([], code, out, err)
            with patch.object(scm.subprocess, "run", return_value=result) as run, self.assertRaises(ValueError):
                scm.replay("renovo", key, case, "a" * 40, "c" * 40)
            run.assert_called_once()
            self.assertEqual(run.call_args.args[0], ["renovo", "scm"])
            self.assertEqual(run.call_args.kwargs["env"], {})
