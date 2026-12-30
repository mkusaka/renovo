"""Compare Dockerfile ARG extraction and replacement templates on synthetic inputs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
from typing import NamedTuple

from compare import REVISION, load, require, unique
from groups_oracle import verify


class Case(NamedTuple):
    image: str
    declaration: str
    current: str
    target: str
    stages: str
    references: int = 1
    newline: str = "\n"
    quote: str = ""
    whole: bool = False
    self_default: bool = False
    escape: str = ""


VARIANT = Case("rust", "VARIANT", "1.60.0-bullseye", "1.61.0-bullseye",
               "FROM\trust:${VARIANT}", quote='"')

CASES = (
    VARIANT,
    Case("node", "IMAGE", "20", "22", "FROM $IMAGE", whole=True),
    Case("node", "IMAGE_VERSION", "20", "22", "FROM $IMAGE_VERSION AS build",
         whole=True, self_default=True),
    Case("node", "BASE", "20", "22", "FROM $BASE", quote='"', whole=True, self_default=True),
    Case("nginx", "base", "1.19", "1.20", "FROM $base as stage1", whole=True),
    Case("nginx", "BASE", "1.19", "1.20", "FROM ${BASE} AS stage1", whole=True),
    Case("alpine", "IMAGE_VERSION", "3.15.4", "3.15.5", "FROM $IMAGE_VERSION AS stage1", whole=True),
    Case("nginx", "nginx_version", "1.18.0-alpine", "1.18.1-alpine",
         "FROM --platform=linux/amd64 ${nginx_version} as final", quote='"', whole=True),
    Case("node", "image", "20", "22", "FROM ${image} AS runtime", whole=True),
    Case("node", "base_image", "20", "22", "FROM ${base_image} AS runtime", whole=True),
    Case("node", "node_version", "20", "22", "FROM node:${node_version} AS runtime"),
    Case("registry.example:5000/org/app", "BASE_IMAGE", "2.04", "2.05",
         "FROM --platform=$BUILDPLATFORM ${BASE_IMAGE} AS tools", quote="'", whole=True),
    Case("node", "TAG", "20", "22", "FROM node:$TAG", quote="'"),
    Case("node", "TAG", "20", "22", "FROM \\\n  node:$TAG", newline="\r\n"),
    Case("node", "TAG", "20", "22", "FROM --platform=$BUILDPLATFORM \\\n  node:${TAG} AS build", quote="'"),
    Case("node", "TAG", "20", "22", "FROM \\\n  # TAG\n  \\\n  node:$TAG", newline="\r\n"),
    Case("node", "IMAGE", "20", "22", "FROM --platform=$BUILDPLATFORM \\\n# build\n  $IMAGE AS build", whole=True),
    Case("node", "IMAGE", "20", "22", "FROM --platform=$BUILDPLATFORM `\n # keep\n $IMAGE AS base",
         quote='"', whole=True, escape="`"),
    Case("node", "TAG", "20", "22", "FROM \\\n node:$TAG", escape="\\"),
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
    "FROM node:20.1.0 AS build\nFROM --platform=$BUILDPLATFORM build AS tools\nFROM tools\n",
    "FROM node:20.1.0 AS build\nFROM --platform=linux/arm64 scratch AS runtime\nCOPY --from=build /x /y\n",
    "FROM node:20.1.0 AS build\nFROM --platform=${TARGETPLATFORM} build\nFROM alpine:3.18\n",
    "FROM node:20.1.0 AS build\r\nRUN --mount=type=cache,target=/root/.npm npm ci\r\nFROM alpine:3.18\r\n",
    # Exact examples from the pinned dockerfile/extract.spec.ts.
    "# syntax=docker/dockerfile:1.1.7\nFROM alpine:3.13.5\n",
    "FROM alpine:3.13.5\n# syntax=docker/dockerfile:1.1.7\n",
    "# syntax=docker/dockerfile:1.9.0\n",
    "FROM scratch\nCOPY --from=gcr.io/k8s-skaffold/skaffold:v0.11.0 /usr/bin/skaffold /usr/bin/skaffold\n",
    "FROM node:6.12.3 as frontend\n\n# comment\nENV foo=bar\nCOPY --from=frontend /usr/bin/node /usr/bin/node\n",
    "FROM node:6.12.3 as frontend\n\n# comment\nENV foo=bar\nCOPY --from=0 /usr/bin/node /usr/bin/node\n",
    "FROM \\ \nnginx:1.20\n",
    "\ufeffFROM node:6.12.3 as frontend\n\n",
    'ARG\tVARIANT="1.60.0-bullseye" \nFROM\trust:${VARIANT}\n',
]

ROLES = [
    ("node", "alpine"), ("node",), ("node",), ("alpine", "node"),
    ("node", "node", "alpine"), ("node", "node"), ("node", "alpine"), ("node", "alpine"),
    ("node",), ("node",), ("node", "alpine"),
    ("node", "alpine"),
    (FRONTEND, "alpine"), ("alpine",), (FRONTEND,), (SKAFFOLD,), ("node",), ("node",),
    ("nginx",), ("node",), ("rust",),
]
PINS = {
    "nginx": {"1.20": "1.21"},
    "rust": {"1.60.0-bullseye": "1.61.0-bullseye"},
    "node": {"20.1.0": "20.2.0", "6.12.3": "6.12.4"},
    "alpine": {"3.18": "3.19", "3.13.5": "3.13.6"},
    FRONTEND: {"1.1.7": "1.1.8", "1.9.0": "1.9.1"},
    SKAFFOLD: {"v0.11.0": "v0.11.1"},
}
RULES = [dict(matchDepTypes=["stage", "final", "syntax"], groupName="docker {{depType}}")]
FALLBACK_ERROR = ("Parse error on line 1:\n...}@{{newDigest}}{{/if}}}\n"
                  "-----------------------^\nExpecting 'CLOSE', got 'CLOSE_UNESCAPED'")

PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/dockerfile/extract.ts';
import { compile } from './lib/util/template/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
const {cases,stages,packageRules,fixture,extra,fallbackError} = JSON.parse(readFileSync(0, 'utf8'));
function replacement(dep, newValue) {
  const template = dep.autoReplaceStringTemplate;
  try {
    return compile(template, { newValue });
  } catch (error) {
    // The final Docker brace touches a Handlebars closing block. Record
    // only this exact pinned parser difference, never a generic error.
    if (template === 'ARG IMAGE_VERSION=${IMAGE_VERSION:-node:{{#if newValue}}{{newValue}}{{/if}}{{#if newDigest}}@{{newDigest}}{{/if}}}\\n'
        && error?.message === fallbackError) return null;
    throw error;
  }
}
const rows = cases.map(([content, newValue]) => {
  const file = extractPackageFile(content, 'Dockerfile', {});
  return file.deps.map(dep => ({
    name: dep.depName, datasource: dep.datasource, current: dep.currentValue,
    before: dep.replaceString, after: replacement(dep, newValue),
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
const pinned = extractPackageFile(fixture, '1.Dockerfile', {}).deps
  .filter(dep => dep.datasource === 'docker')
  .map(d => [d.depName, d.currentValue, d.depType, d.currentDigest]);
const additional=extra.map((source,i)=>extractPackageFile(source,(i+2)+'.Dockerfile',{}).deps
  .map(d=>[d.depName,d.currentValue,d.depType,Boolean(d.currentDigest)]));
console.log(JSON.stringify({rows,roles,pinned,additional}));
"""


