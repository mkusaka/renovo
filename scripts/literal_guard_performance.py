#!/usr/bin/env python3
"""Pair the explicit Cargo/NuGet planner guards on immutable offline snapshots."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

from compare import load
from public_performance import executable, verify_executable

LIMIT = 16 << 20
COMMAND = "plan-evidence"
DENIAL = b"renovo: invalid or unsupported config\n"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def encode(obj):
    value = json.dumps(obj, ensure_ascii=True, separators=(",", ":")).encode()
    require(len(value) <= LIMIT, "input budget")
    return value


def extras(count):
    return {f"docs/unused/file-{i:04}.txt": "inert documentation" for i in range(count)}


def cargo(count, noise):
    names = [f"fixture-{i:04}" for i in range(count)]
    files = extras(noise)
    files["Cargo.toml"] = "[dependencies]\n" + "".join(f'{name} = "1.2.3"\n' for name in names)
    return dict(config='{"versioning":"cargo","groupName":"all"}', files=files,
                releases={"crate:" + name: ["1.3.0", "2.0.0"] for name in names}), names


def nuget(projects, per_project, noise):
    files = extras(noise)
    names = [f"Fixture{i:04}" for i in range(projects * per_project)]
    for i in range(projects):
        path = "App.csproj" if projects == 1 else f"projects/{i:04}/App.csproj"
        deps = names[i * per_project:(i + 1) * per_project]
        files[path] = ('<Project Sdk="Microsoft.NET.Sdk"><ItemGroup>'
                       + "".join(f'<PackageReference Include="{name}" Version="1.2.3" />' for name in deps)
                       + "</ItemGroup></Project>")
    # Unrelated project has no dependency and no relevant ownership. This
    # must not force a global hold merely because it contains lock settings.
    files["unrelated/Unused.csproj"] = ('<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup>'
                                       '<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>'
                                       '</PropertyGroup></Project>')
    return dict(config='{"versioning":"nuget","groupName":"all"}', files=files,
                releases={"nuget:" + name: ["1.3.0", "2.0.0"] for name in names}), names


def fixtures(count, noise, projects):
    require(8 <= count <= 2048 and 0 <= noise <= 4096 and 2 <= projects <= count
            and count % projects == 0, "fixture limits")
    cases = []
    # In-range Cargo releases leave the implicit caret manifest untouched.
    # This extra positive case measures the guard without a patchable major
    # group's separate edit preflight obscuring the repeated TOML checks.
    compatible, compatible_names = cargo(count, noise)
    compatible["releases"] = {key: ["1.3.0"] for key in compatible["releases"]}
    for label, kind, build in (("cargo-dense", "cargo", cargo(count, 0)),
                               ("cargo-dense-noise", "cargo", cargo(count, noise)),
                               ("cargo-compatible-noise", "cargo-compatible", (compatible, compatible_names)),
                               ("nuget-dense-noise", "nuget", nuget(1, count, noise)),
                               ("nuget-spread-noise", "nuget", nuget(projects, count // projects, noise))):
        snapshot, names = build
        cases.append((label, encode(snapshot), kind, names))
    controls = []
    for label, path, body in (("cargo-nested", "extra/Cargo.toml", "[dependencies]\n"),
                              ("cargo-lock", "Cargo.lock", "# inert lock marker\n")):
        snapshot, _ = cargo(8, 2)
        snapshot["files"][path] = body
        controls.append((label, encode(snapshot), DENIAL))
    snapshot, _ = cargo(8, 2)
    snapshot["files"]["Cargo.toml"] = "[workspace]\n" + snapshot["files"]["Cargo.toml"]
    controls.append(("cargo-workspace", encode(snapshot), DENIAL))
    for label, path, body in (("nuget-lock", "projects/0001/packages.lock.json", "{}"),
                              ("nuget-named-lock", "projects/0001/packages.App.lock.json", "{}"),
                              ("nuget-props", "Directory.Build.props", '<Project><PropertyGroup><RestoreLockedMode>true</RestoreLockedMode></PropertyGroup></Project>')):
        snapshot, _ = nuget(2, 4, 2)
        snapshot["files"][path] = body
        controls.append((label, encode(snapshot), DENIAL))
    return cases, controls


def audit(report, kind, names):
    require(report["schema"] == 1 and report["complete"] and not report["warnings"]
            and report["dependencies"] == len(names), "report coverage")
    if kind in ("nuget", "cargo-compatible"):
        # Bare NuGet declarations are lower bounds; a compatible Cargo
        # release likewise does not itself advance an implicit caret.
        require(not report["groups"], "unexpected manifest updates")
        return
    remaining = set(names)
    for group in report["groups"]:
        require(group["name"] == "all (major)" and group["checked_files"] == ["Cargo.toml"], "Cargo group")
        for job in group["jobs"]:
            require(job["manager"] == "cargo" and job["workspace"] == ".", "Cargo job")
            for update in job["updates"]:
                dep = update["dep"]
                require(dep == dict(manager="cargo", datasource="crate", file="Cargo.toml",
                                    name=dep["name"], current="1.2.3")
                        and update["next"] == "2.0.0" and dep["name"] in remaining, "Cargo update")
                remaining.remove(dep["name"])
    require(not remaining, "Cargo updates missing")


def run(binary, data):
    return subprocess.run([str(binary), COMMAND], env={}, input=data,
                          capture_output=True, timeout=60)


def audit_pair(builds, cases, controls):
    reports = {}
    for index, (label, data, kind, names) in enumerate(cases):
        rows = []
        for binary in builds[::(1 if index % 2 == 0 else -1)]:
            result = run(binary, data)
            require(result.returncode == 0 and not result.stderr and 0 < len(result.stdout) <= LIMIT,
                    f"{label} positive exit/stdout")
            audit(load(result.stdout), kind, names)
            rows.append(hashlib.sha256(result.stdout).hexdigest())
        require(rows[0] == rows[1], f"{label} report drift")
        reports[label] = rows[0]
    rejected = {}
    for index, (label, data, reason) in enumerate(controls):
        rows = []
        for binary in builds[::(1 if index % 2 == 0 else -1)]:
            result = run(binary, data)
            require(result.returncode == 1 and not result.stdout and reason == result.stderr,
                    f"{label} denied exit/stdout/reason")
            rows.append((result.returncode, hashlib.sha256(result.stderr).hexdigest()))
        require(rows[0] == rows[1], f"{label} denial drift")
        rejected[label] = dict(exit=rows[0][0], stderr_sha256=rows[0][1])
    return reports, rejected


def measure(binary, data, expected):
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        fd = snapshot.fileno()
        result = subprocess.run([sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
                                 "--profile-usage", str(binary), COMMAND, str(LIMIT), str(fd)],
                                pass_fds=(fd,), env={}, stdin=subprocess.DEVNULL, capture_output=True,
                                timeout=90, check=True)
    require(not result.stderr, "launcher diagnostics")
    output = load(result.stdout)
    row, = output["rows"]
    require(row["report_sha256"] == expected and row["wall_ns"] > 0
            and row["child_max_rss_kib"] > 0 and row["child_cpu_seconds"] >= 0
            and abs(row["child_cpu_seconds"] - row["child_user_seconds"] - row["child_system_seconds"]) <= 1e-9
            and output["batch_wall_ns"] == row["wall_ns"] and row["report_bytes"] > 0, "measurement integrity")
    row["noop_child_peak_rss_kib"] = output["noop_child_peak_rss_kib"]
    return row


def summary(rows):
    return dict(samples=len(rows), median_wall_ms=median(row["wall_ns"] / 1e6 for row in rows),
                cpu_seconds=sum(row["child_cpu_seconds"] for row in rows),
                user_seconds=sum(row["child_user_seconds"] for row in rows),
                system_seconds=sum(row["child_system_seconds"] for row in rows),
                peak_rss_kib=max(row["child_max_rss_kib"] for row in rows))


def compare_pair(args):
    one, pre, pre_version = executable(args.baseline)
    two, post, post_version = executable(args.candidate)
    require((pre, post) == (args.baseline_digest, args.candidate_digest) and pre != post, "candidate identity")
    cases, controls = fixtures(args.count, args.noise, args.projects)
    reports, rejected = audit_pair((one, two), cases, controls)
    records = {"baseline": {case[0]: [] for case in cases}, "candidate": {case[0]: [] for case in cases}}
    for round_ in range(args.rounds):
        order = (("baseline", one), ("candidate", two))[::(1 if round_ % 2 == 0 else -1)]
        for i, (label, data, _, _) in enumerate(cases):
            # Opposite case parity to reduce fixed drift within each round.
            for side, binary in order[::(1 if i % 2 == 0 else -1)]:
                records[side][label].append(measure(binary, data, reports[label]))
    verify_executable(one, pre_version)
    verify_executable(two, post_version)
    return dict(schema=1, command=COMMAND, pins=dict(baseline=pre, candidate=post),
                fixture_size=dict(dependencies=args.count, noise_files=args.noise, nuget_projects=args.projects),
                fixtures=[dict(name=label, snapshot_sha256=hashlib.sha256(data).hexdigest(), report_sha256=reports[label])
                          for label, data, _, _ in cases], denied=rejected,
                reports={side: {label: summary(rows) for label, rows in group.items()} for side, group in records.items()},
                raw=records)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("baseline", "candidate"):
        parser.add_argument("--" + key, type=Path, required=True)
        parser.add_argument("--" + key + "-digest", required=True)
    parser.add_argument("--count", type=int, default=512)
    parser.add_argument("--noise", type=int, default=2048)
    parser.add_argument("--projects", type=int, default=32)
    parser.add_argument("--rounds", type=int, default=4)
    args = parser.parse_args()
    if not 2 <= args.rounds <= 12 or args.rounds % 2 != 0:
        parser.error("expected an even round count from 2 through 12")
    try:
        print(json.dumps(compare_pair(args), sort_keys=True, indent=2))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Paired literal guard benchmark failed\n")


if __name__ == "__main__":
    main()
