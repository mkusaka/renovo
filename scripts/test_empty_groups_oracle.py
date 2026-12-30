"""Verify the mixed patch and major comparison routes."""
import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import empty_groups_oracle as oracle


class EmptyGroupsOracleTests(unittest.TestCase):
    def test_major_targets_reach_reference_and_native(self):
        legacy_partitions = [
            expected
            for fixtures in (
                oracle.cases,
                oracle.type_cases,
                oracle.exclusion_cases,
                oracle.slug_cases,
            )
            for _, expected in fixtures()
        ]
        major_partitions = [["abcd"], ["ab", "cd"], ["a", "b", "c", "d"], ["a", "b", "c", "d"]]
        partitions = legacy_partitions + major_partitions
        stdout = json.dumps({"partitions": [[list(group) for group in row] for row in partitions]})
        with (
            patch.object(oracle, "verify"),
            patch.object(oracle.subprocess, "run", return_value=SimpleNamespace(stdout=stdout)) as run,
            patch.object(oracle, "native", side_effect=partitions) as native,
        ):
            report = oracle.compare(Path("."), Path("renovo"))

        self.assertEqual(report["cases"], 46)
        self.assertEqual(report["updates"], 184)
        configs = json.loads(run.call_args.kwargs["input"])["configs"]
        self.assertEqual(
            [row["target"] for row in configs], ["1.0.1"] * 42 + ["2.0.0"] * 4
        )
        self.assertEqual([call.args[-1] for call in native.call_args_list[-4:]], ["2.0.0"] * 4)

    def test_native_major_probe_offers_only_the_major_version(self):
        with (
            patch.object(oracle.subprocess, "run", return_value=SimpleNamespace(stdout=b"{}", stderr=b"")) as run,
            patch.object(oracle, "normalize", return_value=(None, ["synthetic"])),
            self.assertRaises(ValueError),
        ):
            oracle.native(Path("renovo"), {}, oracle.MANIFEST, "2.0.0")
        payload = json.loads(run.call_args.kwargs["input"])
        self.assertEqual(payload["releases"], {"npm:" + name: ["2.0.0"] for name in oracle.NAMES})
