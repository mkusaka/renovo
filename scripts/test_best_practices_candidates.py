"""Real-manifest candidate construction and independent comparison controls."""
import json
import subprocess
import unittest
from unittest.mock import patch

import best_practices_oracle as oracle


class ActualCandidatePolicy(unittest.TestCase):
    def setUp(self):
        self.case = dict(
            project=oracle.PI,
            raw="{extends:['config:best-practices'],automerge:true}",
            manifest=json.dumps({
                "devDependencies": {"alias": "npm:synthetic-private@^1.2.3"},
                "peerDependencies": {"wildcard": "*"},
            }),
        )
        self.case["candidateProbes"] = oracle.candidate_probes(self.case["manifest"])
        self.rows = []
        for probe in self.case["candidateProbes"]:
            kind = {"1.2.4": "patch", "1.3.0": "minor", "2.0.0": "major"}[probe["target"]]
            age = probe["publication_age_seconds"]
            self.rows.append(dict(
                dep_type="devDependencies", update_type=kind, configured_range_strategy="pin",
                range_strategy="pin", effective_seconds=261000, has_timestamp=age is not None,
                age_pending=age is None or age < 261000, automerge=True,
                platform_automerge=True, automerge_type="pr"))
        self.facts = dict(candidate_policy=self.rows)

    def response(self, rows):
        return subprocess.CompletedProcess([], 0, json.dumps(dict(
            schema=1, full_config_supported=False, decisions=rows)).encode(), b"")

    @patch.object(oracle.subprocess, "run")
    def test_original_configuration_and_real_declaration_are_used(self, run):
        run.return_value = self.response(self.rows)
        self.assertEqual(oracle.compare_candidates("renovo", self.case, self.facts), 18)
        self.assertEqual(run.call_args.args[0], ["renovo", "inspect-best-practices-candidates"])
        self.assertEqual(run.call_args.kwargs["env"], {})
        request = json.loads(run.call_args.kwargs["input"])
        self.assertEqual(request, dict(schema=1, config=self.case["raw"], manifest=self.case["manifest"],
                                       candidates=self.case["candidateProbes"]))
        self.assertEqual({row["dep_name"] for row in request["candidates"]}, {"alias"})
        self.assertEqual({row["publication_age_seconds"] for row in request["candidates"]},
                         {None, -1, 260999, 261000, 606599, 606600})

    @patch.object(oracle.subprocess, "run")
    def test_omitted_and_changed_candidate_decisions_fail(self, run):
        for changed in (self.rows[:-1], self.rows[::-1],
                        [dict(self.rows[0], age_pending=False), *self.rows[1:]],
                        [dict(self.rows[0], automerge_type="branch"), *self.rows[1:]]):
            run.return_value = self.response(changed)
            with self.assertRaises(ValueError):
                oracle.compare_candidates("renovo", self.case, self.facts)
        incomplete = dict(self.case, candidateProbes=self.case["candidateProbes"][:-1])
        run.reset_mock()
        with self.assertRaises(ValueError):
            oracle.compare_candidates("renovo", incomplete, self.facts)
        run.assert_not_called()

    @patch.object(oracle.subprocess, "run")
    def test_group_comparison_uses_one_exact_observation_per_candidate_kind(self, run):
        facts = dict(candidate_groups=[
            {"group_name": "tools", "group_slug": "tools"},
            {"group_name": "tools", "group_slug": "tools"},
            {"group_name": None, "group_slug": None},
        ])
        expected = dict(schema=1, full_config_supported=False, group_rules=536, checked=3, mismatches=[])
        run.return_value = subprocess.CompletedProcess([], 0, json.dumps(expected).encode(), b"")
        self.assertEqual(oracle.compare_candidate_groups("renovo",self.case,facts,"pinned-catalog"),3)
        call=run.call_args
        self.assertEqual(call.args[0], ["renovo","inspect-best-practices-candidate-groups"])
        self.assertEqual(call.kwargs["env"], {})
        request=json.loads(call.kwargs["input"])
        self.assertEqual(request["catalog"],"pinned-catalog")
        self.assertEqual(request["config"],self.case["raw"])
        self.assertEqual(request["manifest"],self.case["manifest"])
        self.assertEqual([row["target"] for row in request["candidates"]], ["1.2.4","1.3.0","2.0.0"])
        self.assertTrue(all(row["source_url"] is None for row in request["candidates"]))
        self.assertEqual([row["expected_group_slug"] for row in request["candidates"]],["tools","tools",None])
        for changed in (dict(expected,mismatches=[1]),dict(expected,group_rules=535),
                        dict(expected,checked=2),dict(expected,full_config_supported=True)):
            run.return_value=subprocess.CompletedProcess([],0,json.dumps(changed).encode(),b"")
            with self.assertRaises(ValueError):
                oracle.compare_candidate_groups("renovo",self.case,facts,"catalog")
