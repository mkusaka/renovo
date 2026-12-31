"""Compare calendar tags, numeric bounds and Docker marker ordering with pinned Renovate."""
import argparse
import json
from pathlib import Path
import random
import subprocess
import tarfile
import tempfile
from typing import NamedTuple

from compare import require
from groups_oracle import verify
from semver_oracle import DOCKER_PROBE, probe
from upstream import REVISION

QUAY_PROBE = """
import { readFileSync } from 'node:fs';
import { QuayTagsResponse } from './lib/modules/datasource/docker/schema.ts';
const pages = JSON.parse(readFileSync(0, 'utf8'));
console.log(JSON.stringify(pages.map(page => {
  const parsed = QuayTagsResponse.parse(page);
  return [parsed.tags.map(tag => tag.name), parsed.has_additional];
})));
"""

FILTER_PROBE = """
import { readFileSync } from 'node:fs';
import docker from './lib/modules/versioning/docker/index.ts';
import { filterVersions } from './lib/workers/repository/process/lookup/filter.ts';
const cases = JSON.parse(readFileSync(0, 'utf8'));
const winners = cases.map(([current, tags, allowedVersions, ignoreUnstable = false]) => {
  const rows = tags.filter(tag => docker.isCompatible(tag, current)).map(version => ({ version }));
  const config = {versioning: 'docker', ignoreUnstable, allowedVersions};
  return filterVersions(config, current, '', rows, docker).map(r => r.version)
    .sort((a,b) => docker.sortVersions(a,b)).at(-1) ?? null;
});
console.log(JSON.stringify(winners));
"""

FILTERS = (
    ("1.2", ("v1.03", "1.4"), "/^v1[.]03$/", "v1.03"),
    ("1.2", ("v1.03", "1.4"), "!/^1[.]4$/", "v1.03"),
    ("1.2-slim", ("1.3-slim", "1.4-slim"), "/^1[.]3-slim$/", "1.3-slim"),
    ("1.2", ("1.3", "1.4"), "/^1[.]3[.]0$/", None),
    ("1.2.3.4", ("1.2.3.5", "1.2.3.6"), "/[.]5$/", "1.2.3.5"),
    ("1.2rc_1", ("1.2rc_2", "1.2rc_3"), "/RC_2$/i", "1.2rc_2"),
)

CURRENT_PROBE = """
import { readFileSync } from 'node:fs';
import { CurrentVersionMatcher } from './lib/util/package-rules/current-version.ts';
const matcher = new CurrentVersionMatcher();
const rows = JSON.parse(readFileSync(0, 'utf8'));
console.log(JSON.stringify(rows.map(([currentValue, matchCurrentVersion]) =>
  matcher.matches({versioning: 'docker', currentValue}, {matchCurrentVersion}))));
"""

# Standard Docker versioning with explicit raw-tag constraints. Compare
# these policies separately from the unfiltered versioning API corpus.
MONTH = "/^[1-9][0-9]{3}[.](0[1-9]|1[0-2])$/"
INVALID_MONTHS = ("2022.9", "2022.010", "2022.13", "2023.00", "v2022.09", "2022.09rc1")


CURRENT_FILTERS = (
    ("v1.02-slim", "/^v1[.]02-slim$/", "1.3-slim", True),
    ("v1.02-slim", "/^1[.]2[.]0$/", "1.3-slim", False),
    ("1.2.3.4", "/[.]4$/", "1.2.3.5", True),
    ("1.2rc_1", "!/RC_1$/i", "1.2rc_2", False),
)

# Current, page, pinned filter winner, Renovo winner. The last page
# deliberately omits the current stable tag to exercise partial snapshots.
STABILITY = (
    ("1.2.3.5pre1", ("1.2.3.5pre1", "1.2.3.6alpha1"), "1.2.3.6alpha1", "1.2.3.6alpha1"),
    ("1.2.3.5pre1", ("1.2.3.5pre1", "1.2.4.1alpha1"), None, None),
    ("1.2.3.5", ("1.2.3.5", "1.2.3.6alpha1"), None, None),
    ("1.2.3.5", ("1.2.3.5", "1.2.3.6alpha1", "1.2.3.6"), "1.2.3.6", "1.2.3.6"),
    ("1.2.3.5", ("1.2.3.6alpha1",), "1.2.3.6alpha1", None),
)

CUSTOM = dict(customType="regex", managerFilePatterns=["*.env"],
              datasourceTemplate="docker", versioningTemplate="docker",
              matchStrings=["IMAGE=(?<depName>[a-z/]+):(?<currentValue>[a-zA-Z0-9._-]+)"])
