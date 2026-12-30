"""Classify every dependency in the four reviewed Actions workflow fixtures."""
from collections import Counter
import hashlib
import json
import subprocess
import tempfile

from compare import require

HASHES = (
    "7af77e92196ef779870edd2fb4f9d01dece288c17b6deaf82e31c20cc155c3ed",
    "e344d569ccbfcbfc42d75e7b2a990479a1e82ab54233494aef735cfb930b5a39",
    "1bfdfd3b83e2d0698fe0d5c11ac901170507aef5906827ffc67cf473de74b201",
    "38e186bb3181468d78f608f775d5175e1be9ef0813d1c8ace8f3b3e6137f9ceb",
)
RUNNER = ("github-runner", "github-runners", "ubuntu", "latest", 0, "invalid-version")
CHECKOUT = "actions/checkout"


def sources(root):
    folder = root / "lib/modules/manager/github-actions/__fixtures__"
    files = []
    for index, digest in enumerate(HASHES, 1):
        name = f"workflow_{index}.yml"
        data = (folder / name).read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest)
        files.append((f".github/workflows/{name}", data.decode()))
    return files


def action(name, ref, size=0, source="github-tags"):
    return ("action", source, name, ref, size, None if ref else "unversioned-reference")


def images(role, name, version, size=0):
    return role, "docker", name, version, size, None


def inventory():
    # The pin may report multiple occurrences with a common name, and
    # skips still count. A digest size of zero means no commit or digest.
    first = [
        action("actions/bin", "master", source="github-digest"),
        images("docker", "replicated/dockerfilelint", None),
        action("actions/docker", "master", source="github-digest"),
        images("docker", "node", "6", 71),
        images("container", "node", "16-bullseye"),
        images("service", "redis", "5"),
        images("service", "postgres", "10"),
        images("container", "node", "16-bullseye"),
    ] + [RUNNER] * 6
    second = [
        action("actions/bin", "master", source="github-digest"),
        action("docker/setup-qemu-action", "v1.1.0", 40),
        action(CHECKOUT, "1.0.0"),
        action("docker/setup-qemu-action", None, 40),
        action("docker/build-push-action", "v2"),
        action(CHECKOUT, "v2.4.0", 40),
        action("actions-rs/toolchain", "v1.0.7", 40),
        action("actions-rs/cargo", "v1.0.3"),
    ] + [RUNNER] * 3
    third = [
        action("pascalgn/automerge-action", "v0.13.1"),
        action(CHECKOUT, "v2.3.5", 40),
        action(CHECKOUT, "v1"),
        action(CHECKOUT, "v1.1.2"),
        images("docker", "busybox", "1.37.0-glibc"),
    ] + [RUNNER] * 2
    labels = ["1.2.3", "1.2", "1", "v1.2.3", "v1.2", "v1"] + ["v2.1.0"] * 6
    fourth = [action(CHECKOUT, label, 40) for label in labels] + [
        action(CHECKOUT, "v2.1.0", 6),
        action(CHECKOUT, "some-ref-name", 6, "github-digest"),
        action(CHECKOUT, "01aecc#v2.1.0"),
        action(CHECKOUT, None, 40),
        action(CHECKOUT, "v2.1.0", 40),
        action(CHECKOUT, "v2.1.0", 40),
        action(CHECKOUT, None, 40),
        action("actions-runner-controller/execute-assert-arc-e2e", "actions-runner-controller-0.23.5",
               40, "github-digest"),
        action("grafana/writers-toolkit", "prettier/v2.0.1", 40, "github-digest"),
    ]
    return first, second, third, fourth


def verify_rows(rows):
    for actual, expected in zip(rows, inventory(), strict=True):
        require(Counter(map(tuple, actual)) == Counter(expected))


def require_mixed_hold(result):
    require(result.returncode == 1 and not result.stdout)
    require(result.stderr == b"renovo: manifest parsing failed\n")


def check_mixed_controls(binary, work, file, source):
    # A generic parse refusal is insufficient. Removing either conflicting
    # literal must recover all three surviving references.
    for removed, remaining in (("v1", "v1.1.2"), ("v1.1.2", "v1")):
        ref = f"actions/checkout@{removed}"
        lines = source.splitlines(keepends=True)
        retained = [line for line in lines if f"{ref} " not in line and f'{ref}"' not in line]
        require(len(retained) == len(lines) - 1)
        snapshot = dict(config="{}", files={file: "".join(retained)}, releases={})
        result = subprocess.run([binary, "extract"], input=json.dumps(snapshot).encode(), check=True,
                                cwd=work, env={}, timeout=30, capture_output=True)
        expected = [
            ("github-tags", "pascalgn/automerge-action", "v0.13.1"),
            ("github-tags", CHECKOUT, remaining),
            ("docker", "busybox", "1.37.0-glibc"),
        ]
        rows = json.loads(result.stdout)
        require(len(rows) == len(expected))
        for datasource, name, current in expected:
            require(dict(file=file, manager="github-actions", datasource=datasource,
                         name=name, current=current) in rows)


def compare(binary, fixtures, reference):
    verify_rows(reference)
    expected = (
        {"node": "16-bullseye", "redis": "5", "postgres": "10"},
        {CHECKOUT: "1.0.0", "docker/build-push-action": "v2", "actions-rs/cargo": "v1.0.3"},
        None,  # Conflicting literal checkout tags. Do not release a partial result.
        {},  # Neither SHA labels nor embedded '#' fragments are editable tags.
    )
    with tempfile.TemporaryDirectory() as work:
        for (file, source), active in zip(fixtures, expected, strict=True):
            datasource = "docker" if file.endswith("workflow_1.yml") else "github-tags"
            config = "{versioning:'docker'}" if datasource == "docker" else "{versioning:'loose'}"
            catalog = {f"{datasource}:{name}": [tag] for name, tag in (active or {}).items()}
            snapshot = dict(config=config, files={file: source}, releases=catalog)
            if active is None:
                check_mixed_controls(binary, work, file, source)
            for command in ("extract", "plan"):
                result = subprocess.run([binary, command], input=json.dumps(snapshot).encode(),
                                        cwd=work, env={}, timeout=30, capture_output=True)
                if active is None:
                    require_mixed_hold(result)
                    continue
                result.check_returncode()
                report = json.loads(result.stdout)
                if command == "extract":
                    require(report == [dict(file=file, name=name, current=tag, manager="github-actions",
                                            datasource=datasource) for name, tag in active.items()])
                else:
                    require(report["dependencies"] == len(active) and not report["warnings"] and not report["groups"])
    return dict(workflow_files=len(fixtures), upstream_rows=sum(map(len, reference)),
                mixed_workflow_holds=1, mixed_controls=2, editable_dependencies=6)
