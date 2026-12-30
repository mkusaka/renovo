from copy import deepcopy
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import ruby_oracle as oracle


class RubyOracle(unittest.TestCase):
    def setUp(self):
        self.samples = {"case": oracle.cases()["6-replace"]}
        self.case = self.samples["case"]
        self.literal = self.case["literal"]
        self.target = '"~> 4.0"'
        self.dep = {"manager": "bundler", "file": "Gemfile", "datasource": "rubygems",
                    "name": "demo", "current": "~> 3.11"}
        self.answers = {"case": {"depName": "demo", "datasource": "rubygems",
                                 "currentValue": self.literal, "next": self.target}}
        self.job = {"manager": "bundler", "workspace": ".",
                    "updates": [{"dep": self.dep, "next": "~> 4.0"}]}
        self.report = {"dependencies": 1, "warnings": [],
                       "groups": [{"name": "demo", "jobs": [self.job]}]}
        self.edited = {"Gemfile": self.case["source"].replace(self.literal, self.target)}

    def test_literal_edit_and_unchanged_are_separate(self):
        with patch.object(oracle, "invoke", side_effect=[[self.dep], self.report, self.edited]):
            summary = oracle.compare("renovo", self.samples, self.answers)
            self.assertEqual((summary["edits"], summary["unchanged"]), (1, 0))
        self.answers["case"]["next"] = self.literal
        self.report["groups"] = []
        with patch.object(oracle, "invoke", side_effect=[[self.dep], self.report]):
            summary = oracle.compare("renovo", self.samples, self.answers)
            self.assertEqual((summary["edits"], summary["unchanged"]), (0, 1))

    def test_fail_on_mismatch_at_each_stage(self):
        for issue in ("missing", "package", "operator", "warning", "update", "bytes"):
            with self.subTest(issue=issue):
                answers = deepcopy(self.answers)
                extracted, report, edited = deepcopy([self.dep, self.report, self.edited])
                if issue == "missing":
                    answers.clear()
                elif issue == "package":
                    answers["case"]["depName"] = "other"
                elif issue == "operator":
                    extracted["current"] = "3.11"
                elif issue == "warning":
                    report["warnings"] = ["incomplete"]
                elif issue == "update":
                    report["groups"][0]["jobs"][0]["updates"][0]["next"] = "~> 4.7"
                else:
                    edited["Gemfile"] = edited["Gemfile"].strip()
                with patch.object(oracle, "invoke", side_effect=[[extracted], report, edited]):
                    with self.assertRaises(ValueError):
                        oracle.compare("renovo", self.samples, answers)

    def test_compound_output_requires_explicit_refusal(self):
        self.case["rangeStrategy"] = "bump"
        self.answers["case"]["next"] = '"~> 4.7", ">= 4.7.3"'
        with patch.object(oracle, "invoke", side_effect=[[self.dep], None]) as call:
            summary = oracle.compare("renovo", self.samples, self.answers)
            self.assertEqual(summary["compound_refusals"], 1)
            self.assertEqual(summary["edits"], 0)
            self.assertTrue(call.call_args.kwargs["denied"])
        message = b"renovo: invalid or unsupported config\n"
        for code, stdout, stderr in [(0, b"", message), (1, b"data", message), (1, b"", b"other")]:
            proc = SimpleNamespace(returncode=code, stdout=stdout, stderr=stderr)
            with patch.object(oracle.subprocess, "run", return_value=proc):
                with self.assertRaises(ValueError):
                    oracle.invoke("renovo", b"{}", "plan", denied=True)

    def test_reference_requires_verified_checkout_before_node(self):
        with patch.object(oracle, "verify", side_effect=ValueError), \
                patch.object(oracle.subprocess, "run") as run:
            with self.assertRaises(ValueError):
                oracle.reference(Path("fixture"), self.samples)
            run.assert_not_called()

    def test_errors_redact_process_output(self):
        error = subprocess.CalledProcessError(2, "private", stderr=b"private")
        with patch.object(oracle.sys, "argv", ["ruby_oracle.py", "private"]), \
                patch.object(oracle, "reference", side_effect=error), \
                self.assertRaises(SystemExit) as err:
            oracle.main()
        self.assertEqual(str(err.exception), "Ruby reference verification failed")

    def test_bundler_graph_requires_canonical_pins_and_denial_of_excluded_releases(self):
        ok = SimpleNamespace(returncode=0, stdout=(
            b'{"schema":1,"direct":2,"specs":3,"edges":2,"platform_without_spec":0,"unversioned":0}'
        ), stderr=b"")
        denied = SimpleNamespace(returncode=1, stdout=b"",
                                 stderr=b"renovo: invalid or unsupported Bundler graph\n")
        responses = [ok, ok, denied, denied, denied]
        with patch.object(oracle.subprocess, "run", side_effect=responses) as run:
            self.assertEqual(oracle.graph_cases("renovo"), 5)
            for call in run.call_args_list:
                self.assertEqual(call.args[0], ["renovo", "verify-bundler-graph"])
                self.assertEqual(call.kwargs["env"], {})
        for index, changed in enumerate(responses):
            bad = responses.copy()
            bad[index] = ok if changed is denied else denied
            with patch.object(oracle.subprocess, "run", side_effect=bad):
                with self.assertRaises(ValueError):
                    oracle.graph_cases("renovo")
