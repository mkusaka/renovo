import contextlib
import hashlib
import io
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import public_migration_inventory as report


class InventoryTests(unittest.TestCase):
    def test_missing_reviewed_policy_fails_instead_of_marking_it_as_unstaged(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            body = b"{}\n"
            relative = Path("corpus/project/renovate.json")
            expected = {relative: ("unused", hashlib.sha256(body).hexdigest())}
            with patch.object(report, "plan", return_value=expected):
                with self.assertRaises(FileNotFoundError):
                    report.staged_inputs(root)
                target = root / relative
                target.parent.mkdir(parents=True)
                target.write_bytes(body)
                self.assertEqual(report.staged_inputs(root), {
                    ("corpus", "project"): {"renovate.json": "{}\n"},
                })
                unstaged = target.with_name(".renovaterc")
                unstaged.write_text("unreviewed", encoding="utf-8")
                self.assertEqual(report.staged_inputs(root), {
                    ("corpus", "project"): {"renovate.json": "{}\n"},
                })
                target.write_bytes(b"unexpected")
                with self.assertRaises(ValueError):
                    report.staged_inputs(root)

    def test_malformed_and_drifting_inspections_are_rejected(self):
        name = "pi-speed-mode"
        counts, holds = report.EXPECTED[name]
        inspection = dict(zip(report.COUNTERS, counts, strict=True))
        best = dict(schema=1, full_config_supported=False, holds=holds)
        report.validate_reports(name, inspection, best)
        for invalid in (
            dict(inspection, malformed_config=1),
            dict(inspection, malformed_config=False),
            dict(inspection, local_path="/private/config"),
        ):
            with self.assertRaises(ValueError):
                report.validate_reports(name, invalid, best)
        for invalid in (dict(best, full_config_supported=True), dict(best, holds=[]),
                        dict(best, schema=True)):
            with self.assertRaises(ValueError):
                report.validate_reports(name, inspection, invalid)

    def test_cli_redacts_a_missing_file(self):
        with patch.object(report, "run", side_effect=FileNotFoundError("/private/policy")), patch.object(
            report.Path, "resolve", return_value=Path("/private/renovo")
        ), patch("sys.argv", ["inventory", "/private/staging", "--root", "/private/reference",
                             "--binary", "/private/renovo"]), contextlib.redirect_stdout(
            io.StringIO()
        ) as stdout, contextlib.redirect_stderr(io.StringIO()) as stderr:
            with self.assertRaises(SystemExit) as status:
                report.main()
        self.assertEqual(status.exception.code, 1)
        self.assertEqual(stdout.getvalue(), "")
        self.assertEqual(stderr.getvalue(), "public migration inventory failed\n")
