"""Verify direct PR limit, planner hold, and ordered lifecycle probes."""
import json
import subprocess
import unittest
from unittest.mock import patch

import pr_limits_oracle as oracle


def observed(project, open_prs, events):
    concurrent, hourly = (0, 0) if project == oracle.PROJECTS[0] else (10, 2)
    created = sum(stamp > oracle.HOUR_START for stamp in events)
    remaining = None if not concurrent and not hourly else min(
        max(concurrent - open_prs, 0), max(hourly - created, 0)
    )
    return dict(concurrent_limit=concurrent, hourly_limit=hourly, open_prs=open_prs,
                created_this_hour=created, remaining_prs=remaining,
                outcome="limit_reached" if remaining == 0 else "opening_fits")


class PrLimitsOracleTests(unittest.TestCase):
    def setUp(self):
        self.sources = {project: f"pinned-{project}" for project in oracle.PROJECTS}
        self.projects = {
            project: [observed(project, count, events) for count, events in oracle.OBSERVATIONS]
            for project in oracle.PROJECTS
        }
        self.order = ["z-priority", "m-patch", "a-major"]
        self.decisions = {"z-priority": "create", "a-major": "hold_quota", "m-patch": "hold_quota"}
        self.reference = dict(projects=self.projects, priority=dict(
            order=self.order, decisions=self.decisions,
        ))

    def replies(self):
        for project in oracle.PROJECTS:
            holds = ["best_practices", "pr_limits"] if project == oracle.PROJECTS[0] else [
                "automerge", "best_practices"
            ]
            for expected in self.projects[project]:
                report = dict(expected, schema=1, full_config_supported=False, holds=holds)
                yield subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            yield subprocess.CompletedProcess([], 1, b"", b"renovo: invalid or unsupported config\n")
        report = dict(decisions=[
            dict(group=name, action=self.decisions[name], number=None, expected_head=None)
            for name in sorted(self.order)
        ])
        yield subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")

    @patch.object(oracle.subprocess, "run")
    def test_compares_original_policies_and_scoped_current_hour_inputs(self, run):
        run.side_effect = self.replies()
        self.assertEqual(oracle.compare("renovo", self.sources, self.reference),
                         dict(revision=oracle.REVISION, public_configs=2, observations=10,
                              full_config_holds=2, priority_probes=1, different=0))
        arguments = run.call_args_list
        count = len(oracle.OBSERVATIONS)
        for i, project in enumerate(oracle.PROJECTS):
            first = arguments[i * (count + 1)]
            self.assertEqual(first.args[0], ["renovo", "inspect-best-practices", "--pr-limits"])
            self.assertEqual(json.loads(first.kwargs["input"])["config"], self.sources[project])
            second = json.loads(arguments[i * (count + 1) + 1].kwargs["input"])
            self.assertEqual(second["created_prs"], [oracle.HOUR_START - 1, oracle.HOUR_START,
                                                     oracle.HOUR_START + 1])
            plan = arguments[(i + 1) * (count + 1) - 1]
            self.assertEqual(plan.args[0], ["renovo", "plan"])
            self.assertEqual(json.loads(plan.kwargs["input"])["config"], self.sources[project])
        priority = arguments[-1]
        self.assertEqual(priority.args[0], ["renovo", "lifecycle"])
        snapshot = json.loads(priority.kwargs["input"])
        self.assertEqual(snapshot["pr_creation_order"], self.order)
        self.assertEqual([group["name"] for group in snapshot["desired"]], sorted(self.order))
        self.assertEqual(snapshot["policy"], {"prHourlyLimit": 1})
        self.assertEqual(snapshot["created_last_hour"], 0)

    @patch.object(oracle.subprocess, "run")
    def test_detects_alphabetical_winner(self, run):
        replies = list(self.replies())
        report = json.loads(replies[-1].stdout)
        report["decisions"][0]["action"] = "create"
        report["decisions"][-1]["action"] = "hold_quota"
        replies[-1] = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
        run.side_effect = replies
        with self.assertRaises(ValueError):
            oracle.compare("renovo", self.sources, self.reference)

    @patch.object(oracle.subprocess, "run")
    def test_wrong_counts_types_or_plan_rejection_fail(self, run):
        for position, change in (
            (0, dict(hourly_limit=2)),
            (0, dict(open_prs=False)),
            (5, None),
        ):
            with self.subTest(position=position, change=change):
                replies = list(self.replies())
                if change is None:
                    replies[position] = subprocess.CompletedProcess([], -9, b"", b"signal")
                else:
                    reply = json.loads(replies[position].stdout)
                    reply.update(change)
                    replies[position] = subprocess.CompletedProcess([], 0, json.dumps(reply).encode(), b"")
                run.side_effect = replies
                with self.assertRaises(ValueError):
                    oracle.compare("renovo", self.sources, self.reference)