CUSTOM_PORT = dict(CUSTOM, matchStrings=[
    "IMAGE=(?<depName>[a-z.]+:[0-9]+/[a-z/]+):(?<currentValue>[a-zA-Z0-9._-]+)"])
PORT_IMAGE = "registry.example:5000/cimg/base"
CUSTOM_JSON = dict(customType="jsonata", fileFormat="json", managerFilePatterns=["images.json"],
                   datasourceTemplate="docker", versioningTemplate="docker",
                   matchStrings=['images.{"depName":image,"currentValue":tag}'])


def json_image(tag, image="cimg/base"):
    return json.dumps(dict(images=[dict(image=image, tag=tag)]))


CUSTOM_CASES = (
    ("v1.2-slim", ("1.03-slim", "1.4-full"), "1.03-slim"),
    ("1.2.3.4", ("1.2.3.5", "1.2.4"), "1.2.3.5"),
    ("1.2rc_1", ("1.2rc_2", "1.2rc_10"), "1.2rc_2"),
    ("1.2", ("v1.03", "1.3"), "1.3"),
    ("1.2", ("1.3", "v1.03"), "v1.03"),
)
CUSTOM_PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile as regex } from './lib/modules/manager/custom/regex/index.ts';
import { extractPackageFile as jsonata } from './lib/modules/manager/custom/jsonata/index.ts';
const { manager, sources } = JSON.parse(readFileSync(0, 'utf8'));
const rows = [];
for (const source of sources) {
  const result = manager.customType === 'regex'
    ? await regex(source, 'images.env', manager)
    : await jsonata(source, 'images.json', manager);
  rows.push(result.deps.map(d => [d.depName,d.datasource,d.versioning,d.currentValue]));
}
console.log(JSON.stringify(rows));
"""


class Case(NamedTuple):
    name: str
    current: str
    releases: tuple[str, ...]
    upstream: str | None
    renovo: str | None
    strategy: str = "docker-calendar"
    difference: str | None = None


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
        ("revision-beats-stable", "1.2.3.4", ("1.2.3.5", "1.2.3.6rc10", "1.2.3.6rc2"), "1.2.3.6rc2"),
        ("lower-stable", "1.2.3.4rc1", ("1.2.3.3", "1.2.3.4beta2"), None),
        ("revision-beats-marker", "1.2.3.5rc1", ("1.2.3.6alpha1", "1.2.3.5"), "1.2.3.6alpha1"),
        ("pre-flavor", "1.2.3.4-ubi", ("1.2.3.5pre2-ubi", "1.2.3.6rc1-full"), "1.2.3.5pre2-ubi"),
        ("drop-v", "v1.2", ("1.3",), "1.3"),
        ("add-V", "1.2", ("V1.3",), "V1.3"),
        ("change-prefix", "V2.2.01", ("v2.2.02",), "v2.2.02"),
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


def marker_cases():
    # Expected marker order is fixed independently of either implementation.
    # Each row contains the winner followed by all releases, including losers.
    contests = (
        ("rc2", ("rc10", "rc2")),
        ("rc2", ("rc2", "rc10")),
        ("rc10", ("rc10",)),
        ("rc2", ("rc2",)),
        ("rc1", ("rc01", "rc1")),
        ("", ("rc2", "")),
        ("rc", ("alpha3", "beta", "rc")),
        ("pre2", ("beta9", "pre10", "pre2")),
    )
    ranks = ("alpha1", "beta2", "pre", "pre2", "rc", "rc01", "rc1", "rc10", "rc2", "")
    for precision, base in enumerate(("1", "1.2", "1.2.3", "1.2.3.4"), start=1):
        for flavor in ("", "-slim"):
            key = f"{precision}{flavor}"
            for marker in ("rc", "rc1", "rc10", "rc2", "alpha1", "beta2", "pre"):
                current = base + marker + flavor
                for index, (winner, targets) in enumerate(contests):
                    releases = tuple(base + tag + flavor for tag in targets)
                    expected = base + winner + flavor if ranks.index(winner) > ranks.index(marker) else None
                    yield Case(f"marker-{key}-{marker}-{index}", current, releases,
                               expected, expected, "docker")

            # A newer major must not compensate for mismatched precision.
            for index, (candidate, components) in enumerate((
                ("2rc1", 1), ("2.0rc1", 2), ("2.0.0rc1", 3),
                ("2.0.0.0", 4), ("2.0.0.0rc1", 4), ("2", 1), ("2.0", 2), ("2.0.0", 3),
                ("2..1", None), ("2.", None), ("2.rc1", None), ("2.0.rc1", None),
            )):
                tag = candidate + flavor
                expected = tag if components == precision else None
                yield Case(f"precision-{key}-{index}", base + "rc1" + flavor, (tag,),
                           expected, expected, "docker")


CASES += tuple(marker_cases())
CASES += (
    Case("prefix-tie", "1.2", ("v1.3", "1.03"), "1.03", "1.03", "docker"),
    Case("prefix-tie-reversed", "1.2", ("1.03", "v1.3"), "v1.3", "v1.3", "docker"),
    Case("padding-tie", "1.2", ("1.3", "01.03"), "01.03", "01.03", "docker"),
    Case("padding-tie-reversed", "1.2", ("01.03", "1.3"), "1.3", "1.3", "docker"),
)
for name, current, releases, expected in (
    ("case-before-rc", "1.2pre2", ("1.2RC1", "1.2beta4"), "1.2RC1"),
    ("case-after-rc", "1.2RC1", ("1.2rc1", "1.2Rc1"), None),
    ("case-rank", "1.2rc1", ("1.2RC1", "1.2Rc1", "1.2rC1"), "1.2RC1"),
    ("case-digits", "1.2RC1", ("1.2RC10", "1.2rc2"), "1.2rc2"),
    ("case-mixed", "1.2RC1", ("1.2RC10", "1.2Rc2"), "1.2Rc2"),
    ("case-alpha", "1.2Alpha1", ("1.2ALPHA1", "1.2alpha1"), "1.2ALPHA1"),
    ("case-beta", "1.2", ("1.3BETA2", "1.3alpha7"), "1.3BETA2"),
    ("case-pre", "1.2.3.4Beta1", ("1.2.3.4PRE1", "1.2.3.4beta3"), "1.2.3.4PRE1"),
    ("case-stable", "1.2RC1-full", ("1.2-full", "1.2RC2-full"), "1.2-full"),
    ("case-flavor", "1.2RC1-slim", ("1.2rc3-slim", "1.2RC4-Slim"), "1.2rc3-slim"),
    ("word-arbitrary", "1.2test1", ("1.2test2", "1.2test10"), "1.2test2"),
    ("word-mixed", "1.2x2a", ("1.2x2B", "1.2X2a"), "1.2x2B"),
    ("word-separator", "1.2rc_1", ("1.2rc1", "1.2rc_2"), "1.2rc1"),
    ("word-underscore", "1.2_next1", ("1.2_next2", "1.2__next3"), "1.2_next2"),
    ("word-suffix", "1.2-dev", ("1.3x_y-dev", "1.3x_z-prod"), "1.3x_y-dev"),
    ("word-commit", "1", ("123abcd", "1234567abc"), None),
    ("word-decimal", "1", ("1234567", "9999999abcd"), "1234567"),
    ("word-uppercase", "1", ("123Abcd", "124abcd"), "123Abcd"),
    ("word-prefixed", "1", ("v123abcd", "124abcd"), "v123abcd"),
    ("word-dotted", "1.2", ("1.3rc.1", "1.3rc_1"), "1.3rc_1"),
):
    CASES += (Case(name, current, releases, expected, expected, "docker"),)

for name, base, tag, supported in (
    ("max-bytes", "1", "0" * 127 + "2", True),
    ("excess-bytes", "1", "0" * 128 + "2", False),
    ("max-u64", "1", str(2**64 - 1), True),
    ("overflow-u64", "1", str(2**64), True),
    ("four-part-marker", "1.2.3.4", "1.2.3.5rc1", True),
    ("uppercase-marker", "1.2", "1.3RC1", True),
    ("pre-marker", "1.2", "1.3pre", True),
):
    CASES += (Case(name, base, (tag,), tag, tag if supported else None,
                   "docker", None if supported else "docker-bounds"),)


# Docker converts each component to a JS Number. Verify the cases where
# this rounds distinct integers to one value separately from tag limits.
REV = "1.2.3."
BIG = REV + str(2**64)
ADJACENT = REV + str(2**64 + 1)
LONG = REV + "9" * (128 - len(REV))
PADDED = REV + "000" + str(2**64)
WIDE_REVISIONS = (
    Case("revision-wide", REV + "9", (BIG,), BIG, BIG, "docker"),
    Case("revision-full", BIG, (LONG,), LONG, LONG, "docker"),
    Case("revision-padded", BIG, (PADDED,), None, None, "docker"),
    Case("revision-wide-tie", REV + "8", (BIG, PADDED), PADDED, PADDED, "docker"),
    Case("revision-shorter", BIG, (REV + "9" * 19,), None, None, "docker"),
    Case("revision-stable", BIG + "rc1", (BIG,), BIG, BIG, "docker"),
    Case("revision-adjacent", BIG, (ADJACENT,), None, ADJACENT, "docker", "docker-precision"),
    Case("revision-rounded", REV + "1", (ADJACENT, BIG), BIG, ADJACENT, "docker", "docker-precision"),
)
CASES += WIDE_REVISIONS


for name, current, candidates, selected in (
    ("fifth", "1.2.3.4.9", ("1.2.3.4.010", "1.2.3.4.09"), "1.2.3.4.010"),
    ("sixth", "1.2.3.4.9.10-prod", ("1.2.3.5.0.0-prod",), "1.2.3.5.0.0-prod"),
    ("fifth-marker", "1.2.3.4.5rc2", ("1.2.3.4.5",), "1.2.3.4.5"),
    ("fifth-shape", "1.2.3.4.5", ("2.2.3.4", "2.2.3.4.5.6"), None),
    ("fifth-padding", "1.2.3.004.05", ("1.2.3.4.5",), None),
    ("tail-limit", "1." * 63 + "1", ("1." * 63 + "10",), "1." * 63 + "10"),
):
    CASES += (Case(name, current, candidates, selected, selected, "docker"),)


# Boundary checks are independent of the historical 631-case corpus.
# Keep fixed outcomes on both sides. Native Docker ordering remains exact.
PREFIXES = ("", "1.", "1.2.", "1.2.3.", "1.2.3.4.")


def precision_controls():
    for part, prefix in enumerate(PREFIXES, 1):
        before, low, high, after = (prefix + str(2**53 + i) for i in (-1, 0, 1, 2))
        padded = prefix + "0" + str(2**53 + 1)
        for i, (current, tags, reference, exact) in enumerate((
            (before, (low,), low, low),
            (low, (high,), None, high),
            (before, (high, low), low, high),
            (before, (low, high), high, high),
            (high, (after,), after, after),
            (low, (high, padded), None, padded),
            (high, (low, padded), None, None),
        )):
            yield Case(f"integer-{part}-{i}", current, tags, reference, exact, "docker")


def crossover_controls():
    # Binary64 erases a decrease in the earlier field. Renovate compares
    # the next number, making the exact downgrade the apparent winner.
    for part, prefix in enumerate(PREFIXES, 1):
        low, high = (prefix + str(2**53 + i) for i in (0, 1))
        current = high + ".1"
        fallback = high + ".2"
        downgrade = low + ".3"
        for i, tags in enumerate(((downgrade,), (downgrade, fallback), (fallback, downgrade))):
            yield Case(f"crossover-{part}-{i}", current, tags, downgrade,
                       fallback if fallback in tags else None, "docker", "exact-downgrade")


def parser_controls():
    for part, prefix in enumerate(PREFIXES, 1):
        current = prefix + "1-prod"
        fallback = prefix + "2-prod"
        maximum = prefix + str(2**64 - 1) + "-prod"
        overflow = prefix + str(2**64) + "-prod"
        # The prefix and compatibility suffix count towards the byte budget.
        width = 128 - len("v" + prefix + "-prod")
        limit = "v" + prefix + "2".zfill(width) + "-prod"
        excess = "v" + prefix + "3".zfill(width + 1) + "-prod"
        require(len(limit) == 128 and len(excess) == 129)
        for i, (tags, reference, bounded) in enumerate((
            ((maximum,), maximum, maximum),
            ((fallback, overflow), overflow, overflow),
            ((limit,), limit, limit),
            ((excess,), excess, None),
            ((excess, limit), excess, limit),
        )):
            yield Case(f"parser-{part}-{i}", current, tags, reference, bounded, "docker")


YAML_PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile as dockerfile } from './lib/modules/manager/dockerfile/extract.ts';
import { extractPackageFile as workflow } from './lib/modules/manager/github-actions/extract.ts';
import { extractPackageFile as compose } from './lib/modules/manager/docker-compose/extract.ts';
import { actionsLockFile } from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import { buildCacheKey } from './lib/util/cache/package/key.ts';
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
for (const [path, text] of JSON.parse(readFileSync(0, 'utf8'))) {
  const extract = path === 'Dockerfile' ? dockerfile : path === 'compose.yaml' ? compose : workflow;
  const {deps} = await extract(text, path, {});
  rows.push(deps.map(d => [d.depType ?? '', d.datasource, d.depName, d.packageName, d.currentValue,
                           d.replaceString, Boolean(d.skipReason || d.currentDigest)]));
}
console.log(JSON.stringify(rows));
"""

