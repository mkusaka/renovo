"""Compare monthly Docker tag selection with pinned Renovate."""
import argparse
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
from typing import NamedTuple

from compare import require
from groups_oracle import verify
from semver_oracle import DOCKER_PROBE, probe
from upstream import REVISION


class Case(NamedTuple):
    name: str
    current: str
    releases: tuple[str, ...]
    upstream: str | None
    renovo: str | None
    strategy: str = "docker-calendar"


CASES = (
    Case("circli-pr75", "2022.08", ("2022.09",), "2022.09", "2022.09"),
    Case("circli-pr77", "2022.09", ("2022.10",), "2022.10", "2022.10"),
    Case("circli-pr212", "2023.03", ("2025.02",), "2025.02", "2025.02"),
    Case("rollover", "2022.12", ("2023.01",), "2023.01", "2023.01"),
    Case("different-shape", "2022.08", ("2022.09.0", "2022.09-slim"), None, None),
    Case("padding", "2022.08", ("2022.9",), "2022.9", None),
    Case("overlong", "2022.08", ("2022.8", "2022.09", "2022.010"), "2022.010", "2022.09"),
    Case("month-13", "2022.08", ("2022.13",), "2022.13", None),
    Case("month-00", "2022.08", ("2023.00",), "2023.00", None),
    Case("prefix", "2022.08", ("v2022.09",), "v2022.09", None),
    Case("prerelease", "2022.08", ("2022.09rc1",), "2022.09rc1", None),
    Case("four-parts", "1.2.3.4", ("1.2.3.5",), "1.2.3.5", "1.2.3.5", "docker"),
    Case("padded-triple", "01.02.03", ("01.02.04",), "01.02.04", "01.02.04", "docker"),
    Case("padded-target", "2.4", ("02.06",), "02.06", "02.06", "docker"),
    Case("four-suffix", "1.2.3.9-prod", ("1.2.3.010-prod", "1.2.3.11-Prod", "2.0.0-prod"),
         "1.2.3.010-prod", "1.2.3.010-prod", "docker"),
)


# Exercise every calendar input again with ordinary Docker semantics.
CASES += tuple(
    case._replace(name="docker-" + case.name, strategy="docker", renovo=case.upstream)
    for case in CASES if case.strategy == "docker-calendar"
)
CASES += tuple(
    Case(name, current, releases, expected, expected, "docker")
    for name, current, releases, expected in (
        ("drop-v", "v1.2", ("1.3",), "1.3"),
        ("add-V", "1.2", ("V1.3",), "V1.3"),
        ("change-prefix", "V2.2.01", ("v2.2.02",), "v2.2.02"),
        ("lexical-rc", "1.2rc1", ("1.2rc2", "1.2rc10"), "1.2rc2"),
        ("stabilize", "1.2rc1", ("1.2",), "1.2"),
        ("markers", "2.0", ("2.1beta2", "2.1alpha1", "2.1rc2"), "2.1rc2"),
        ("revision", "v1.2.3.4-prod", ("1.2.3.05-prod",), "1.2.3.05-prod"),
        ("flavor", "1.2-ubi", ("1.3.0-ubi", "1.3-UBI", "v1.3-ubi"), "v1.3-ubi"),
        ("equivalent", "1.2", ("01.02", "V1.2"), None),
        ("dash-rc", "2.1.3-rc1", ("2.1.4-rc2", "2.1.4-rc1"), "2.1.4-rc1"),
        ("short", "v2", ("03", "v04"), "v04"),
        ("rc-flavor", "1.2.3rc1-slim", ("1.2.3rc2-slim", "1.2.3rc3-alpine"), "1.2.3rc2-slim"),
        ("stable-first", "1.2", ("1.3-rc", "1.3rc1", "1.3"), "1.3"),
    )
)


def check(binary, case, work):
    path = "Dockerfile"
    image = "cimg/base"
    snapshot = dict(config=json.dumps(dict(versioning=case.strategy, separateMajorMinor=False,
                                           ignoreUnstable=False)),
                    files={path: f"FROM {image}:{case.current}\n"},
                    releases={f"docker:{image}": case.releases})

    def run(*args):
        result = subprocess.run([binary, *args], env={}, cwd=work, timeout=30, check=True,
                                input=json.dumps(snapshot).encode(), capture_output=True)
        return json.loads(result.stdout)

    report = run("plan")
    require(report["schema"] == 1 and not report["warnings"])
    require(report["dependencies"] == 1)
    if case.renovo is None:
        require(not report["groups"])
        return
    require(case.renovo in case.releases)
    group, = report["groups"]
    job, = group["jobs"]
    update, = job["updates"]
    require(update["dep"]["current"] == case.current and update["next"] == case.renovo)
    snapshot["files"] = run("patch", group["name"])
    require(snapshot["files"] == {path: f"FROM {image}:{case.renovo}\n"})
    again = run("plan")
    require(again["dependencies"] == 1 and not again["warnings"] and not again["groups"])


def replay(root, binary):
    verify(root)
    actual = probe(root, [(c.current, c.releases) for c in CASES], DOCKER_PROBE)
    require(actual == [case.upstream for case in CASES])
    differences = {}
    with tempfile.TemporaryDirectory() as work:
        for case in CASES:
            check(binary, case, work)
            if case.renovo != case.upstream:
                differences.setdefault(case.strategy, []).append(case.name)
    return dict(revision=REVISION, cases=len(CASES), expected_differences=differences,
                matches=sum(c.renovo == c.upstream for c in CASES))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        print("Docker calendar comparison failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
