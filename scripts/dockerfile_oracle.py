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

FRONTEND = "docker/dockerfile"
SKAFFOLD = "gcr.io/k8s-skaffold/skaffold"

STAGES = [
    "FROM node:20.1.0 AS build\nFROM alpine:3.18\nCOPY --from=build /output /target\n",
    "FROM node:20.1.0 AS build\nFROM scratch\nCOPY --from=build /output /target\n",
    "FROM node:20.1.0 AS build\nFROM build\nRUN echo done\n",
    "ARG NODE_VERSION=20.1.0\nFROM alpine:3.18 AS prepare\nFROM node:${NODE_VERSION}\n",
    "FROM node:20.1.0 AS a\nFROM node:20.1.0 AS b\nFROM alpine:3.18\nCOPY --from=0 /x /y\n",
    "FROM node:20.1.0 AS build\nFROM node:20.1.0\n",
    "FROM node:20.1.0 AS build\nCOPY --from=alpine:3.18 /x /y\n",
    "FROM node:20.1.0 AS build\nRUN --mount=from=alpine:3.18,target=/x echo x\n",
    # Exact examples from the pinned dockerfile/extract.spec.ts.
    "# syntax=docker/dockerfile:1.1.7\nFROM alpine:3.13.5\n",
    "FROM alpine:3.13.5\n# syntax=docker/dockerfile:1.1.7\n",
    "# syntax=docker/dockerfile:1.9.0\n",
    "FROM scratch\nCOPY --from=gcr.io/k8s-skaffold/skaffold:v0.11.0 /usr/bin/skaffold /usr/bin/skaffold\n",
    "FROM node:6.12.3 as frontend\n\n# comment\nENV foo=bar\nCOPY --from=frontend /usr/bin/node /usr/bin/node\n",
    "FROM node:6.12.3 as frontend\n\n# comment\nENV foo=bar\nCOPY --from=0 /usr/bin/node /usr/bin/node\n",
]

ROLES = [
    ("node", "alpine"), ("node",), ("node",), ("alpine", "node"),
    ("node", "node", "alpine"), ("node", "node"), ("node", "alpine"), ("node", "alpine"),
    (FRONTEND, "alpine"), ("alpine",), (FRONTEND,), (SKAFFOLD,), ("node",), ("node",),
]
PINS = {
    "node": {"20.1.0": "20.2.0", "6.12.3": "6.12.4"},
    "alpine": {"3.18": "3.19", "3.13.5": "3.13.6"},
    FRONTEND: {"1.1.7": "1.1.8", "1.9.0": "1.9.1"},
    SKAFFOLD: {"v0.11.0": "v0.11.1"},
}
RULES = [dict(matchDepTypes=["stage", "final", "syntax"], groupName="docker {{depType}}")]
PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/dockerfile/extract.ts';
import { compile } from './lib/util/template/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
const {cases,stages,packageRules} = JSON.parse(readFileSync(0, 'utf8'));
const rows = cases.map(([content, newValue]) => {
  const file = extractPackageFile(content, 'Dockerfile', {});
  return file.deps.map(dep => ({
    name: dep.depName, datasource: dep.datasource, current: dep.currentValue,
    before: dep.replaceString, after: compile(dep.autoReplaceStringTemplate, { newValue }),
    held: Boolean(dep.skipReason)
  }));
});
const roles=[];
for (const body of stages) {
  const file=extractPackageFile(body,'Dockerfile',{});
  const declarations=[];
  for (const dep of file.deps) {
    const p=await applyPackageRules({...dep,manager:'dockerfile',packageFile:'Dockerfile',packageRules});
    declarations.push([dep.depName,dep.currentValue,dep.depType,compile(p.groupName,p)]);
  }
  roles.push(declarations);
}
console.log(JSON.stringify({rows,roles}));
"""


def snapshot(case):
    declaration = f"ARG {case.declaration}={case.current}{case.newline}"
    body = declaration + (case.stages + "\n").replace("\n", case.newline)
    return body, declaration


def run(binary, work, files, releases, *args, typed=False):
    options = dict(versioning="docker", separateMajorMinor=False)
    if typed:
        options.update(groupSingleUpdates=True, packageRules=RULES)
    config = json.dumps(options)
    body = json.dumps(dict(files=files, config=config, releases=releases)).encode()
    return subprocess.run([binary, *args], env={}, cwd=work, timeout=30, capture_output=True,
                          input=body)


def check_roles(binary, work, roles):
    for index, (source, ordered, rows) in enumerate(zip(STAGES, ROLES, roles, strict=True)):
        groups = {}
        current, targets = {}, {}
        for image in ordered:
            pin, = [tag for tag in PINS[image] if f"{image}:{tag}" in source or f"={tag}\n" in source]
            current[image] = pin
            targets[image] = PINS[image][pin]
        require(len(rows) == len(ordered))
        for i, (name, row) in enumerate(zip(ordered, rows, strict=True)):
            kind = "final" if i == len(ordered) - 1 else "stage"
            if name == FRONTEND:
                kind = "syntax"
            label = "docker " + kind
            require(row == [name, current[name], kind, label])
            groups.setdefault(label, set()).add(name)
        files = {"Dockerfile": source}
        releases = {"docker:" + name: [targets[name]] for name in ordered}

        def invoke(*args):
            return run(binary, work, files, releases, *args, typed=True)

        result = invoke("plan")
        # A repeated identity cannot be split across stage and final roles.
        if index == 5:
            require(result.returncode == 1 and not result.stdout)
            continue
        result.check_returncode()
        report = load(result.stdout)
        require(not report["warnings"] and report["dependencies"] == len(set(ordered)))
        require(len(report["groups"]) == len(groups))
        for group in report["groups"]:
            name = group["name"]
            expected = source
            for image in groups.pop(name):
                expected = expected.replace(current[image], targets[image])
            patch = invoke("patch", name)
            patch.check_returncode()
            require(load(patch.stdout) == {"Dockerfile": expected})
        require(not groups)
        for image in ordered:
            source = source.replace(current[image], targets[image])
        files["Dockerfile"] = source
        again = invoke("plan")
        again.check_returncode()
        report = load(again.stdout)
        require(not report["warnings"] and not report["groups"])


def replay(root, binary):
    verify(root)
    inputs = [(snapshot(case)[0], case.target) for case in CASES]
    inputs.extend((source, "1.3") for source, _ in HELD)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(cases=inputs, stages=STAGES, packageRules=RULES)).encode(),
        capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    report = load(proc.stdout)
    rows = report["rows"]
    require(len(rows) == len(inputs))
    path = "Dockerfile"
    with tempfile.TemporaryDirectory() as work:
        check_roles(binary, work, report["roles"])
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
                held_files=len(HELD), typed_cases=len(STAGES) - 1, typed_held=1)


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