YAML_IMAGE = "registry.example:5000/team/db"
YAML_LAYOUTS = {
    "github-actions": (".github/workflows/test.yml",
                       "jobs:\n  test:\n    container: '{image}'\n    services:\n"
                       "      db:\n        image: {image}\n    steps:\n      - uses: docker://{image}\n",
                       ["container", "docker", "service"]),
    "docker-compose": ("compose.yaml", "services:\n  db:\n    image: '{image}' # keep\n", [""]),
}


def yaml_cases():
    for i, (old, new) in enumerate((
        ("1", str(2**64)),
        (f"V1.{2**64}-ubi", f"1.{2**64 + 4096}-ubi"),
        (f"1.2.{2**64}", f"1.2.{2**64 + 4096}"),
        ("1".zfill(128), "2".zfill(128)),
    )):
        yield Case(f"yaml-{i}", old, (new,), new, new, "docker")


def check_yaml(root, binary, work):
    cases = list(yaml_cases())
    require(probe(root, [(c.current, c.releases) for c in cases], DOCKER_PROBE) ==
            [c.upstream for c in cases])
    inputs, expected = [], []
    for manager, (path, layout, roles) in YAML_LAYOUTS.items():
        for case in cases:
            check(binary, case, work, image=YAML_IMAGE, manager=manager)
            for tag in (case.current, case.upstream):
                image = f"{YAML_IMAGE}:{tag}"
                inputs.append((path, layout.format(image=image)))
                expected.append([[kind, "docker", YAML_IMAGE, YAML_IMAGE, tag, image, False] for kind in roles])
    for rows, wanted in zip(probe(root, inputs, YAML_PROBE), expected, strict=True):
        require(sorted(rows) == wanted)
    return len(cases) * len(YAML_LAYOUTS)


