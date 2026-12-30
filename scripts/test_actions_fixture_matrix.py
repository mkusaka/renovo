import json
import subprocess
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import actions_fixture_oracle as matrix


class ActionsInventory(unittest.TestCase):
    def test_mixed_controls_keep_the_pin_and_recover_each_literal_separately(self):
        file = ".github/workflows/workflow_3.yml"
        pin = f"- uses: actions/checkout@{'b' * 40} # renovate: tag=v2.3.5\n"
        short = "- uses: actions/checkout@v1 # tagged\n"
        full = '- uses: "actions/checkout@v1.1.2"\n'
        other = '- uses: pascalgn/automerge-action@v0.13.1\n- uses: "docker://busybox:1.37.0-glibc"\n'
        source = pin + short + full + other

        def reply(tag, path=file):
            rows = [dict(file=path, manager="github-actions", datasource=ds, name=name, current=version)
                    for ds, name, version in (("github-tags", "pascalgn/automerge-action", "v0.13.1"),
                                              ("github-tags", "actions/checkout", tag),
                                              ("docker", "busybox", "1.37.0-glibc"))]
            return subprocess.CompletedProcess([], 0, json.dumps(rows).encode())

        with patch.object(matrix.subprocess, "run", side_effect=[reply("v1.1.2"), reply("v1")]) as run:
            matrix.check_mixed_controls("unused", ".", file, source)
            self.assertEqual([json.loads(call.kwargs["input"])["files"] for call in run.call_args_list],
                             [{file: pin + full + other}, {file: pin + short + other}])
        for invalid in (reply("v2.3.5"), reply("v1.1.2", "other.yml")):
            with patch.object(matrix.subprocess, "run", return_value=invalid), self.assertRaises(ValueError):
                matrix.check_mixed_controls("unused", ".", file, source)

    def test_source_drift_fails_before_any_probe(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            folder = root / "lib/modules/manager/github-actions/__fixtures__"
            folder.mkdir(parents=True)
            (folder / "workflow_1.yml").write_bytes(b"modified fixture")
            with self.assertRaises(ValueError):
                matrix.sources(root)

    def test_tracks_occurrences_not_only_unique_dependencies(self):
        rows = matrix.inventory()
        self.assertEqual([len(group) for group in rows], [14, 11, 7, 21])
        matrix.verify_rows([list(reversed(group)) for group in rows])
        rows[0].remove(matrix.images("container", "node", "16-bullseye"))
        with self.assertRaises(ValueError):
            matrix.verify_rows(rows)

    def test_short_commits_and_skip_reasons_do_not_become_tags(self):
        for index in (12, 15):
            rows = matrix.inventory()
            original = rows[3][index]
            self.assertTrue(original[4])
            rows[3][index] = (*original[:4], 0, None)
            with self.assertRaises(ValueError):
                matrix.verify_rows(rows)

    def test_mixed_versions_cannot_pass_via_unrelated_failure_or_partial_output(self):
        rejection = b"renovo: manifest parsing failed\n"
        matrix.require_mixed_hold(subprocess.CompletedProcess([], 1, b"", rejection))
        for code, output, error in [
            (1, b"", b"renovo: invalid snapshot\n"),
            (1, b"[]", rejection),
            (0, b"[]", b""),
            (-9, b"", b""),
        ]:
            with self.assertRaises(ValueError):
                matrix.require_mixed_hold(subprocess.CompletedProcess([], code, output, error))
