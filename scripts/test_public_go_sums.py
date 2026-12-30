import base64
import hashlib
import json
import subprocess
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import public_go_sums as sums

H1 = "h1:" + base64.b64encode(bytes(range(32))).decode()
MANIFEST = """module example.invalid/project
go 1.24
toolchain go1.25.1
require example.invalid/direct v1.2.3
require (
    example.invalid/pseudo v1.2.4-0.20250102030405-1234567890ab // indirect
    example.invalid/other v0.1.2
    example.invalid/missing v1.0.0
)
"""
CHECKSUMS = f"""example.invalid/direct v1.2.3 {H1}
example.invalid/direct v1.2.3/go.mod {H1}
example.invalid/pseudo v1.2.4-0.20250102030405-1234567890ab/go.mod {H1}
example.invalid/other v0.1.2 {H1}
example.invalid/missing v1.0.1 {H1}
example.invalid/decoy v1.0.0/go.mod {H1}
"""


class GoSumCoverage(unittest.TestCase):
    def test_reference_opt_in_adds_versioning_to_existing_report(self):
        binary = Path(__file__).resolve()
        reference = binary.parent
        corpus = Path("checksums")
        argv = ["public_go_sums.py", str(corpus), "--binary", str(binary)]
        with patch.object(sums, "replay", return_value={"gtok": {"both": 5}}) as replay, \
                patch("go_versioning_oracle.run", return_value={"cases": 6}) as versioning, \
                patch("builtins.print") as output, patch.object(sys, "argv", argv):
            sums.main()
            replay.assert_called_once_with(corpus, binary)
            versioning.assert_not_called()
            self.assertEqual(json.loads(output.call_args.args[0]), {"gtok": {"both": 5}})

            argv.extend(["--reference", str(reference)])
            sums.main()
            versioning.assert_called_once_with(reference, corpus, binary)
            self.assertEqual(json.loads(output.call_args.args[0]),
                             {"gtok": {"both": 5}, "versioning": {"cases": 6}})

    def test_exact_module_and_version_with_independent_evidence(self):
        self.assertEqual(sums.coverage(MANIFEST, CHECKSUMS),
                         dict(requirements=4, both=1, go_mod_only=1, zip_only=1, missing=1,
                              checksum_rows=6))

    def test_ambiguous_or_unsupported_inputs_are_rejected(self):
        for manifest in [MANIFEST + "require (", MANIFEST + "replace x => y",
                         MANIFEST + "require example.invalid/direct v1.2.4", ""]:
            with self.assertRaises(ValueError):
                sums.coverage(manifest, CHECKSUMS)
        for invalid in [CHECKSUMS * 2, CHECKSUMS + "incomplete", CHECKSUMS.replace(H1, "h1:YWJj"),
                        CHECKSUMS.replace(H1, "h1:bad!"), CHECKSUMS.replace("h1:", "h2:")]:
            with self.assertRaises(ValueError):
                sums.coverage(MANIFEST, invalid)

    def test_controls_preserve_history_and_separate_invalid_checksums(self):
        cases = list(sums.controls(MANIFEST, CHECKSUMS))
        self.assertEqual(len(cases), 5)
        for (text, report), (zips, mods, missing, rows) in zip(
                cases[:3], [(2, 0, 2, 4), (0, 2, 2, 4), (0, 0, 4, 2)], strict=True):
            self.assertIn("example.invalid/missing v1.0.1 ", text)
            self.assertIn("example.invalid/decoy v1.0.0/go.mod ", text)
            self.assertEqual(report, dict(schema=1, complete=False, requirements=4, both=0,
                                          zip_only=zips, go_mod_only=mods, missing=missing, checksum_rows=rows))
        for text, report in cases[3:]:
            self.assertIsNone(report)
            with self.assertRaises(ValueError):
                sums.coverage(MANIFEST, text)

    def test_rejection_requires_no_partial_output_and_a_fixed_diagnostic(self):
        diagnostic = b"renovo: invalid or unsupported Go checksum evidence\n"
        for status, stdout, stderr in [(1, b"{}", diagnostic), (1, b"", b"private"), (0, b"", diagnostic)]:
            answer = subprocess.CompletedProcess([], status, stdout, stderr)
            with patch.object(subprocess, "run", return_value=answer), self.assertRaises(ValueError):
                sums.check_native("cli", ".", MANIFEST, CHECKSUMS, None)

    def test_staged_files_must_match_the_inventory_and_coverage(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            project = root / "synthetic"
            project.mkdir()
            inventory = root / "inventory.json"
            files = {"go.mod": b"require example.invalid/direct v1.2.3\n",
                     "go.sum": CHECKSUMS.encode()}
            for name, raw in files.items():
                (project / name).write_bytes(raw)
            digests = {name: hashlib.sha256(raw).hexdigest() for name, raw in files.items()}
            inventory.write_text(json.dumps({"synthetic": {"files": digests}}))
            with patch.object(sums, "INVENTORY", inventory), \
                    patch.object(sums, "EXPECTED", {"synthetic": (1, 1, 0, 6)}):
                observed = sums.replay(root)["synthetic"]
                self.assertEqual(observed["both"], 1)
                report = dict(schema=1, complete=True, **observed)
                answer = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
                denied = subprocess.CompletedProcess([], 1, b"", b"renovo: invalid or unsupported Go checksum evidence\n")
                replies = [answer]
                for _, report in sums.controls(files["go.mod"].decode(), CHECKSUMS):
                    replies.append(denied if report is None else
                                   subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b""))
                with patch.object(subprocess, "run", side_effect=replies) as cli:
                    self.assertEqual(sums.replay(root, inventory)["synthetic"], observed)
                    self.assertEqual(cli.call_count, 6)
                    for call in cli.call_args_list:
                        self.assertEqual(call.args[0][1], "inspect-go-sums")
                        self.assertEqual(call.kwargs["env"], {})
                    self.assertEqual(json.loads(cli.call_args_list[0].kwargs["input"]), {
                        "schema": 1, "manifest": files["go.mod"].decode(), "lock": CHECKSUMS,
                    })
                answer.stdout = json.dumps(dict(schema=1, complete=False, **observed)).encode()
                with patch.object(subprocess, "run", return_value=answer) as cli, self.assertRaises(ValueError):
                    sums.replay(root, inventory)
                cli.assert_called_once()
                with patch.dict(sums.EXPECTED, synthetic=(1, 0, 1, 6)), self.assertRaises(ValueError):
                    sums.replay(root)
                path = project / "go.sum"
                path.write_bytes(files["go.sum"] + b"\n")
                with self.assertRaises(ValueError):
                    sums.replay(root)
                path.unlink()
                path.symlink_to(inventory)
                with self.assertRaises(ValueError):
                    sums.replay(root)


if __name__ == "__main__":
    unittest.main()