def snapshot(case):
    value = case.image + ":" + case.current if case.whole else case.current
    if case.self_default:
        fallback = "$" + "{" + case.declaration + ":-" + case.quote + value + case.quote + "}"
        declaration = f"ARG {case.declaration}={fallback}{case.newline}"
    elif case.quote == "'":
        declaration = f"ARG {case.declaration}='{value}'{case.newline}"
    elif case.quote:
        declaration = f'ARG\t{case.declaration}="{value}" {case.newline}'
    else:
        declaration = f"ARG {case.declaration}={value}{case.newline}"
    body = declaration + (case.stages + "\n").replace("\n", case.newline)
    if case.escape:
        body = f"# escape={case.escape}{case.newline}" + body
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
            pin, = [tag for tag in PINS[image]
                    if f"{image}:{tag}" in source or f"={tag}\n" in source or f'="{tag}"' in source]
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
            require(result.stderr == b"renovo: invalid or unsupported config\n")
            # This is a role conflict, not a failure to parse the file.
            plain = run(binary, work, files, releases, "extract")
            plain.check_returncode()
            require(json.loads(plain.stdout, object_pairs_hook=unique) == [
                dict(file="Dockerfile", manager="dockerfile", datasource="docker",
                     name="node", current="20.1.0")
            ])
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


