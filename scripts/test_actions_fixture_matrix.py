import subprocess
from pathlib import Path
import tempfile
import unittest

import actions_fixture_oracle as matrix


class ActionsInventory(unittest.TestCase):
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
