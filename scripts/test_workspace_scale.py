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

    def test_internal_edges_extend_the_frozen_scale_snapshot_without_new_jobs(self):
        self.assertEqual(hashlib.sha256(scale.fixture()).hexdigest(),
                         "4cfbaed0486668a1e44ded5c3a87742cad35f0d3e5c4ea9562e5411111247da3")
        data, count, declarations = scale.ownership("mixed-internal")
        files = json.loads(data)["files"]
        self.assertEqual((count, declarations), (1024, 4096))
        for i in range(count):
            npm = json.loads(files[f"npm/apps/{i:04d}/package.json"])
            self.assertEqual(npm["dependencies"], {"widget": "1.0.0", f"app-{(i + 1) % count}": "1.0.0"})
        report = sample(3)
        report["dependencies"] += 3
        scale.check_ownership(json.dumps(report), "mixed-internal", 3, 12)
        with self.assertRaises(ValueError):
            scale.verify(json.dumps(report), 3)

    def test_profiles_bound_files_and_distinguish_missing_internal_metadata(self):
        cases = [
            ("sparse", 8192, 8192, 8192),
            ("wide", 8192, 32, 0),
            ("unnamed", 8192, 8192, 8192),
            ("external", 8192, 8192, 1),
            ("dense", 64, 8192, 64),
        ]
        for profile, count, total, lookups in cases:
            data, members, declarations = scale.ownership(profile)
            self.assertLess(len(data), 16 << 20)
            payload = json.loads(data)
            self.assertEqual((members, declarations, len(payload["releases"])), (count, total, lookups))
            self.assertEqual(len(payload["files"]), count + int(profile != "sparse"))
            observed = sum(len(json.loads(body).get("dependencies", {})) for body in payload["files"].values())
            self.assertEqual(observed, declarations)
        with self.assertRaises(ValueError):
            scale.ownership("unknown")

    def test_profile_rejects_drift_and_cpu_includes_only_repeats(self):
        owner = dict(manager="npm", root=".", manifest="package.json", lockfile="package-lock.json",
                     members=["apps/0000/package.json"])
        row = dict(schema=1, workspaces=[owner], groups=[], warnings=[], dependencies=1)
        data = json.dumps(row).encode()
        metrics = dict(snapshot_sha256="snapshot", report_sha256=hashlib.sha256(data).hexdigest(),
                       first={"child_max_rss_kib": 2}, repeated_peak_child_rss_kib=3,
                       repeated=[{"child_cpu_seconds": n / 1000} for n in [5, 1, 4, 2, 3]],
                       repeated_median_wall_ns=1_250_000)
        with patch.object(scale, "benchmark", return_value=metrics), patch.object(scale, "run_plan") as run, \
                patch.object(scale, "ownership", return_value=(b"{}", 1, 1)):
            run.return_value = ({"child_max_rss_kib": 4}, data)
            result = scale.profile_plan("cli", "wide")
            self.assertEqual((result["median_cpu_ms"], result["peak_rss_kib"]), (3, 4))
            run.return_value = ({"child_max_rss_kib": 4}, data + b" ")
            with self.assertRaises(ValueError):
                scale.profile_plan("cli", "wide")
        scale.check_ownership(json.dumps({k: v for k, v in row.items() if k != "workspaces"}), "sparse", 1, 1)
        for invalid in [dict(row, groups=[{}]), dict(row, warnings=["missing"]), dict(row, schema=True),
                        dict(row, groups=None), dict(row, workspaces=[dict(owner, lockfile="yarn.lock")]),
                        dict(row, dependencies=2), dict(row, workspaces=[dict(owner, members=[])])]:
            with self.assertRaises(ValueError):
                scale.check_ownership(json.dumps(invalid), "wide", 1, 1)

    def test_pnpm_range_age_profile_uses_importer_specific_locks(self):
        raw, count, declarations = scale.ownership("pnpm-age")
        self.assertEqual((count, declarations), (64, 4096))
        self.assertEqual(hashlib.sha256(raw).hexdigest(),
                         "2dedf24ce11bc7e0f369bd8b4301fce4b934b6ee516df14465c42735d9f021a9")
        snapshot = json.loads(raw)
        lock = snapshot["files"]["pnpm-lock.yaml"]
        self.assertEqual(lock.count("        version: 1.1.0\n"), 2048)
        self.assertEqual(lock.count("        version: 1.0.1\n"), 2048)
        self.assertEqual(len(snapshot["releases"]), 64)
        members = ["apps/pkg-00/package.json", "apps/pkg-01/package.json"]
        affected = {"recent": members[:1], "aged": members[1:]}
        shared = dict(affected_groups=affected, conflicts=[], blockers=["shared_resolution_disabled"])
        owner = dict(manager="pnpm", root=".", manifest="pnpm-workspace.yaml",
                     lockfile="pnpm-lock.yaml", members=members, shared_lock=shared)
        report = dict(schema=1, dependencies=128, groups=[], warnings=[], workspaces=[owner])
        for label, (path,) in affected.items():
            updates = [dict(dep=dict(manager="npm", datasource="npm", name=key[4:],
                                     current="^1.0.0", file=path), next="^1.2.0")
                       for key in snapshot["releases"]]
            job = dict(manager="npm", workspace=path.rsplit("/", 1)[0], updates=updates)
            report["groups"].append(dict(name=label, checked_files=[path], jobs=[job]))
        scale.check_ownership(json.dumps(report), "pnpm-age", 2, 128)
        shared["blockers"].clear()
        with self.assertRaises(ValueError):
            scale.check_ownership(json.dumps(report), "pnpm-age", 2, 128)
        shared["blockers"].append("shared_resolution_disabled")
        report["groups"][0]["name"] = "aged"
        with self.assertRaises(ValueError):
            scale.check_ownership(json.dumps(report), "pnpm-age", 2, 128)