def check_names(root, binary, work):
    layouts = dict(YAML_LAYOUTS, dockerfile=("Dockerfile", "FROM {image}\n", ["final"]))
    inputs, expected = [], []
    for manager, (path, layout, roles) in layouts.items():
        for package, name in (
            ("amd64/node", "node"), ("arm64/alpine", "alpine"),
            ("library/python", "python"), ("amd64/library/node", "node"),
            ("library/amd64/node", "amd64/node"), ("quay.io:5000/team/app", "quay.io/team/app"),
            ("docker.io/library/node", "docker.io/library/node"),
        ):
            inputs.append((path, layout.format(image=f"{package}:1.2")))
            expected.append([[kind, "docker", name, package, "1.2", False] for kind in roles])
            rule = dict(matchPackageNames=[package], matchDepNames=[name],
                        groupName="{{depName}} for {{packageName}}")
            case = Case("name", "1.2", ("1.3",), "1.3", "1.3", "docker")
            check(binary, case, work, image=package, manager=manager,
                  expected_group=f"{name} for {package}", packageRules=[rule], groupSingleUpdates=True)
    for rows, wanted in zip(probe(root, inputs, YAML_PROBE), expected, strict=True):
        require(sorted([*row[:5], row[-1]] for row in rows) == wanted)
    return len(inputs)