def check_fixture(binary, work, source, rows):
    name = "buildkite/puppeteer"
    digest = "sha256:d743b4141b02fcfb8beb68f92b4cd164f60ee457bf2d053f36785bf86de16b0d"
    require(rows == [["node", "8.11.3-alpine", "stage", digest], [name, "1.1.1", "final", None]])
    path = "1.Dockerfile"
    releases = {"docker:" + name: ["1.1.2"], "docker:node": ["8.11.4-alpine"]}
    files = {path: source}

    def invoke(*args):
        result = run(binary, work, files, releases, *args)
        result.check_returncode()
        return json.loads(result.stdout, object_pairs_hook=unique)

    require(invoke("extract") == [dict(manager="dockerfile", name=name, datasource="docker",
                                       file=path, current="1.1.1")])
    report = invoke("plan")
    require(report["dependencies"] == 1 and not report["warnings"])
    group, = report["groups"]
    files = invoke("patch", group["name"])
    require(files == {path: source.replace("puppeteer:1.1.1", "puppeteer:1.1.2")})
    again = invoke("plan")
    require(again["dependencies"] == 1 and not again["warnings"] and not again["groups"])


# The other pinned Dockerfiles mix unversioned references, digest pins
# and multiline ARG declarations. Check every upstream observation and
# require all unsupported references to stay byte-identical.
EXTRA = (
    "7f5559f890d389f141940825adb715341855660afea106f873dc903745216b3c",
    "37b4ce57d9eada32ba7f9a985c66967ff73ed4984ce34042fb5093bffca8ff19",
    "ec3d369ddfeb6deee69a626bf06f939b6f1a408a7f8ee623ab9bb05c64278990",
)


def additional_inputs(folder):
    bodies = []
    for index, digest in enumerate(EXTRA, 2):
        data = (folder / "__fixtures__" / f"{index}.Dockerfile").read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest)
        bodies.append(data.decode())
    return bodies


def check_additional(binary, work, bodies, rows):
    require(rows == [
        [[f"image{i}", "1.0.0" if i in (2, 7) else None, "final" if i == 13 else "stage",
          i in (2, 7)] for i in (1, 2, 4, 5, 6, 7, 11, 12, 13)],
        [["alpine", "3.15.4", "stage", False], ["nginx", "1.18.0-alpine", "final", True]],
        [[FRONTEND, "1", "syntax", False], ["alpine", "3.15.4", "stage", False],
         ["nginx", "18.04", "stage", True], ["image5", None, "stage", False],
         ["image12", None, "final", False]],
    ])
    for index, (source, upstream) in enumerate(zip(bodies, rows, strict=True), 2):
        path = f"{index}.Dockerfile"
        files = {path: source}
        releases = {"docker:" + name: ["2", "4.0.0", "1.19.0-alpine", "20.04"]
                    for name, *_ in upstream}

        def invoke(*args):
            result = run(binary, work, files, releases, *args)
            result.check_returncode()
            return json.loads(result.stdout, object_pairs_hook=unique)

        expected = []
        if index == 3:
            expected = [dict(manager="dockerfile", name="alpine", datasource="docker",
                             file=path, current="3.15.4")]
            releases["docker:alpine"] = ["3.15.5"]
        elif index == 4:
            expected = [dict(manager="dockerfile", name=FRONTEND, datasource="docker",
                             file=path, current="1")]
        require(invoke("extract") == expected)
        plan = invoke("plan")
        require(plan["dependencies"] == len(expected) and not plan["warnings"])
        if not expected:
            require(not plan["groups"])
            continue
        group, = plan["groups"]
        files = invoke("patch", group["name"])
        old, new = ("alpine:3.15.4", "alpine:3.15.5") if index == 3 else (FRONTEND + ":1", FRONTEND + ":2")
        require(files == {path: source.replace(old, new, 1)})
        again = invoke("plan")
        require(again["dependencies"] == 1 and not again["warnings"] and not again["groups"])


