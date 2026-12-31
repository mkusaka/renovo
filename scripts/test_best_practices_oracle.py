"""Reject drift in scalar types, inherited effects and age calculations."""
import contextlib
import io
import json
import subprocess
import unittest
from unittest.mock import patch

import best_practices_oracle as oracle

from best_practices_oracle import ESLINT, PI, check_effects, check_npm_checks, check_ranges, equal, group_decisions


class BestPractices(unittest.TestCase):
    def setUp(self):
        decisions = []
        ages = []
        for i in range(20):
            actions = 10 <= i < 15
            age = 604800 if actions else 259200
            ages.append(dict(age_seconds=age, buffer_seconds=1800, effective_seconds=age + 1800,
                             age_source="repository" if actions else "npm_preset",
                             buffer_source="default"))
            decisions.append([actions, True, True, i % 5 in (1, 2), False, True, age + 1800])
        self.facts = dict(resolved_rules=793, resolved_managers=4, groups=1,
                          decisions=decisions, ages=ages)

    def test_child_failures_are_nonzero_and_never_expose_diagnostics(self):
        argv = ["oracle", "private-input", "--binary", __file__, "--public", "private-corpus"]
        command = ["node", "private-probe"]
        for error, code in (
            (subprocess.TimeoutExpired(command, 5, output=b"private-data", stderr=b"private-log"), 124),
            (subprocess.CalledProcessError(-9, command, output=b"private-data", stderr=b"private-log"), 137),
            (subprocess.CalledProcessError(-15, command), 143),
            (subprocess.CalledProcessError(2, command), 1),
            (subprocess.CalledProcessError(-128, command), 1),
            (ValueError("private-comparison-text"), 1),
        ):
            out, err = io.StringIO(), io.StringIO()
            with self.subTest(code=code), patch.object(oracle.sys, "argv", argv), \
                    contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                    patch.object(oracle, "run", side_effect=error) as run:
                self.assertEqual(oracle.main(), code)
            run.assert_called_once()
            self.assertEqual(out.getvalue(), "")
            self.assertEqual(err.getvalue(), "best practices comparison failed or unavailable\n")

    def test_shape_and_types(self):
        check_effects(ESLINT, self.facts)
        for actual in (0, 0.0, None, [], "false"):
            with self.subTest(actual=actual), self.assertRaises(ValueError):
                equal({"supported": actual}, {"supported": False})

    def test_missing_timestamp_policy_and_manager_sync(self):
        checks = [
            dict(update_type=kind, effective_seconds=261000 if i < 4 else 0,
                 missing_timestamp_pending=i < 4, internal_checks_filter="strict",
                 package_manager_floor_seconds=259200, package_manager_sync=False,
                 synchronized_age_seconds=None)
            for i, kind in enumerate(("major", "minor", "patch", "pinDigest", "pin", "replacement",
                                      "lockFileMaintenance", "bump", "lockfileUpdate", "rollback"))
        ]
        check_npm_checks(ESLINT, checks)
        for i, key, value in (
            (3, "update_type", "pin"), (4, "effective_seconds", 261000),
            (0, "missing_timestamp_pending", 1), (1, "synchronized_age_seconds", 0),
            (2, "internal_checks_filter", "none"), (8, "package_manager_sync", True),
            (9, "package_manager_floor_seconds", 261000),
        ):
            changed = checks.copy()
            changed[i] = {**changed[i], key: value}
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_npm_checks(ESLINT, changed)
        with self.assertRaises(ValueError):
            check_npm_checks(PI, checks)

    def test_range_probe_identity_and_real_declaration_drift(self):
        def row(section):
            strategy = "pin" if section == "devDependencies" else "bump"
            return dict(dep_type=section, configured=strategy, strategy=strategy)

        matrix = [dict(row(section), requirement=kind, aliased=alias)
                  for section in ("dependencies", "devDependencies", "optionalDependencies", "peerDependencies")
                  for alias in (False, True) for kind in ("exact", "caret")]
        manifest = [row("dependencies") for _ in range(3)] + [row("devDependencies") for _ in range(11)]
        manifest += [row("peerDependencies") for _ in range(3)]
        facts = dict(ranges=matrix, manifest_ranges=manifest)
        check_ranges(ESLINT, facts)
        for observed, key, value in [(matrix[0], "aliased", 0), (matrix[4], "strategy", "bump"),
                                     (matrix[5], "requirement", "exact"),
                                     (manifest[3], "configured", "auto")]:
            previous = observed[key]
            observed[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_ranges(ESLINT, facts)
            observed[key] = previous

    def test_detects_changed_inherited_effects(self):
        for column in range(6):
            row = self.facts["decisions"][11]
            row[column] = not row[column]
            with self.subTest(column=column), self.assertRaises(ValueError):
                check_effects(ESLINT, self.facts)
            row[column] = not row[column]

    def test_explicit_rules_with_unchanged_age(self):
        self.facts.update(resolved_rules=796, resolved_managers=5, groups=4)
        for i, (age, decision) in enumerate(zip(self.facts["ages"], self.facts["decisions"], strict=True)):
            decision[4:6] = [True, False]
            if 11 <= i < 15 or (not decision[0] and i % 5 < 3):
                age.update(age_seconds=604800, effective_seconds=606600, age_source="package_rule")
                decision[-1] = 606600
            if 11 <= i < 15:
                decision[3] = True
        check_effects(PI, self.facts)
        self.facts["ages"][11]["age_source"] = "repository"
        with self.assertRaises(ValueError):
            check_effects(PI, self.facts)

    def test_detects_duration_and_provenance_changes(self):
        age = self.facts["ages"][0]
        for key, value in (("age_seconds", 259201), ("effective_seconds", 261001),
                           ("buffer_source", "repository"), ("age_source", "repository")):
            original = age[key]
            age[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                check_effects(ESLINT, self.facts)
            age[key] = original

    def test_rejects_equal_total_with_wrong_buffer(self):
        self.facts["ages"][0].update(age_seconds=261000, buffer_seconds=0)
        with self.assertRaises(ValueError):
            check_effects(ESLINT, self.facts)

    def test_group_projection_includes_all_dimensions_without_names(self):
        identity = dict(manager="custom.regex", datasource="npm", dep_type=None, update_type="minor")
        facts = dict(ages=[dict(identity, age_seconds=604800)],
                     decisions=[[False, True, True, True, True, False, 606600]])
        expected = dict(identity, grouped=True, automerge=True, platform_automerge=False)
        equal(group_decisions(facts), [expected])
        facts["decisions"].clear()
        with self.assertRaises(ValueError):
            group_decisions(facts)

    def test_rejects_missing_decision(self):
        self.facts["ages"].pop()
        with self.assertRaises(ValueError):
            check_effects(ESLINT, self.facts)

class PublicMigration(unittest.TestCase):
    def setUp(self):
        self.case = dict(project=ESLINT, raw="{automerge:false}", manifest="{}")
        self.original = {"automerge": False}
        self.canonical = json.dumps(self.original).encode()
        self.inspection = b'{"unsupported_root_keys":1}'
        self.denied = subprocess.CompletedProcess([], 1, b"", b"renovo: invalid or unsupported config\n")
        self.invalid = subprocess.CompletedProcess([], 1, b"", b"renovo: migration failed\n")

    def results(self):
        successes = [self.canonical, self.canonical, self.inspection, self.inspection]
        return [subprocess.CompletedProcess([], 0, data, b"") for data in successes] + [
            self.denied, self.denied, self.invalid, self.invalid, self.invalid,
        ]

    @patch.object(oracle.subprocess, "run")
    def test_exact_active_values_and_holds_survive_normalization(self, run):
        run.side_effect = self.results()
        changed = oracle.check_migration("cli", self.case, self.original)
        self.assertEqual(changed, dict(self.case, raw=self.canonical.decode()))
        self.assertEqual(run.call_count, 9)
        for entry in run.call_args_list:
            self.assertEqual(entry.kwargs["env"], {})
            self.assertNotIn(self.case["raw"], entry.args[0])

    @patch.object(oracle.subprocess, "run")
    def test_lossy_conversion_or_changed_hold_cannot_pass(self, run):
        for index, body in ((0, b'{"automerge":0}'), (1, self.canonical + b" "),
                            (3, b'{"unsupported_root_keys":0}'), (4, b"{}"), (5, b"{}"),
                            (6, b""), (7, b""), (8, b"")):
            results = self.results()
            results[index] = subprocess.CompletedProcess([], 0, body, b"")
            run.side_effect = results
            with self.subTest(index=index), self.assertRaises(ValueError):
                oracle.check_migration("cli", self.case, self.original)

    @patch.object(oracle.subprocess, "run")
    def test_legacy_pi_preserves_rule_order_regex_scope_and_age(self, run):
        self.original = dict(minimumReleaseAge="7 days", customManagers=[
            dict(customType="regex", managerFilePatterns=["/^a\\.txt$/", "/b/"], matchStrings=["original"])],
            packageRules=[dict(matchManagers=[name], minimumReleaseAge="7 days") for name in ("npm", "custom.regex")])
        self.canonical = json.dumps(self.original).encode()
        case = dict(self.case, project=PI, raw=self.canonical.decode())
        for result in [self.canonical, b"{}"]:
            replies = self.results()
            nested = {"npm": {"packageRules": [{"managers": ["npm"], "datasources": ["npm"]}]}}
            replies[2:2] = [
                subprocess.CompletedProcess([], 0, result, b""),
                self.invalid, self.invalid, self.invalid,
                subprocess.CompletedProcess([], 0, json.dumps(nested).encode(), b""),
                self.denied,
            ]
            run.reset_mock()
            run.side_effect = replies
            if result == self.canonical:
                oracle.check_migration("cli", case, self.original)
            else:
                with self.assertRaises(ValueError):
                    oracle.check_migration("cli", case, self.original)
            legacy = json.loads(run.call_args_list[2].kwargs["input"])
            self.assertEqual(legacy, dict(stabilityDays=7, regexManagers=[
                dict(fileMatch=["^a\\.txt$", "b"], matchStrings=["original"])],
                packages=[dict(managers=[name], stabilityDays=7) for name in ("npm", "regex")]))
            self.assertEqual(self.original, json.loads(self.canonical))


class WorkerOptions(unittest.TestCase):
    def setUp(self):
        self.case = dict(project=PI, workflow="name: Example")
        self.facts = dict(original=dict(customManagers=[dict(customType="regex")]), worker_options=[
            ["dockerSidecarImage", "string", "ghcr.io/renovatebot/base-image:14.24.3", True],
            ["binarySource", "string", "install", True],
            ["allowedCommands", "array", [], True],
            ["allowedEnv", "array", [], True],
            ["exposeAllEnv", "boolean", False, True],
        ])
        dep = dict(current="1.2.3", datasource="npm", file=oracle.WORKFLOW, manager="custom.regex", name="tool")
        job = dict(manager="custom.regex", updates=[dict(dep=dep, next="1.2.4")], workspace=".github/workflows")
        group = dict(name="trusted", checked_files=[oracle.WORKFLOW], jobs=[job])
        valid = json.dumps(dict(schema=1, dependencies=1, groups=[group], warnings=[])).encode()
        self.ok = subprocess.CompletedProcess([], 0, valid, b"")
        self.hold = subprocess.CompletedProcess([], 1, b"", b"renovo: invalid or unsupported config\n")

    @patch.object(oracle.subprocess, "run")
    def test_probes_change_one_option_without_changing_the_workflow(self, run):
        run.side_effect = [self.ok] + [self.hold] * 12
        oracle.check_worker_options("cli", self.case, self.facts)
        self.assertEqual(run.call_count, 13)
        cases = []
        for call in run.call_args_list:
            self.assertEqual(call.args[0], ["cli", "plan"])
            self.assertEqual(call.kwargs["env"], {})
            row = json.loads(call.kwargs["input"])
            policy = json.loads(row.pop("config"))
            cases.append((row, policy))
        baseline, policy = cases[0]
        self.assertIn(self.case["workflow"], baseline["files"][oracle.WORKFLOW])
        seen = set()
        for row, variant in cases[1:]:
            self.assertEqual(row, baseline)
            root = variant.keys() != policy.keys()
            target = variant if root else variant["packageRules"][0]
            reference = policy if root else policy["packageRules"][0]
            option, = target.keys() - reference.keys()
            seen.add((root, option, json.dumps(target.pop(option))))
            self.assertEqual(variant, policy)
        self.assertEqual(len(seen), 12)
        for root in (True, False):
            self.assertEqual({key for scope, key, _ in seen if scope == root},
                             {item[0] for item in self.facts["worker_options"]})

    @patch.object(oracle.subprocess, "run")
    def test_reference_drift_or_unusable_baselines_cannot_pass_as_holds(self, run):
        for index, field, value in [(0, 2, "changed"), (1, 3, 1), (3, 3, False), (4, 2, 0)]:
            changed = json.loads(json.dumps(self.facts))
            changed["worker_options"][index][field] = value
            with self.assertRaises(ValueError):
                oracle.check_worker_options("cli", self.case, changed)
        run.assert_not_called()
        for index, invalid in [(0, self.hold), (1, self.ok), (12, self.ok),
                               (2, subprocess.CompletedProcess([], 1, b"{}", self.hold.stderr))]:
            results = [self.ok] + [self.hold] * 12
            results[index] = invalid
            run.side_effect = results
            with self.assertRaises(ValueError):
                oracle.check_worker_options("cli", self.case, self.facts)