def check(binary, case, work, image="cimg/base", manager=None, expected_group=None, **options):
    custom = case.name in ("custom", "custom-json")
    path = "images.env" if custom else "Dockerfile"
    prefix = "IMAGE=" if custom else "FROM "
    options.setdefault("ignoreUnstable", False)
    structural = case.name == "custom-json"
    if structural:
        path = "images.json"
        options["customManagers"] = [CUSTOM_JSON]
    elif custom:
        options["customManagers"] = [CUSTOM_PORT if ":" in image else CUSTOM]
    else:
        options["versioning"] = case.strategy

    if manager in YAML_LAYOUTS:
        path, layout, _ = YAML_LAYOUTS[manager]

    def source(tag):
        if manager in YAML_LAYOUTS:
            return layout.format(image=f"{image}:{tag}")
        return json_image(tag, image) if structural else f"{prefix}{image}:{tag}\n"

    snapshot = dict(config=json.dumps(dict(separateMajorMinor=False, **options)),
                    files={path: source(case.current)},
                    releases={f"docker:{image}": case.releases})

    def run(*args):
        result = subprocess.run([binary, *args], env={}, cwd=work, timeout=30, check=True,
                                input=json.dumps(snapshot).encode(), capture_output=True)
        return json.loads(result.stdout)

    if "-tie" in case.name or case.name == "custom":
        # An early duplicate must not reverse the final preference.
        # Exercise all three page shapes for built-in and custom inputs.
        tags = [case.releases[-1], *case.releases]
        rows = [{"name": tag} for tag in tags]
        for page in ({"name": image, "tags": tags},
                     {"results": rows}, {"tags": rows, "has_additional": False}):
            result = subprocess.run(
                [binary, "releases-for-plan", "docker", image], env={}, cwd=work,
                input=json.dumps(page).encode(), capture_output=True, check=True, timeout=30)
            observed = json.loads(result.stdout)
            require(observed == list(case.releases))
            snapshot["releases"][f"docker:{image}"] = observed
    report = run("plan")
    require(report["schema"] == 1 and not report["warnings"])
    require(report["dependencies"] == 1)
    if case.renovo is None:
        require(not report["groups"])
        return
    require(case.renovo in case.releases)
    group, = report["groups"]
    if expected_group is not None:
        require(group["name"] == expected_group)
    job, = group["jobs"]
    update, = job["updates"]
    require(update["dep"]["current"] == case.current and update["next"] == case.renovo)
    if manager:
        require(update["dep"] == dict(file=path, name=image, current=case.current,
                                      manager=manager, datasource="docker"))
    if custom:
        require(update["dep"]["manager"] == ("custom.jsonata" if structural else "custom.regex"))
    snapshot["files"] = run("patch", group["name"])
    require(snapshot["files"] == {path: source(case.renovo)})
    again = run("plan")
    require(again["dependencies"] == 1 and not again["warnings"] and not again["groups"])


