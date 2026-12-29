"""Compare Dockerfile ARG extraction and replacement templates on synthetic inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
from typing import NamedTuple

from compare import REVISION, load, require
from groups_oracle import verify


class Case(NamedTuple):
    image: str
    declaration: str
    current: str
    target: str
    stages: str
    references: int = 1
    newline: str = "\n"


CASES = (
    Case("node", "NODE_VERSION", "20.3.1", "20.4.0", "FROM node:${NODE_VERSION} AS build"),
    Case("registry.example:5000/org/app", "BASE_TAG", "2.04", "2.05",
         "FROM --platform=$BUILDPLATFORM registry.example:5000/org/app:$BASE_TAG", newline="\r\n"),
    Case("node", "TAG", "20-alpine", "22-alpine",
         "FROM node:$TAG AS build\nFROM node:${TAG}", references=2),
    Case("org/tool", "VERSION", "1.2.3.4-pre", "1.2.3.5-pre", "FROM org/tool:$VERSION"),
    Case("org/runtime", "RUNTIME_VERSION", "v1.2rc1", "v1.2rc2",
         "FROM org/runtime:${RUNTIME_VERSION}\nRUN echo v1.2rc1"),
)

# The upstream reader identifies the dependency even though changing the
# declaration would affect a second image or a use outside a FROM tag.
HELD = (
    ("ARG TAG=1.2\nFROM foo:$TAG\nFROM bar:$TAG\n", ["foo", "bar"]),
    ('ARG TAG=1.2\nFROM foo:$TAG\nRUN echo "$TAG"\n', ["foo"]),
)

PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/dockerfile/extract.ts';
import { compile } from './lib/util/template/index.ts';
const cases = JSON.parse(readFileSync(0, 'utf8'));
const rows = cases.map(([content, newValue]) => {
  const file = extractPackageFile(content, 'Dockerfile', {});
  return file.deps.map(dep => ({
    name: dep.depName, datasource: dep.datasource, current: dep.currentValue,
    before: dep.replaceString, after: compile(dep.autoReplaceStringTemplate, { newValue }),
    held: Boolean(dep.skipReason)
  }));
});
console.log(JSON.stringify({rows}));
"""


def snapshot(case):
    declaration = f"ARG {case.declaration}={case.current}{case.newline}"
    body = declaration + (case.stages + "\n").replace("\n", case.newline)
    return body, declaration


def run(binary, work, files, releases, *args):
    config = json.dumps(dict(versioning="docker", separateMajorMinor=False))
    body = json.dumps(dict(files=files, config=config, releases=releases)).encode()
    return subprocess.run([binary, *args], env={}, cwd=work, timeout=30, capture_output=True,
                          input=body)


def replay(root, binary):
    verify(root)
    inputs = [(snapshot(case)[0], case.target) for case in CASES]
    inputs.extend((source, "1.3") for source, _ in HELD)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(inputs).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    rows = load(proc.stdout)["rows"]
    require(len(rows) == len(inputs))
    path = "Dockerfile"
    with tempfile.TemporaryDirectory() as work:
        for case, refs in zip(CASES, rows[:len(CASES)], strict=True):
            source, before = snapshot(case)
            after = before.replace("=" + case.current, "=" + case.target)
            expected = dict(name=case.image, datasource="docker", current=case.current)
            require(refs == [dict(expected, before=before, after=after, held=False)] * case.references)
            files = {path: source}
            releases = {"docker:" + case.image: [case.target]}

            def invoke(*args):
                result = run(binary, work, files, releases, *args)
                result.check_returncode()
                return json.loads(result.stdout)

            dep = dict(expected, file=path, manager="dockerfile")
            require(invoke("extract") == [dep])
            plan = invoke("plan")
            require(plan["dependencies"] == 1 and not plan["warnings"])
            group, = plan["groups"]
            job, = group["jobs"]
            require(job["updates"] == [dict(dep=dep, next=case.target)])
            files = invoke("patch", group["name"])
            require(files == {path: source.replace(before, refs[0]["after"], 1)})
            require(invoke("extract") == [dict(dep, current=case.target)])
            again = invoke("plan")
            require(again["dependencies"] == 1 and not again["groups"] and not again["warnings"])
        for (source, images), refs in zip(HELD, rows[len(CASES):], strict=True):
            require(refs == [dict(name=name, datasource="docker", current="1.2", held=False,
                                  before="ARG TAG=1.2\n", after="ARG TAG=1.3\n") for name in images])
            result = run(binary, work, {path: source}, {}, "extract")
            require(result.returncode == 1 and not result.stdout)
    return dict(revision=REVISION, matched_files=len(CASES), references=sum(c.references for c in CASES),
                held_files=len(HELD))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Dockerfile reference verification failed")


if __name__ == "__main__":
    main()
