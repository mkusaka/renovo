"""Bound memory and wall time of the production workspace planner."""
import argparse
import hashlib
import json
import statistics
import sys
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


def fixture(count=COUNT, *, internal=False):
    require(type(count) is int and 1 <= count <= COUNT)
    files = {
        "cargo/Cargo.toml": "[workspace]\nmembers=['apps/0000']\n[workspace.package]\nversion='1.0.0'",
        "npm/package.json": json.dumps({"workspaces": [f"apps/{i:04d}" for i in range(count)]}),
        "pnpm/pnpm-workspace.yaml": "packages:\n  - 'apps/*'\n",
    }
    for i in range(count):
        package = json.dumps({"name": f"app-{i}", "dependencies": {"widget": "1.0.0"}})
        for root in ("npm", "pnpm"):
            body = package
            if internal and root == "npm":
                member = json.loads(body)
                member["dependencies"][f"app-{(i + 1) % count}"] = "1.0.0"
                body = json.dumps(member)
            files[f"{root}/apps/{i:04d}/package.json"] = body
        cargo = f"[package]\nname='app-{i}'\nversion.workspace=true\n[dependencies]\nwidget='1.0.0'\n"
        if i + 1 < count:
            cargo += f"app-{i+1}={{path='../{i+1:04d}'}}\n"
        files[f"cargo/apps/{i:04d}/Cargo.toml"] = cargo
    return json.dumps(dict(files=files, config="{groupName:'all'}",
                           releases={"npm:widget": ["1.1.0"], "crate:widget": ["1.1.0"]}),
                      separators=(",", ":")).encode()


def verify(data, count, *, internal=False):
    report = load(data)
    total = count * len(ROOTS)
    require(report["schema"] == 1 and report["dependencies"] == total + (count if internal else 0)
            and not report["warnings"])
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


PROFILES = ("mixed-internal", "sparse", "wide", "unnamed", "external", "dense", "pnpm-age")


def ownership(profile):
    """Omit release data for internal edges, including the dense cycle."""
    require(profile in PROFILES)
    if profile == "pnpm-age":
        from pnpm_age_oracle import fixture as age_fixture, NOW, RULES
        pins = {f"apps/pkg-{i:02d}/package.json": "1.1.0" if i % 2 else "1.0.1" for i in range(64)}
        names = [f"demo-{i:03d}" for i in range(64)]
        releases = {"npm:" + name: ["1.2.0"] for name in names}
        history = {key: {"1.1.0": NOW - 86400, "1.0.1": NOW - 86399} for key in releases}
        payload = dict(files=age_fixture(pins, names), releases=releases,
                       config=json.dumps(dict(rangeStrategy="bump", groupName="recent", packageRules=RULES)),
                       time=dict(now=NOW, published=history))
        return json.dumps(payload, separators=(",", ":")).encode(), len(pins), len(pins) * len(names)
    if profile == "mixed-internal":
        return fixture(internal=True), COUNT, COUNT * (len(ROOTS) + 1)
    count, width = (64, 128) if profile == "dense" else (8192, 1)
    files = {} if profile == "sparse" else {"package.json": '{"private":true,"workspaces":["apps/*"]}'}
    releases = {}
    total = 0
    for i in range(count):
        deps = {}
        if profile != "wide" or i % 256 == 0:
            for j in range(1, width + 1):
                local = profile != "external" and j <= count
                target = f"app-{(i + j) % count:04d}" if local else f"widget-{j}"
                deps[target] = "1.0.0"
                if not local or profile in ("sparse", "unnamed"):
                    releases["npm:" + target] = ["1.0.0"]
        total += len(deps)
        item = dict(dependencies=deps)
        if profile != "unnamed":
            item["name"] = f"app-{i:04d}"
        files[f"apps/{i:04d}/package.json"] = json.dumps(item, separators=(",", ":"))
    payload = dict(files=files, config="{}", releases=releases)
    return json.dumps(payload, separators=(",", ":")).encode(), count, total


def check_ownership(data, profile, count, declarations):
    if profile == "mixed-internal":
        verify(data, count, internal=True)
        return
    report = load(data)
    require(type(report["schema"]) is int and report["schema"] == 1)
    require(type(report["dependencies"]) is int and report["dependencies"] == declarations)
    if profile == "pnpm-age":
        from compare import normalize
        groups, warnings = normalize(report, reference=False, require_checked_files=True)
        members = [f"apps/pkg-{i:02d}/package.json" for i in range(count)]
        affected = {"aged": members[1::2], "recent": members[::2]}
        expected = {(label, tuple(sorted(("npm", "npm", f"demo-{i:03d}", "^1.0.0", path, "^1.2.0")
                                        for path in paths for i in range(64)))): 1
                    for label, paths in affected.items()}
        require(not warnings and groups == expected)
        require(report["workspaces"] == [dict(manager="pnpm", root=".", manifest="pnpm-workspace.yaml",
                lockfile="pnpm-lock.yaml", members=members, shared_lock=dict(affected_groups=affected,
                conflicts=[], blockers=["shared_resolution_disabled"]))])
        return
    require(report["warnings"] == [] and report["groups"] == [])
    if profile == "sparse":
        require("workspaces" not in report)
    else:
        owner, = report["workspaces"]
        paths = [f"apps/{i:04d}/package.json" for i in range(count)]
        require(owner == dict(manager="npm", root=".", manifest="package.json",
                              lockfile="package-lock.json", members=paths))


def profile_plan(binary, profile):
    data, count, declarations = ownership(profile)
    require(len(data) <= 16 << 20)
    result = benchmark(binary, data, 5, output_limit=OUTPUT_LIMIT)
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        audit, report = run_plan(binary, snapshot, output_limit=OUTPUT_LIMIT)
    require(hashlib.sha256(report).hexdigest() == result["report_sha256"])
    check_ownership(report, profile, count, declarations)
    samples = result["repeated"]
    return dict(profile=profile, declarations=declarations, snapshot_sha256=result["snapshot_sha256"],
                report_sha256=result["report_sha256"],
                median_cpu_ms=round(statistics.median(s["child_cpu_seconds"] for s in samples) * 1000, 3),
                median_ms=round(result["repeated_median_wall_ns"] / 1_000_000, 3),
                peak_rss_kib=max(result["first"]["child_max_rss_kib"], audit["child_max_rss_kib"],
                                 result["repeated_peak_child_rss_kib"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--profile", choices=PROFILES)
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    try:
        for name in ([args.profile] if args.profile else PROFILES):
            print(json.dumps(profile_plan(args.binary, name)), flush=True)
    except (KeyError, ValueError, TypeError, OSError):
        parser.exit(1, "Workspace ownership profile failed\n")
