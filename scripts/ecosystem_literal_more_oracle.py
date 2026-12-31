#!/usr/bin/env python3
"""Compare bounded stable literal profiles with the pinned upstream lookup."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from ecosystem_literal_oracle import CASES, PROBE
from groups_oracle import verify

class ComparisonError(ValueError):
    def __init__(self, phase, case):
        super().__init__("bounded literal comparison failed")
        self.phase = phase
        self.case = case


KINDS = (
    ("cargo", "crate", "cargo", "fixture"),
    ("bundler", "rubygems", "ruby", "fixture"),
    ("pip_requirements", "pypi", "pep440", "fixture"),
    ("maven", "maven", "maven", "example:fixture"),
    ("gradle", "maven", "gradle", "example:fixture"),
    ("github-actions", "github-tags", "github-actions", "example/fixture"),
)


def rows():
    for manager, datasource, versioning, name in KINDS:
        prefix = "v" if versioning == "github-actions" else ""
        for current, releases, expected in CASES:
            if versioning == "cargo" and current.startswith("1."):
                expected = [v for v in expected if v.startswith("2.")]
            yield manager, datasource, versioning, name, prefix + current, [
                prefix + v for v in releases], [prefix + v for v in expected]
    for prefix in ("", "="):
        for current, releases, bare, pinned in (
            ("0.0.3", ["0.0.4", "0.1.0", "1.0.0"], ["0.1.0", "1.0.0"], ["0.1.0", "1.0.0"]),
            ("0.2.3", ["0.2.4", "0.3.0", "1.0.0"], ["0.3.0", "1.0.0"], ["0.3.0", "1.0.0"]),
            ("1.2.3", ["1.2.4", "1.3.0"], [], ["1.3.0"]),
            ("1.2.3", ["1.2.4", "1.3.0", "2.0.0"], ["2.0.0"], ["1.3.0", "2.0.0"]),
        ):
            yield "cargo", "crate", "cargo", "fixture", prefix + current, releases, [
                prefix + v for v in (pinned if prefix else bare)]
    # The ordinary Go datasource defaults to semver at the reference.
    # These explicit gomod cases keep its chosen module-path major valid.
    for name, current, releases, expected in (
        ("example.com/fixture", "v1.2.3", ["v1.2.4", "v1.3.0"], ["v1.3.0"]),
        ("example.com/fixture/v2", "v2.2.3", ["v2.2.4", "v2.3.0"], ["v2.3.0"]),
        ("example.com/fixture", "v1.2.3", [], []),
        ("example.com/fixture", "v1.2.3", ["v1.2.2"], []),
    ):
        yield "gomod", "go", "gomod", name, current, releases, expected


# The first Maven row was the hosted discrepancy: downstream POM status
# matters even though the release list is fixture-provided. These additional
# controls exercise the pinned postprocessor, not a mock return of its decision.
POM_CONTROLS = tuple(
    (("maven", "maven", "maven", "example:fixture", "1.2.3",
      ["1.2.3", "1.2.4", "1.3.0", "2.0.0"], status), expected)
    for status, expected in ((200, ["1.3.0", "2.0.0"]), (404, []), (403, ["1.3.0", "2.0.0"]))
)


def capture(root):
    base = [[sorted(row[-1]), int(not row[-2])] for row in rows()]
    expected = base + [[sorted(expected), 0] for _, expected in POM_CONTROLS]
    inputs = [list(row[:-1]) for row in rows()] + [list(row) for row, _ in POM_CONTROLS]
    try:
        verify(root)
        with TemporaryDirectory() as home:
            result = subprocess.run(
                ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
                 "--input-type=module", "-e", PROBE], cwd=root,
                env={"PATH": os.environ["PATH"], "HOME": home, "LOG_LEVEL": "fatal",
                     "RENOVATE_X_IGNORE_RE2": "true"},
                input=json.dumps(inputs).encode(),
                capture_output=True, check=True, timeout=150)
        observed = load(result.stdout)
        require(len(base) == 54 and len(POM_CONTROLS) == 3 and set(observed) == {"rows"}
                and isinstance(observed["rows"], list)
                and len(observed["rows"]) == len(expected))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        raise ComparisonError(1, 0) from None
    for case, (left, right) in enumerate(zip(expected, observed["rows"], strict=True), 1):
        if left != right:
            raise ComparisonError(1, case)
    return len(base)


def manifest(versioning, name, current):
    if versioning == "cargo":
        return {"Cargo.toml": f'[dependencies]\nfixture = "{current}"\n'}
    if versioning == "ruby":
        return {"Gemfile": f"gem 'fixture', '{current}'\n"}
    if versioning == "pep440":
        return {"requirements.txt": f'fixture=={current}\n'}
    if versioning == "maven":
        return {"pom.xml": '<project><dependencies><dependency><groupId>example</groupId>'
                '<artifactId>fixture</artifactId><version>' + current
                + '</version></dependency></dependencies></project>\n'}
    if versioning == "gradle":
        return {"build.gradle": "dependencies {\n  implementation 'example:fixture:"
                + current + "'\n}\n"}
    if versioning == "github-actions":
        return {".github/workflows/fixture.yml": "jobs:\n  demo:\n    steps:\n"
                f"      - uses: {name}@{current}\n"}
    require(versioning == "gomod")
    return {"go.mod": f"require {name} {current}\n"}


def replay(binary):
    count = 0
    for manager, datasource, versioning, name, current, releases, expected in rows():
        profiles = [("plan-evidence", {"versioning": versioning})]
        if versioning != "gomod":
            profiles.append(("plan-renovate-defaults", {}))
        for command, config in profiles:
            count += 1
            try:
                snapshot = dict(config=json.dumps(config), files=manifest(versioning, name, current),
                                releases={datasource + ":" + name: releases})
                proc = subprocess.run([binary, command], env={}, input=json.dumps(snapshot).encode(),
                                      capture_output=True, check=True, timeout=30)
                require(not proc.stderr)
                report = load(proc.stdout)
                require(report["dependencies"] == 1 and report["complete"] == bool(releases))
                updates = [u for group in report["groups"] for job in group["jobs"]
                           for u in job["updates"]]
                require(all(u["dep"]["manager"] == manager and u["dep"]["name"] == name and
                            u["dep"]["current"] == current for u in updates))
                require(sorted(u["next"] for u in updates) == sorted(expected))
                require(len(report["warnings"]) == int(not releases))
            except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                raise ComparisonError(2, count) from None
    if count != 104:
        raise ComparisonError(2, 0)
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path)
    args = parser.parse_args()
    try:
        result = dict(revision=REVISION, upstream=capture(args.root.resolve(strict=True)),
                      maven_pom_controls=len(POM_CONTROLS))
        if args.binary:
            result["native"] = replay(args.binary.resolve(strict=True))
        print(json.dumps(result))
    except ComparisonError as error:
        print(f"ecosystem_literal_more_oracle.py: phase {error.phase} case {error.case}")
        parser.exit(1, "Additional literal ecosystem versioning comparison failed\n")
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Additional literal ecosystem versioning comparison failed\n")


if __name__ == "__main__":
    main()