def check_calendar_policy(binary, work, strict):
    rules = [dict(matchCurrentVersion="!" + MONTH, enabled=False)]
    for case in strict:
        portable = case._replace(strategy="docker", upstream=case.renovo)
        check(binary, portable, work, allowedVersions=MONTH, packageRules=rules)
    for current in INVALID_MONTHS:
        held = Case("invalid-current", current, ("2024.12",), None, None, "docker")
        check(binary, held, work, allowedVersions=MONTH, packageRules=rules)


def rounded_batch(binary, work, cases, winners):
    """Compare exact jobs, edits and second plans in one grouped Docker snapshot."""
    files, releases, edits, updates = {}, {}, {}, {}
    label = "Docker migration"
    for i, (case, winner) in enumerate(zip(cases, winners, strict=True)):
        path, image = f"Dockerfile.case{i}", f"example/case{i}"
        files[path] = f"FROM {image}:{case.current}\n"
        releases["docker:" + image] = case.releases
        if winner is not None:
            require(winner in case.releases and len(winner) <= 128)
            edits[path] = f"FROM {image}:{winner}\n"
            dep = dict(manager="dockerfile", datasource="docker", name=image, current=case.current, file=path)
            updates[path] = dict(dep=dep, next=winner)
    options = dict(versioning="docker-rounded", separateMajorMinor=False, ignoreUnstable=False,
                   groupName=label, groupSingleUpdates=True)
    snapshot = dict(files=files, releases=releases, config=json.dumps(options))

    def invoke(*args):
        proc = subprocess.run([binary, *args], input=json.dumps(snapshot).encode(), env={}, cwd=work,
                              timeout=30, check=True, capture_output=True)
        return json.loads(proc.stdout)

    report = invoke("plan")
    require(report["dependencies"] == len(files) and not report["warnings"])
    group, = report["groups"]
    require(group["name"] == label)
    actual = [row for job in group["jobs"] for row in job["updates"]]
    require(len(actual) == len(updates) and {row["dep"]["file"]: row for row in actual} == updates)
    require(invoke("patch", label) == edits)
    files.update(edits)
    again = invoke("plan")
    require(again["dependencies"] == len(files) and not again["groups"] and not again["warnings"])
    return len(edits)


def check_order(binary, corpus, expected):
    pairs = [(c.current, c.releases) for c in corpus]
    proc = subprocess.run([binary, "inspect-docker-order"], env={}, timeout=30,
                          input=json.dumps(pairs).encode(), capture_output=True, check=True)
    positions = json.loads(proc.stdout)
    require(isinstance(positions, list) and not proc.stderr)
    for case, index, upstream in zip(corpus, positions, expected, strict=True):
        if index is None:
            require(upstream is None)
        else:
            require(type(index) is int and 0 <= index < len(case.releases))
            require(case.releases[index] == upstream)
    return len(positions)


def marker_pages():
    """Exercise the order-only inspector with a fixed ASCII marker corpus."""
    rng = random.Random(343)

    def marker():
        return "".join(rng.choices("rRaB_27x", k=rng.randrange(1, 5)))

    for i in range(9000):
        prefix = rng.choice(("", "v", "V")) + rng.choice(("1.2.", "0.", ""))
        current = prefix + "1" + marker()
        tags = tuple(prefix + str(rng.randrange(1, 4)) + marker() for _ in range(5))
        yield Case(f"marker-order-{i}", current, tags, None, None, "docker")


