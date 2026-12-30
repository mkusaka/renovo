"""Compare numeric image edits and holds on pinned Renovate Compose fixtures."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import textwrap

from compare import REVISION, require, unique
from groups_oracle import verify
from semver_oracle import probe

FILE = "docker-compose.yml"
PATHS = [FILE, "deploy/docker-compose.override.yml", "compose.prod.yaml"]
FIXTURES = {
    "1": "4a054b7970ede8d3f8218637baea3e8d15ebcb954e09b2aa50f5ec2064779a1d",
    "3": "8f71b282bc3090a441f9a2e9f21f412b1ea1f11d3e64bb97d6f01dd631d94c7d",
    "3-no-version": "ceeed53106d3265249238afc54ff1b835a5fbc845aae8548f2eb24a445477970",
}
PINS = {"node": ("10.0.0", "10.1.0"), "postgres": ("9.4.0", "9.4.1")}
CONTROLS = [
    "services:\n  local:\n    build: .\n    image: node:10.0.0\n",
    "local:\n  image: node:10.0.0\n  build:\n    context: .\n",
    'services:\n  local:\n    image: node:10.0.0\n    "bu\\u0069ld": ./local\n',
    "services:\n  local:\n    ? build\n    : ./local\n    image: node:10.0.0\n",
]
PROBE = """
import { readFileSync } from 'node:fs';
import { defaultConfig, extractPackageFile } from './lib/modules/manager/docker-compose/index.ts';
const [pattern] = defaultConfig.managerFilePatterns;
const matcher = new RegExp(pattern.slice(1,-1));
const inputs = JSON.parse(readFileSync(0,'utf8'));
const result = inputs.map(([file,source]) => {
  if (!matcher.test(file)) throw new Error('unexpected Compose path');
  const {deps} = extractPackageFile(source, file, {});
  return deps.map(d => [d.depName, d.datasource, d.currentValue, d.replaceString]);
});
console.log(JSON.stringify(result));
"""


def examples(spec):
    data = spec.read_bytes()
    require(hashlib.sha256(data).hexdigest() ==
            "e12bab42942aca9428a90fdcf9c359ee489d44a4820511e1705b792cfc922973")

    def example(test):
        section = data.decode().partition(f"it('{test}'")[2]
        body = section.partition("codeBlock`")[2].partition("`")[0]
        require(bool(body.strip()))
        return textwrap.dedent(body).strip()

    shared = example("extract images from fragments")
    require("image: debian:11" in shared and shared.count("<<: *shared_settings") == 2)
    empty = example("ignores an x- extension that carries no image")
    modern = example("ignores an x- extension of a modern file that carries no image")
    reset = example("extracts can parse yaml tags for version 3")
    template = example("extracts image of templated compose file")
    require("!reset" in reset and "{{" in template)
    inherited = empty.replace("x-no-image:", "x-no-image: &common") + (
        "\nservices:\n  web:\n    <<: *common\n    image: node:10.0.0"
        "\n  db:\n    image: postgres:9.4.0\n    <<: *common")
    require("&common" in inherited)
    restart = inherited.replace("command: echo hello", "restart: always")
    require(restart != inherited)
    with_restart = shared.replace("  image: debian:11", "  restart: always\n  image: debian:11")
    return shared, {
        empty: [],
        modern: [("node", "10.0.0", "10.1.0")],
        reset: [("node", "20.0.0", "20.0.1")],
        template: [("quay.io/nginx", "0.0.1", "0.0.2")],
        inherited: [("node", *PINS["node"]), ("postgres", *PINS["postgres"])],
        restart: [("node", *PINS["node"]), ("postgres", *PINS["postgres"])],
        with_restart: [("debian", "11", "12")],
    }


def non_numeric(rows):
    # Check the identity and spelling of each held reference, including
    # policy labels and the unresolved two-variable expression.
    require([row for row in rows if row[0] not in PINS] == [
        ["quay.io/something/redis", "docker", "alpine", "quay.io/something/redis:alpine"],
        ["dockersamples/examplevotingapp_vote", "docker", "before", "dockersamples/examplevotingapp_vote:before"],
        ["dockersamples/examplevotingapp_result", "docker", "before", "dockersamples/examplevotingapp_result:before"],
        ["dockersamples/examplevotingapp_worker", "docker", None, "dockersamples/examplevotingapp_worker"],
        ["dockersamples/visualizer", "docker", "stable", "dockersamples/visualizer:stable"],
        [None, "docker", None, "${IMAGE:-synkodevelopers/edplugins}:${TAG:-latest}"],
    ])


def defaults(folder):
    data = (folder / "docker-compose.3-default-val.yml").read_bytes()
    require(hashlib.sha256(data).hexdigest() ==
            "ef29c26c3824d87b4bea3f4078ad8a8fa5c4616ba07946043f48f7294c675791")
    pinned = data.decode()
    plain = pinned.replace("@sha256:abcd", "")
    expression = "${REDIS_IMAGE:-redis:5.0.0}"
    require(expression in plain and pinned != plain)
    quoted = plain.replace(expression, f'"{expression}"')
    return [pinned, plain, quoted]


def replay(root, binary, mark=lambda _code: None):
    verify(root)
    folder = root / "lib/modules/manager/docker-compose/__fixtures__"
    sources = []
    for key, digest in FIXTURES.items():
        data = (folder / f"docker-compose.{key}.yml").read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest)
        sources.append(data.decode())
    # Add a second worker using the same tag and give the local build
    # that tag too. Only the first two declarations should change.
    duplicate = sources[-1].replace(
        "  worker:\n", "  secondary:\n    image: node:10.0.0\n  worker:\n")
    duplicate = duplicate.replace("image: app-local-debug", "image: node:10.0.0")
    require(duplicate.count("node:10.0.0") == 3)
    shared, inline = examples(folder.parent / "extract.spec.ts")
    mixed = shared + "\n  db:\n    image: 'postgres:9.4.0'\n"
    fragments = [shared, mixed, mixed.replace("postgres:9.4.0", "debian:11")]
    fallbacks = defaults(folder)
    debian = ("debian", "11", "12")
    inline.update({shared: [debian], mixed: [debian, ("postgres", *PINS["postgres"])],
                   fragments[-1]: [debian, debian]})
    for source in fallbacks[1:]:
        inline[source] = [("redis", "5.0.0", "5.0.1")]
    require(len(inline) == 12)
    sources.extend([duplicate, *CONTROLS, fallbacks[0], *inline])
    require(len(sources) == len(set(sources)) == 21)
    paths = PATHS + [FILE] * (len(sources) - len(PATHS))
    inputs = list(zip(paths, sources, strict=True))
    mark(11)
    reference = probe(root, inputs, PROBE)
    require(len(reference) == len(inputs))
    releases = {"docker:" + name: [target] for name, (_, target) in PINS.items()}
    releases["docker:redis"] = ["5.0.1"]
    options = dict(versioning="docker", groupName="services", groupSingleUpdates=True, separateMajorMinor=False)
    with tempfile.TemporaryDirectory() as work:
        for index, ((path, source), rows) in enumerate(zip(inputs, reference, strict=True)):
            # Only a fixed synthetic case number crosses the CI log boundary.
            mark(20 + index)
            snapshot = dict(config=json.dumps(options), files={path: source}, releases=releases)

            def run(*args):
                result = subprocess.run([binary, *args], env={}, cwd=work, timeout=30, check=True,
                                        input=json.dumps(snapshot).encode(), capture_output=True)
                return json.loads(result.stdout, object_pairs_hook=unique)

            if source in inline:
                snapshot["releases"] = {"docker:" + name: [new] for name, _, new in inline[source]}
            extracted = run("extract")
            report = run("plan")
            require(not report["warnings"] and report["dependencies"] == len(extracted))
            if source == fallbacks[0]:
                # A tag-only patch would leave this digest stale.
                require(rows == [["redis", "docker", "5.0.0", "redis:5.0.0@sha256:abcd"]])
                require(not extracted and not report["groups"])
                continue
            if source in inline:
                wanted = inline[source]
                # The pinned extractor visits services before x-* extensions.
                # Renovo instead walks physical declarations in source order.
                service_first = wanted[::-1] if source in fragments[1:] else wanted
                require(rows == [[name, "docker", old, f"{name}:{old}"]
                                 for name, old, _ in service_first])
                require(extracted == [dict(manager="docker-compose", datasource="docker",
                                           file=path, name=name, current=old)
                                      for name, old, _ in wanted])
                if not wanted:
                    require(not report["groups"])
                    continue
                group, = report["groups"]
                snapshot["files"] = run("patch", group["name"])
                expected = source
                for name, old, new in wanted:
                    expected = expected.replace(f"{name}:{old}", f"{name}:{new}", 1)
                require(snapshot["files"] == {path: expected})
                again = run("plan")
                require(again["dependencies"] == len(rows) and not again["warnings"] and not again["groups"])
                continue
            if index > len(FIXTURES):
                require(rows == extracted == [] and not report["groups"])
                continue
            # Six additional upstream records describe variables, untagged
            # references or labels. Keep all their original bytes.
            repeated = index == len(FIXTURES)
            require(len(rows) == 8 + int(repeated))
            non_numeric(rows)
            names = ["node", "node", "postgres"] if repeated else list(PINS)
            literal = [row for row in rows if row[0] in PINS]
            require(literal == [[name, "docker", PINS[name][0], f"{name}:{PINS[name][0]}"]
                                for name in names])
            require(extracted == [dict(manager="docker-compose", datasource=kind,
                                       file=path, name=name, current=old)
                                  for name, kind, old, _ in literal])
            group, = report["groups"]
            require(sum(len(job["updates"]) for job in group["jobs"]) == len(PINS))
            expected = source
            for name, _, _, before in literal:
                expected = expected.replace(before, f"{name}:{PINS[name][1]}", 1)
            snapshot["files"] = run("patch", group["name"])
            require(snapshot["files"] == {path: expected})
            again = run("plan")
            require(again["dependencies"] == len(names) and not again["warnings"] and not again["groups"])
    return dict(revision=REVISION, files=len(FIXTURES), numeric_edits=6,
                additional_reference_rows=18, repeated_service_edits=3,
                local_build_controls=len(CONTROLS), shared_fragments=len(fragments) + 3, inline_examples=4,
                default_image_edits=len(fallbacks) - 1, held_default_digests=1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    stage = 10

    def record(code):
        global stage
        stage = code

    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True), record), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(stage, "Compose reference comparison failed\n")
