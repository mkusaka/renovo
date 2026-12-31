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


def schedule_controls():
    rows = [controls()[0], controls()[-1]]
    return [dict(row, windows=list(windows))
            for row, windows in zip(rows, oracle.SCHEDULE_WINDOWS, strict=True)]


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

    @patch("go_pseudo_oracle.compare_schedule")
    @patch("go_pseudo_oracle.compare")
    @patch("go_pseudo_oracle.capture")
    @patch("go_pseudo_oracle.read_files")
    @patch("go_pseudo_oracle.INVENTORY")
    def test_reads_both_public_go_manifests_before_reference(
        self, inventory, read_files, capture, compare, compare_schedule
    ):
        inventory.read_bytes.return_value = (
            b'{"trending":{"files":{"go.mod":"trending-hash"}},"modi":{"files":{"go.mod":"modi-hash"}}}'
        )
        modi = ("module example.invalid/modi\n\ngo 1.26.0\ntoolchain go1.27.5\nrequire (\n"
                + "".join(f"\t{name} {current} // indirect\n" for name, current, _ in oracle.MODI_CASES)
                + ")\n")
        read_files.side_effect = [{"go.mod": SOURCE}, {"go.mod": modi}]
        capture.side_effect = [controls(), ["digest-first"], ["digest-second"], schedule_controls()]
        compare.side_effect = [{"cases": 5, "changes": 4}, {"cases": 1, "changes": 1}, {"cases": 1, "changes": 1}]
        compare_schedule.return_value = 10
        self.assertEqual(oracle.run("reviewed", Path("corpus"), "candidate"),
                         {"cases": 7, "changes": 6, "schedule_checks": 10})
        self.assertEqual([call.args for call in read_files.call_args_list],
                         [(Path("corpus/trending"), {"go.mod": "trending-hash"}),
                          (Path("corpus/modi"), {"go.mod": "modi-hash"})])
        self.assertEqual(capture.call_args_list[0].args, ("reviewed", SOURCE))
        for index, (name, current, target) in enumerate(oracle.MODI_CASES, start=1):
            cases = ((target, target.rsplit("-", 1)[1], "digest"),)
            self.assertEqual(capture.call_args_list[index].args, ("reviewed", modi, name, current, cases, "indirect"))
            self.assertEqual(compare.call_args_list[index].args[:2], ("candidate", modi))
        self.assertEqual(capture.call_args_list[-1].args, ("reviewed", SOURCE))
        self.assertEqual(capture.call_args_list[-1].kwargs,
                         {"cases": oracle.SCHEDULE_CASES, "schedule": True})
        compare_schedule.assert_called_once_with("candidate", SOURCE, schedule_controls())

    @patch("go_pseudo_oracle.subprocess.run")
    @patch("go_pseudo_oracle.verify")
    def test_indirect_controls_apply_exact_prelookup_opt_in(self, verify, process):
        name, current, target = oracle.MODI_CASES[0]
        source = f"module example.invalid/modi\nrequire {name} {current} // indirect\n"
        cases = ((target, target.rsplit("-", 1)[1], "digest"),)
        rows = [dict(kind="digest", group="go-commits", next=target, patched=source.replace(current, target))]
        process.return_value = SimpleNamespace(stdout=json.dumps({"reports": rows}).encode())
        self.assertEqual(oracle.capture(Path("reviewed"), source, name, current, cases, "indirect"), rows)
        payload = json.loads(process.call_args.kwargs["input"])
        self.assertEqual(payload["depType"], "indirect")
        self.assertEqual(payload["policy"]["packageRules"][0], dict(
            matchManagers=["gomod"], matchPackageNames=[name], matchDepTypes=["indirect"], enabled=True,
        ))
        self.assertEqual(payload["catalogs"][0][1]["releaseTimestamp"], "2023-03-08T22:02:36.000Z")
        self.assertEqual(payload["tagDigests"], {})

    @patch("go_pseudo_oracle.subprocess.run")
    @patch("go_pseudo_oracle.verify")
    def test_schedule_capture_requires_open_digest_and_ordinary_patch_controls(self, verify, process):
        rows = schedule_controls()
        process.return_value = SimpleNamespace(stdout=json.dumps({"reports": rows}).encode())
        self.assertEqual(oracle.capture(Path("reviewed"), SOURCE, cases=oracle.SCHEDULE_CASES,
                                        schedule=True), rows)
        verify.assert_called_once_with(Path("reviewed"))
        request = json.loads(process.call_args.kwargs["input"])
        self.assertEqual(request["instants"], list(oracle.SCHEDULE_INSTANTS))
        self.assertEqual(request["policy"]["gomod"]["timezone"], "Asia/Tokyo")
        self.assertEqual(request["policy"]["packageRules"][-1]["matchUpdateTypes"], ["digest"])
        self.assertIn("isScheduledNow(effective)", process.call_args.args[0][-1])
        rows[0]["windows"][1] = 1
        process.return_value.stdout = json.dumps({"reports": rows}).encode()
        with self.assertRaises(ValueError):
            oracle.capture(Path("reviewed"), SOURCE, cases=oracle.SCHEDULE_CASES, schedule=True)

    @patch("go_pseudo_oracle.subprocess.run")
    def test_native_schedule_compares_each_instant_and_rejects_a_held_patch(self, process):
        rows = schedule_controls()
        replies = [
            SimpleNamespace(stdout=json.dumps(report(row if eligible else None)).encode(), stderr=b"")
            for row in rows for eligible in row["windows"]
        ]
        process.side_effect = replies
        self.assertEqual(oracle.compare_schedule("candidate", SOURCE, rows), 10)
        requests = [json.loads(call.kwargs["input"]) for call in process.call_args_list]
        self.assertEqual([req["time"]["now"] for req in requests], list(oracle.SCHEDULE_INSTANTS) * 2)
        for request in requests:
            self.assertEqual(json.loads(request["config"]), oracle.schedule_policy())
        replies[-1] = SimpleNamespace(stdout=json.dumps(report()).encode(), stderr=b"")
        process.side_effect = replies
        with self.assertRaises(ValueError):
            oracle.compare_schedule("candidate", SOURCE, rows)