def replay(root, binary):
    verify(root)
    require(len(CASES) == len({case.name for case in CASES}) == 631)
    require(len({(c.strategy, c.current, c.releases) for c in CASES}) == len(CASES))
    precision, bounds = tuple(precision_controls()), tuple(parser_controls())
    require(len(precision) == 35 and sum(c.upstream != c.renovo for c in precision) == 15)
    require(len(bounds) == 25 and sum(c.upstream != c.renovo for c in bounds) == 10)
    crossing = tuple(crossover_controls())
    require(len(crossing) == 15 and sum(c.renovo is None for c in crossing) == 5)
    require(len({(c.current, c.releases) for c in crossing}) == 15)
    corpus = CASES + precision + bounds + crossing
    actual = probe(root, [(c.current, c.releases) for c in corpus], DOCKER_PROBE)
    require(actual == [case.upstream for case in corpus])
    inspected = check_order(binary, corpus, actual)
    markers = tuple(marker_pages())
    ranked = probe(root, [(c.current, c.releases) for c in markers], DOCKER_PROBE)
    for start in range(0, len(markers), 3000):
        batch = slice(start, start + 3000)
        inspected += check_order(binary, markers[batch], ranked[batch])
    require(inspected == 9706)
    strict = [c for c in CASES if c.strategy == "docker-calendar"]
    require(tuple(c.upstream for c in strict if c.upstream != c.renovo) == INVALID_MONTHS)
    month_pages = [(c.current, c.releases, MONTH) for c in strict]
    filtered = probe(root, [row[:3] for row in FILTERS] + month_pages, FILTER_PROBE)
    require(filtered[:len(FILTERS)] == [row[-1] for row in FILTERS])
    require(filtered[len(FILTERS):] == [c.renovo for c in strict])
    pins = [c.current for c in strict] + list(INVALID_MONTHS)
    predicates = [(pin, "!" + MONTH) for pin in pins]
    matches = probe(root, [row[:2] for row in CURRENT_FILTERS] + predicates, CURRENT_PROBE)
    require(matches[:len(CURRENT_FILTERS)] == [row[-1] for row in CURRENT_FILTERS])
    require(matches[len(CURRENT_FILTERS):] == [False] * len(strict) + [True] * len(INVALID_MONTHS))
    stability = probe(root, [(c, tags, None, True) for c, tags, _, _ in STABILITY], FILTER_PROBE)
    require(stability == [row[2] for row in STABILITY])
    sources = [f"IMAGE=cimg/base:{c}\n" for c, _, _ in CUSTOM_CASES]
    extracted = probe(root, dict(manager=CUSTOM, sources=sources), CUSTOM_PROBE)
    require(extracted == [[["cimg/base", "docker", "docker", c]] for c, _, _ in CUSTOM_CASES])
    documents = [json_image(c) for c, _, _ in CUSTOM_CASES]
    require(probe(root, dict(manager=CUSTOM_JSON, sources=documents), CUSTOM_PROBE) == extracted)
    for manager, content in (
        (CUSTOM_PORT, f"IMAGE={PORT_IMAGE}:1.2"),
        (CUSTOM_JSON, json_image("1.2", PORT_IMAGE)),
    ):
        request = dict(manager=manager, sources=[content])
        require(probe(root, request, CUSTOM_PROBE) == [[[PORT_IMAGE, "docker", "docker", "1.2"]]])
    winners = probe(root, [(c, tags) for c, tags, _ in CUSTOM_CASES], DOCKER_PROBE)
    require(winners == [row[2] for row in CUSTOM_CASES])
    differences = {}
    with tempfile.TemporaryDirectory() as work:
        for case in precision + bounds:
            check(binary, case, work)
        # Replay rounded selection against the already checked upstream
        # outcomes. Keep native exact expectations independent above/below.
        rounded = precision + WIDE_REVISIONS + tuple(c for c in bounds if c.upstream == c.renovo)
        require(len(rounded) == 58)
        for case in rounded:
            check(binary, case._replace(strategy="docker-rounded", renovo=case.upstream), work)
        for case in crossing:
            check(binary, case, work)
            check(binary, case._replace(strategy="docker-rounded"), work)
        # Preserve the original page for the CLI. Ask the pinned versioning
        # API separately for the best registry-valid tag on that same page.
        migration = [case for case in CASES + precision + bounds if case.strategy == "docker"]
        pages = [(c.current, [tag for tag in c.releases if len(tag) <= 128]) for c in migration]
        winners = probe(root, pages, DOCKER_PROBE)
        omitted = [c for c, tag in zip(migration, winners, strict=True) if c.upstream != tag]
        require(len(migration) == 680 and len(omitted) == 11)
        require(all(c.upstream and len(c.upstream) == 129 for c in omitted))
        migration_edits = rounded_batch(binary, work, migration, winners)
        require(migration_edits == 441)
        yaml_edits = check_yaml(root, binary, work)
        name_edits = check_names(root, binary, work)
        check_calendar_policy(binary, work, strict)
        for current, tags, winner in CUSTOM_CASES:
            for kind in ("custom", "custom-json"):
                check(binary, Case(kind, current, tags, winner, winner, "docker"), work)
        for kind in ("custom", "custom-json"):
            # Reuse the same pinned winner with a port-qualified catalog key.
            current, tags, winner = CUSTOM_CASES[-1]
            require(current == "1.2")
            check(binary, Case(kind, current, tags, winner, winner, "docker"), work, image=PORT_IMAGE)
        for current, tags, upstream, winner in STABILITY:
            case = Case("stability", current, tags, upstream, winner, "docker")
            check(binary, case, work, ignoreUnstable=True)
        for current, pattern, tag, disabled in CURRENT_FILTERS:
            winner = None if disabled else tag
            case = Case("current", current, (tag,), winner, winner, "docker")
            rule = dict(matchCurrentVersion=pattern, enabled=False)
            check(binary, case, work, packageRules=[rule])
        for current, tags, pattern, winner in FILTERS:
            case = Case("filtered", current, tags, winner, winner, "docker")
            check(binary, case, work, allowedVersions=pattern)
        # The Quay v1 response pair from the pinned Bitnami Redis test.
        pages = [{"tags": [{"name": "5.0.12"}], "has_additional": True},
                 {"tags": [], "has_additional": False}]
        quay = probe(root, pages, QUAY_PROBE)
        require(quay == [[["5.0.12"], True], [[], False]])
        for page, (names, _) in zip(pages, quay, strict=True):
            result = subprocess.run(
                [binary, "releases-for-plan", "docker", "bitnami/redis"], env={}, cwd=work,
                input=json.dumps(page).encode(), capture_output=True, check=True, timeout=30)
            require(json.loads(result.stdout) == names)
        package = "quay.io/bitnami/redis"
        catalog = dict(schema=1, package=package, pages=[
            dict(request_page=index, package=package, response=page)
            for index, page in enumerate(pages, 1)
        ])
        result = subprocess.run(
            [binary, "releases-quay-catalog", package], env={}, cwd=work,
            input=json.dumps(catalog).encode(), capture_output=True, check=True, timeout=30)
        require(json.loads(result.stdout) == [name for names, _ in quay for name in names])
        for case in CASES:
            check(binary, case, work)
            if case.renovo != case.upstream:
                category = case.difference or case.strategy
                require(category in ("docker-calendar", "docker-bounds", "docker-precision"))
                differences.setdefault(category, []).append(case.name)
    require({key: len(rows) for key, rows in differences.items()} == {
        "docker-calendar": 6, "docker-bounds": 1, "docker-precision": 2,
    })
    ordinary = [c for c in CASES if c.strategy == "docker"]
    paired = {(c.current, c.releases): c for c in ordinary}
    for case in strict:
        equivalent = paired[case.current, case.releases]
        require(case.upstream == equivalent.upstream == equivalent.renovo)
    return dict(revision=REVISION, cases=len(CASES), expected_differences=differences,
                reference_order_matches=inspected, rounded_order_matches=len(rounded),
                crossover_cases=len(crossing), crossover_modes=2,
                crossover_holds=sum(c.renovo is None for c in crossing),
                crossover_fallbacks=sum(c.renovo is not None for c in crossing),
                yaml_edits=yaml_edits,
                image_name_checks=name_edits, migration_edits=migration_edits,
                migration_cases=len(migration), migration_raw_matches=len(migration) - len(omitted),
                migration_overlong_winners=len(omitted),
                matches=sum(c.renovo == c.upstream for c in CASES),
                ordinary_cases=len(ordinary), ordinary_matches=sum(c.renovo == c.upstream for c in ordinary),
                calendar_inputs_with_numeric_parity=len(strict),
                ordered_registry_pages=3 * (1 + len(CUSTOM_CASES) + sum("-tie" in c.name for c in CASES)),
                quay_reference_pages=len(quay), filtered_cases=len(FILTERS),
                current_predicates=len(CURRENT_FILTERS), custom_docker_cases=len(CUSTOM_CASES),
                custom_json_docker_cases=len(CUSTOM_CASES), custom_registry_port_cases=2,
                stability_cases=len(STABILITY),
                stability_holds=sum(upstream != winner for _, _, upstream, winner in STABILITY))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        print("Docker version comparison failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
