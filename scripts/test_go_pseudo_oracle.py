import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import go_pseudo_oracle as oracle


SOURCE = (f"module example.invalid/trending\n\ngo 1.26.0\ntoolchain go1.27.5\n"
          f"require (\n\t{oracle.MODULE} {oracle.CURRENT}\n)\n")


def controls():
    return [dict(kind=kind, group=oracle.GROUPS[kind], next=target,
                 patched=SOURCE.replace(oracle.CURRENT, target)) if kind else None
            for target, _, kind in oracle.CASES]


def report(row=None):
    groups = []
    if row is not None:
        dep = dict(manager="gomod", datasource="go", file="go.mod", name=oracle.MODULE, current=oracle.CURRENT)
        job = dict(manager="gomod", workspace=".", updates=[dict(dep=dep, next=row["next"])])
        groups.append(dict(name=row["group"], checked_files=["go.mod"], jobs=[job]))
    return dict(schema=1, warnings=[], groups=groups)


class GoPseudoOracle(unittest.TestCase):
    @patch("go_pseudo_oracle.subprocess.run")
    @patch("go_pseudo_oracle.verify")
    def test_reference_uses_real_lookup_policy_and_editor_entry_points(self, verify, process):
        root = Path("reviewed")
        rows = controls()
        process.return_value = SimpleNamespace(stdout=json.dumps({"reports": rows}).encode())
        self.assertEqual(oracle.capture(root, SOURCE), rows)
        verify.assert_called_once_with(root)
        args = process.call_args.args[0]
        for call in ("lookupUpdates(config)", "resolveUpdateTypeConfig(config, update.updateType)",
                     "updateDependency({fileContent:source"):
            self.assertIn(call, args[-1])
        self.assertIn("--permission", args)
        payload = json.loads(process.call_args.kwargs["input"])
        self.assertEqual(payload["source"], SOURCE)
        self.assertEqual(payload["catalogs"][0][-1]["newDigest"], oracle.CASES[0][1])
        self.assertNotIn("newDigest", payload["catalogs"][-1][-1])
        self.assertEqual(payload["tagDigests"], {oracle.STABLE: oracle.STABLE_DIGEST})
        rows[0]["kind"] = "patch"
        process.return_value.stdout = json.dumps({"reports": rows}).encode()
        with self.assertRaises(ValueError):
            oracle.capture(root, SOURCE)

    @patch("go_pseudo_oracle.subprocess.run")
    def test_candidate_matches_group_whole_patch_and_empty_replan(self, process):
        rows = controls()
        replies = []
        for row in rows:
            replies.append(report(row))
            if row is not None:
                replies.extend(({oracle.PATH: row["patched"]}, report()))
        process.side_effect = [SimpleNamespace(stdout=json.dumps(value).encode(), stderr=b"") for value in replies]
        self.assertEqual(oracle.compare("candidate", SOURCE, rows), {"cases": 5, "changes": 4})
        patch_calls = [call for call in process.call_args_list if call.args[0][1] == "patch"]
        self.assertEqual([call.args[0][2] for call in patch_calls],
                         ["go-commits", "go-releases", "go-releases", "go-releases"])
        first = json.loads(process.call_args_list[0].kwargs["input"])
        self.assertEqual(first["releases"]["golang-version:go"], ["1.27.5"])
        self.assertEqual(first["releases"][f"go:{oracle.MODULE}"], [oracle.CURRENT, oracle.CASES[0][0]])
        process.side_effect = None
        process.return_value = SimpleNamespace(stdout=json.dumps(report(dict(rows[0], group="go-releases"))).encode(),
                                               stderr=b"")
        with self.assertRaises(ValueError):
            oracle.compare("candidate", SOURCE, rows)

    @patch("go_pseudo_oracle.compare")
    @patch("go_pseudo_oracle.capture")
    @patch("go_pseudo_oracle.read_files")
    @patch("go_pseudo_oracle.INVENTORY")
    def test_reads_public_trending_pin_before_reference(self, inventory, read_files, capture, compare):
        inventory.read_bytes.return_value = b'{"trending":{"files":{"go.mod":"known"}}}'
        read_files.return_value = {"go.mod": SOURCE}
        capture.return_value = controls()
        compare.return_value = {"cases": 5, "changes": 4}
        self.assertEqual(oracle.run("reviewed", Path("corpus"), "candidate"), compare.return_value)
        read_files.assert_called_once_with(Path("corpus/trending"), {"go.mod": "known"})
        capture.assert_called_once_with("reviewed", SOURCE)
        compare.assert_called_once_with("candidate", SOURCE, capture.return_value)