def pinned_inputs(folder):
    # groups_oracle.verify covers production TypeScript. Bind its excluded
    # test sources too before treating an inline example as an upstream case.
    spec = (folder / "extract.spec.ts").read_bytes()
    require(hashlib.sha256(spec).hexdigest() ==
            "d308fc1891020135caf72ec78fba2b7b5f11aea11085e8f45e78cacfa14889f2")
    combined = spec.decode().replace("' + '", "")
    for body in STAGES[12:]:
        literal = json.dumps(body)[1:-1].replace(r'\"', '"').replace(r'\ufeff', r'\uFEFF')
        require("'" + literal + "'" in combined)
    data = (folder / "__fixtures__/1.Dockerfile").read_bytes()
    require(hashlib.sha256(data).hexdigest() ==
            "d82da23404f8b3324b0e74e27ff5b1a0abe5f75faf179054ab4efc418752e37e")
    return data.decode()


PHASE = (0, 0)


def compare_template(case, refs):
    _, before = snapshot(case)
    after = before.replace(case.current, case.target)
    unquoted = case.self_default and not case.quote
    row = dict(name=case.image, datasource="docker", current=case.current, before=before,
               after=None if unquoted else after, held=False)
    require(refs == [row] * case.references)
    return after, unquoted


def replay(root, binary):
    global PHASE
    verify(root)
    folder = root / "lib/modules/manager/dockerfile"
    fixture = pinned_inputs(folder)
    extra = additional_inputs(folder)
    require(snapshot(VARIANT)[0] == STAGES[-1])
    inputs = [(snapshot(case)[0], case.target) for case in CASES]
    inputs.extend((source, "1.3") for source, _ in HELD)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(cases=inputs, stages=STAGES, packageRules=RULES, fixture=fixture, extra=extra,
                                      fallbackError=FALLBACK_ERROR)).encode(),
        capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    PHASE = (1, 0)
    report = load(proc.stdout)
    rows = report["rows"]
    require(len(rows) == len(inputs))
    path = "Dockerfile"
    with tempfile.TemporaryDirectory() as work:
        check_roles(binary, work, report["roles"])
        PHASE = (2, 0)
        check_fixture(binary, work, fixture, report["pinned"])
        PHASE = (3, 0)
        check_additional(binary, work, extra, report["additional"])
        differences = 0
        for index, (case, refs) in enumerate(zip(CASES, rows[:len(CASES)], strict=True)):
            PHASE = (4, index)
            source, before = snapshot(case)
            after, unquoted = compare_template(case, refs)
            expected = dict(name=case.image, datasource="docker", current=case.current)
            differences += int(unquoted)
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
            require(files == {path: source.replace(before, after, 1)})
            require(invoke("extract") == [dict(dep, current=case.target)])
            again = invoke("plan")
            require(again["dependencies"] == 1 and not again["groups"] and not again["warnings"])
        PHASE = (5, 0)
        require(differences == 1)
        for (source, images), refs in zip(HELD, rows[len(CASES):], strict=True):
            require(refs == [dict(name=name, datasource="docker", current="1.2", held=False,
                                  before="ARG TAG=1.2\n", after="ARG TAG=1.3\n") for name in images])
            result = run(binary, work, {path: source}, {}, "extract")
            require(result.returncode == 1 and not result.stdout)
            require(result.stderr == b"renovo: manifest parsing failed\n")
    return dict(revision=REVISION, matched_files=len(CASES) - differences, template_differences=differences,
                references=sum(c.references for c in CASES),
                held_files=len(HELD), typed_cases=len(STAGES) - 1, typed_held=1,
                fixture_edits=3, fixture_digest_holds=5, pinned_examples=len(STAGES[12:]),
                fixture_files=1 + len(extra), fixture_multiline_arg_holds=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, tarfile.TarError):
        print(f"dockerfile_oracle.py: phase {PHASE[0]} case {PHASE[1]}")
        sys.exit("Dockerfile reference verification failed")


if __name__ == "__main__":
    main()
