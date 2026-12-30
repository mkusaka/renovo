"""Protect the shared lock scale gate against missed paths and nondeterminism."""
import hashlib
import json
import tomllib
import unittest
from unittest.mock import patch

import workspace_scale as scale


def sample(count):
    files = json.loads(scale.fixture(count))["files"]
    group = dict(name="all", checked_files=[], jobs=[])
    report = dict(schema=1, groups=[group], workspaces=[], warnings=[])
    for root in ("cargo", "npm", "pnpm"):
        paths = sorted(path for path in files if path.startswith(root + "/apps/"))
        manifest, = [path for path in files if path.startswith(root + "/") and path.count("/") == 1]
        lock = {"npm": "package-lock.json", "pnpm": "pnpm-lock.yaml", "cargo": "Cargo.lock"}[root]
        shared = dict(affected_groups={"all": paths.copy()}, conflicts=[],
                      blockers=["shared_resolution_disabled", "missing_base_lock"])
        report["workspaces"].append(dict(manager=root, manifest=manifest, root=root,
                                         lockfile=f"{root}/{lock}", members=paths, shared_lock=shared))
        for path in paths:
            manager = "cargo" if path.endswith(".toml") else "npm"
            source = "crate" if manager == "cargo" else "npm"
            dep = dict(manager=manager, datasource=source, file=path, name="widget", current="1.0.0")
            group["checked_files"].append(path)
            group["jobs"].append(dict(manager=manager, workspace=path.rsplit("/", 1)[0],
                                      updates=[dict(dep=dep, next="1.1.0")]))
    report["dependencies"] = len(group["jobs"])
    return report


class WorkspaceScale(unittest.TestCase):
    def test_full_fixture_has_one_bounded_chain_and_two_distinct_selectors(self):
        raw = scale.fixture()
        self.assertLess(len(raw), 16 << 20)
        files = json.loads(raw)["files"]
        self.assertEqual(len(files), 3075)
        self.assertLessEqual(max(map(len, files)), 4096)
        self.assertLessEqual(len(files), 16_384)
        self.assertLessEqual(scale.COUNT + 2, 4096)
        self.assertEqual((scale.COUNT + 2) * (len(files) - 1), 3_153_924)
        path_cost = 0
        self.assertNotIn("pnpm/package.json", files)
        self.assertEqual(json.loads(files["npm/package.json"])["workspaces"],
                         [f"apps/{i:04d}" for i in range(scale.COUNT)])
        for i in range(scale.COUNT):
            path = f"cargo/apps/{i:04d}/Cargo.toml"
            item = tomllib.loads(files[path])
            self.assertTrue(item["package"]["version"]["workspace"])
            deps = item["dependencies"]
            if i + 1 < scale.COUNT:
                self.assertEqual(deps[f"app-{i+1}"]["path"], f"../{i+1:04d}")
                path_cost += len(path) + len(deps[f"app-{i+1}"]["path"])
            else:
                self.assertEqual(deps, {"widget": "1.0.0"})
        self.assertEqual(path_cost, 33_759)
        for n in (0, True, 1025):
            with self.assertRaises(ValueError):
                scale.fixture(n)

    def test_membership_and_job_integrity(self):
        valid = sample(3)
        scale.verify(json.dumps(valid), 3)
        for change in (
            lambda r: r["workspaces"][2]["members"].reverse(),
            lambda r: r["workspaces"][1]["shared_lock"]["affected_groups"]["all"].pop(),
            lambda r: r["workspaces"][0]["shared_lock"]["blockers"].clear(),
            lambda r: r["groups"][0]["checked_files"].pop(),
            lambda r: r["groups"][0]["jobs"][-1].update(manager="cargo"),
            lambda r: r["groups"][0]["jobs"][-1]["updates"][0].update(next="2.0.0"),
        ):
            report = sample(3)
            change(report)
            with self.assertRaises(ValueError):
                scale.verify(json.dumps(report), 3)

    def test_measurement_includes_audit_peak_and_rejects_byte_drift(self):
        data = json.dumps(sample(3)).encode()
        metrics = dict(snapshot_sha256="snapshot", report_sha256=hashlib.sha256(data).hexdigest(),
                       first={"child_max_rss_kib": 2}, repeated_peak_child_rss_kib=3,
                       repeated_median_wall_ns=1_250_000)
        with patch.object(scale, "benchmark", return_value=metrics) as bench, \
                patch.object(scale, "run_plan") as run, patch.object(scale, "COUNT", 3), \
                patch.object(scale, "fixture", return_value=scale.fixture(3)):
            run.return_value = ({"child_max_rss_kib": 4}, data)
            result = scale.measure("cli")
            self.assertEqual(result["peak_rss_kib"], 4)
            self.assertEqual(result["median_ms"], 1.25)
            self.assertEqual(bench.call_args.kwargs["output_limit"], scale.OUTPUT_LIMIT)
            self.assertEqual(run.call_args.kwargs["output_limit"], scale.OUTPUT_LIMIT)
            run.return_value = ({"child_max_rss_kib": 5}, data + b" ")
            with self.assertRaises(ValueError):
                scale.measure("cli")
