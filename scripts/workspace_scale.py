"""Bound memory and wall time of the production workspace planner."""
import hashlib
import json
import tempfile

from benchmark import benchmark, run_plan
from compare import load, require

COUNT = 1024
OUTPUT_LIMIT = 8 << 20
ROOTS = {
    "cargo": ("Cargo.toml", "Cargo.lock"),
    "npm": ("package.json", "package-lock.json"),
    "pnpm": ("pnpm-workspace.yaml", "pnpm-lock.yaml"),
}


def fixture(count=COUNT):
    require(type(count) is int and 1 <= count <= COUNT)
    files = {
        "cargo/Cargo.toml": "[workspace]\nmembers=['apps/0000']\n[workspace.package]\nversion='1.0.0'",
        "npm/package.json": json.dumps({"workspaces": [f"apps/{i:04d}" for i in range(count)]}),
        "pnpm/pnpm-workspace.yaml": "packages:\n  - 'apps/*'\n",
    }
    for i in range(count):
        package = json.dumps({"name": f"app-{i}", "dependencies": {"widget": "1.0.0"}})
        for root in ("npm", "pnpm"):
            files[f"{root}/apps/{i:04d}/package.json"] = package
        cargo = f"[package]\nname='app-{i}'\nversion.workspace=true\n[dependencies]\nwidget='1.0.0'\n"
        if i + 1 < count:
            cargo += f"app-{i+1}={{path='../{i+1:04d}'}}\n"
        files[f"cargo/apps/{i:04d}/Cargo.toml"] = cargo
    return json.dumps(dict(files=files, config="{groupName:'all'}",
                           releases={"npm:widget": ["1.1.0"], "crate:widget": ["1.1.0"]}),
                      separators=(",", ":")).encode()


def verify(data, count):
    report = load(data)
    total = count * len(ROOTS)
    require(report["schema"] == 1 and report["dependencies"] == total and not report["warnings"])
    group, = report["groups"]
    require(group["name"] == "all" and len(group["jobs"]) == total)
    require(len(report["workspaces"]) == len(ROOTS))
    pending = {}
    for owner, (root, (manifest, lock)) in zip(report["workspaces"], ROOTS.items(), strict=True):
        require(owner["manager"] == root and owner["root"] == root)
        require(owner["manifest"] == f"{root}/{manifest}" and owner["lockfile"] == f"{root}/{lock}")
        manager, source, leaf = ("cargo", "crate", "Cargo.toml") if root == "cargo" else (
            "npm", "npm", "package.json")
        paths = []
        for i in range(count):
            directory = f"{root}/apps/{i:04d}"
            path = f"{directory}/{leaf}"
            paths.append(path)
            pending[directory] = (manager, source, path)
        require(owner["members"] == paths)
        require(owner["shared_lock"] == dict(affected_groups={"all": paths}, conflicts=[],
                                             blockers=["shared_resolution_disabled", "missing_base_lock"]))
    require(group["checked_files"] == sorted(row[2] for row in pending.values()))
    for job in group["jobs"]:
        manager, source, path = pending.pop(job["workspace"])
        update, = job["updates"]
        require(job["manager"] == manager and update["next"] == "1.1.0")
        require(update["dep"] == dict(file=path, manager=manager, datasource=source,
                                      name="widget", current="1.0.0"))
    require(not pending)


def measure(binary):
    data = fixture()
    result = benchmark(binary, data, 3, output_limit=OUTPUT_LIMIT)
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        audit, report = run_plan(binary, snapshot, output_limit=OUTPUT_LIMIT)
    require(hashlib.sha256(report).hexdigest() == result["report_sha256"])
    verify(report, COUNT)
    peak = max(result["first"]["child_max_rss_kib"], result["repeated_peak_child_rss_kib"],
               audit["child_max_rss_kib"])
    return dict(workspaces=len(ROOTS), jobs=len(ROOTS) * COUNT, members_per_owner=COUNT,
                snapshot_sha256=result["snapshot_sha256"], report_sha256=result["report_sha256"],
                peak_rss_kib=peak, median_ms=result["repeated_median_wall_ns"] / 1_000_000)
