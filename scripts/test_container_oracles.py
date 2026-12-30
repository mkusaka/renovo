"""Regression checks for the pinned container reference harnesses."""
import json
from pathlib import Path
from subprocess import CompletedProcess
import tempfile
import unittest
from unittest.mock import patch

import docker_calendar_oracle as calendar
import docker_compose_oracle as compose
import dockerfile_oracle as dockerfile


class ContainerOracle(unittest.TestCase):
    def test_changed_test_sources_are_not_accepted_as_pinned_inputs(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            spec = root / "extract.spec.ts"
            spec.write_bytes(b"modified test")
            with self.assertRaises(ValueError):
                dockerfile.pinned_inputs(root)
            with self.assertRaises(ValueError):
                compose.examples(spec)
            (root / "docker-compose.3-default-val.yml").write_bytes(b"changed fallback")
            with self.assertRaises(ValueError):
                compose.defaults(root)

    def test_dockerfile_fixture_extraction_is_an_array_and_digest_must_not_change(self):
        name = "buildkite/puppeteer"
        path = "1.Dockerfile"
        digest = "sha256:d743b4141b02fcfb8beb68f92b4cd164f60ee457bf2d053f36785bf86de16b0d"
        rows = [["node", "8.11.3-alpine", "stage", digest], [name, "1.1.1", "final", None]]
        source = f"FROM node:8.11.3-alpine@{digest}\nFROM {name}:1.1.1\n"
        extracted = [dict(manager="dockerfile", name=name, datasource="docker", file=path, current="1.1.1")]
        planned = dict(dependencies=1, warnings=[], groups=[dict(name="puppeteer")])
        edited = source.replace("1.1.1", "1.1.2")
        again = dict(planned, groups=[])

        def check(candidate):
            replies = [CompletedProcess([], 0, json.dumps(value).encode()) for value in
                       (extracted, planned, {path: candidate}, again)]
            with patch.object(dockerfile, "run", side_effect=replies) as run:
                dockerfile.check_fixture("unused", ".", source, rows)
                self.assertEqual([call.args[4] for call in run.call_args_list],
                                 ["extract", "plan", "patch", "plan"])

        check(edited)
        for forbidden in [source, edited.replace(digest, "sha256:stale"), edited.replace("8.11.3", "8.11.4")]:
            with self.assertRaises(ValueError):
                check(forbidden)

    def test_rounded_migration_preserves_the_release_page_and_checks_all_files(self):
        invalid = "3" * 129
        cases = [
            calendar.Case("overflow", "1", ("2", invalid), invalid, "2", "docker"),
            calendar.Case("tie", "9007199254740992", ("9007199254740993",), None, "9007199254740993", "docker"),
        ]
        dep = dict(manager="dockerfile", datasource="docker", name="example/case0", file="Dockerfile.case0",
                   current="1")
        update = dict(dep=dep, next="2")
        edits = {"Dockerfile.case0": "FROM example/case0:2\n"}
        again = dict(dependencies=2, warnings=[], groups=[])
        group = dict(name="Docker migration", jobs=[dict(updates=[update])])
        report = dict(again, groups=[group])

        def check(plan, changed, replan):
            replies = [CompletedProcess([], 0, json.dumps(value).encode()) for value in (plan, changed, replan)]
            with patch.object(calendar.subprocess, "run", side_effect=replies) as run:
                self.assertEqual(calendar.rounded_batch("unused", ".", cases, ["2", None]), 1)
                snapshot = json.loads(run.call_args_list[-1].kwargs["input"])
                self.assertEqual(snapshot["releases"]["docker:example/case0"], ["2", invalid])
                self.assertEqual(snapshot["files"], {
                    **edits, "Dockerfile.case1": "FROM example/case1:9007199254740992\n",
                })

        check(report, edits, again)
        with self.assertRaises(ValueError):
            check(report, {**edits, "Dockerfile.case1": "changed"}, again)
        with self.assertRaises(ValueError):
            check(report, edits, report)
        duplicate = dict(group, jobs=[dict(updates=[update, update])])
        with self.assertRaises(ValueError):
            check(dict(report, groups=[duplicate]), edits, again)
