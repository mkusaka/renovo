"""Pinned ordinary npm package metadata, selection, local edit and fresh scan.

All packuments are historical archives. The npm or Deno manifests, clock
and HTTP cache-control header are controlled.
The worker executes only the pinned source modules, not a package manager,
repository code, lock worker or network transport.
"""
import argparse
from collections import Counter
from collections.abc import Callable
from datetime import datetime
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from typing import NamedTuple

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

REGISTRY = "https://registry.npmjs.org"
LOOKUP = "lib/workers/repository/process/lookup/__fixtures__/"
FIXTURES = {
    "q": "eee25e0e1f2726ecd87d7aefe1b7e2e25630fb37ccf2db5f56e5ccca102eebae",
    "coffeelint": "0581d387c2529573638a31a38eb9b809b288551572a47ab52df7e27af552f3ea",
}
SCOPED = "@types/helmet"
SCOPED_FIXTURES = {
    **FIXTURES,
    SCOPED: "7c32e88ec5595ad860a0a4061415d04a534f8c4d344406f21f935735f2220fc6",
}
FILES = {"q": "01.json", SCOPED: "02.json"}
OWNER_FIXTURES = {
    **FIXTURES,
    "next": "73015804d74a78d33c60fb6e85751f5d67c31f24acb22fd543d0c0a00b360bbc",
    "vue": "ae6880ac6fb7957f5d3283db0a18c113670d048dd88b6c9bbb8e7ba79f819385",
    "webpack": "f31ddd5d0ba64a3f76e384862afd65ad1d1d705e396fc7572c2e71d4bd32365a",
    "typescript": "eeccec1b532e1d1a61903ff6c146eacc597a25b26a40b3a52e7238c4298a65d1",
}
RANGE_FIXTURES = {**OWNER_FIXTURES, **SCOPED_FIXTURES}
STABLE = re.compile(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}")
SIMPLE = re.compile(r"[\^~]?" + STABLE.pattern)
OWNER_COUNTS = Counter(q=4, coffeelint=5, next=5, vue=4, webpack=4, typescript=2)
PREVIOUS = Path(__file__).resolve().parents[1] / "fixtures/npm-packument.reference.json"
PREVIOUS_SHA = "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"
SPECS = {
    "lib/modules/datasource/npm/common.ts":
        "c3a18b027a6d307acfb6bdfb76ca2d530dc51b0b1092c15421db66e682f47f4c",
    "lib/modules/datasource/npm/get.ts":
        "4b390b4d1b8f0e998aac4a4a9439a7dbf7f8e2547e37ed384c2f817ce1252447",
    "lib/modules/datasource/npm/index.ts":
        "f236834d4d56a15c89cadc7254f0a1393a94c67ed64ffe62ede7522a8dbcb91b",
    "lib/modules/datasource/npm/index.spec.ts":
        "45ca5dfd48ab6ca7a00eeda459588291f3a0bbd2046f80e40f179bd57b47f92f",
    "lib/modules/datasource/npm/schema.ts":
        "aace32b4582310330cbce18e3d6487ccf04c118cd1417f387626097ffb8e6eef",
    "lib/modules/manager/npm/extract/common/dependency.ts":
        "c83c0db698afbfee264e1ec5e9b702c215c57d5c8d9b9166d0403714a9a4eb52",
    "lib/modules/versioning/npm/index.ts":
        "6640cf06f1e43709ae5c191ecbb23ed9822d7327f4d1e0b812adad82fc4a6b73",
    "lib/util/timestamp.ts":
        "0381b370041980381cf4b252968079fedf897355c73ad5302200835e57fb3169",
    "lib/modules/manager/npm/extract/common/package-file.ts":
        "5325a41742bb05c74c4684dc5ca0f1ee6d9860a5d5cdfc445decf13fead98c32",
    "lib/modules/manager/npm/update/dependency/index.ts":
        "abf9d507f1d8bd72e09db563ab654c36d9f9efc099336ef1747645e607d6d3e6",
    "lib/workers/repository/process/lookup/index.ts":
        "8d1551273a9fe8a59a35a03b90deaaa2403a0e51fa0cbed76267be140584bed3",
    "lib/workers/repository/process/lookup/filter.ts":
        "d35fdcfa04dc04d671925dd6af25c5f8147b133a2b31ff91f140510c86909c36",
    "lib/workers/repository/process/lookup/filter-checks.ts":
        "5b1bfb2a1931ae132c7a61b9ee562ec80aac0eb6c0806fb2eeb94da493e122c9",
    "lib/util/minimum-release-age.ts":
        "f44e218e1a2f9a0ae2ed7c5e2879da5799ec49b8fb40f78d21e9b764bdc5a179",
    "lib/config/options/index.ts":
        "46790ebd3497e2a10492eba8694e9fd7074fe3cfcea443fc177dcd6d4a11de81",
}
SCOPED_SPECS = {
    **SPECS,
    "lib/util/url.ts": "a2f8c2440516e003b7c2b7f0466c7b1ec94d5e13d8efce427dc4b6b240a044cc",
}
RANGE_SPECS = {
    **SCOPED_SPECS,
    "lib/modules/manager/index.ts":
        "2562f1c1b7e644b757eca6c89a5450f594c8e0f992a3756b3ef5013c1fd1e0d0",
    "lib/modules/manager/npm/index.ts":
        "eb77d7ca12e450e72c6153a69d7015c645b222ba0b15fd9d4d1dcff501026917",
    "lib/modules/manager/npm/range.ts":
        "bc2d1045fc20626af93cf26bb43f0b73039ff719db8fc431f868976eb3abbf28",
    "lib/modules/versioning/npm/range.ts":
        "673c2402680278f4ef008d0320ce4ebdb8fd880e481e78bcba6d9eec2cf2d39b",
    "lib/modules/versioning/semver/common.ts":
        "538109442dd42fbff8b89a23790729af23c164d17f35b1562b7082c0859e9023",
    "lib/workers/repository/process/lookup/current.ts":
        "9d90ef7dfac036e38954a18d0d0da77f8c1cb65280bedb2a03abd000419704b2",
    "lib/workers/repository/process/lookup/generate.ts":
        "4ab9a1224422dbcce147828c9ae43ec9bad6782c31d9072d9514b0bdefbf25bc",
    "lib/workers/repository/process/lookup/range-strategy.ts":
        "4ba03cae97579554f0fdf8d85a50a44e04449f1e342661db3dc3eb41fdefac5f",
    "lib/workers/repository/process/lookup/update-type.ts":
        "1d6343c80b9b95b220d5c05a07ec66dfeaab2ba6ba776d39c57138fa07699184",
}
OPTIONAL_SPECS = {
    **RANGE_SPECS,
    "lib/modules/manager/npm/dep-types.ts":
        "2546724fd36cee510d0fdf0ab8b5f151e5f7efdb23819299a1cd807f1314cd52",
    "lib/modules/manager/npm/update/dependency/common.ts":
        "20592104c49ceea586fcf12625f8517479e67c3c3fcc320aa82b4ca297fb1b97",
    "lib/util/string.ts":
        "1ddec1aa925f3749025f660f62497e46f155138331d92b55641dd33c17be8334",
}
ALIAS_SPECS = {
    **OPTIONAL_SPECS,
    "lib/util/package-rules/dep-names.ts":
        "0b76c38c6eef3e740c999a92c460a3b9170c68c2ffc8618d2d4d6b4e3418fbb3",
    "lib/util/package-rules/package-names.ts":
        "5848d32a01dab55948df6a5c807165982cdab04729c206f2b4b067c077dc1a09",
    "lib/util/package-rules/index.ts":
        "3c7208760c76d67632a7c4d3733d993afcae7090f36600250b3a55ffb5cdfbcd",
    "lib/workers/repository/extract/manager-files.ts":
        "264d5ac55cae371d4f11a4dd04b3d63b7e5a2cfddc3ccb2d30002e052ee84610",
}
DENO_SPECS = {
    **RANGE_SPECS,
    "lib/modules/manager/deno/index.ts":
        "9018889716e871b4509bf4ab2978f043bfb8e10759556ff50f2bca9923cfad5f",
    "lib/modules/manager/deno/extract.ts":
        "afe93c929403fd9750413c6cd9aa4510c053ffec8ae0b5104a62310b0828b5e2",
    "lib/modules/manager/deno/schema.ts":
        "3b9e9842c0cf9be6142a66491838e92524db1e51d5b6e7a8d09616c9a64c4eb6",
    "lib/modules/manager/deno/utils.ts":
        "9d7841bee20d7cb534f8c8ce13c837131d7996bfcddf1dae3da04cb65b031266",
    "lib/modules/manager/deno/post.ts":
        "3122e55cb437567960e82853abf371710281a0391e8524758f5fd2d414757be4",
    "lib/modules/manager/deno/compat.ts":
        "e11e1f8d8b7d0a97bdf165fe65d0ec352fca06ea7877c38a97238a03522e7367",
    "lib/modules/manager/deno/update.ts":
        "e838548faf916667802b7f0a3a81dabfb6c4880437e23a9afee7766f107cd2df",
    "lib/modules/manager/deno/artifacts.ts":
        "1746356b7cb30a1db2f90e86a6911b624025108cafd363df73e67e82ccf0bca6",
    "lib/modules/versioning/deno/index.ts":
        "d786a080d91bab02db6cda620e58368977195759be6926eace39ee41cb988ad0",
    "lib/workers/repository/extract/manager-files.ts":
        "264d5ac55cae371d4f11a4dd04b3d63b7e5a2cfddc3ccb2d30002e052ee84610",
    "lib/util/fs/index.ts":
        "6077acaa48857dabbedbd9576b9e9d2a46e2d93e48c33a7970566a41d558d9cf",
    "lib/util/common.ts":
        "ca807c7f511fe9c34d938010847a2e687e32a494a6a9e62781780c7dbaeac0a1",
    "lib/util/string.ts":
        "1ddec1aa925f3749025f660f62497e46f155138331d92b55641dd33c17be8334",
    "lib/util/package-rules/index.ts":
        "3c7208760c76d67632a7c4d3733d993afcae7090f36600250b3a55ffb5cdfbcd",
}
DENO_FILE = "deno.json"
NOW = int(datetime.fromisoformat("2017-07-06T00:00:00+00:00").timestamp())
# With the source's 30 minute buffer the threshold is 23846618s.
# At NOW the 1.16.0 upload has aged 23846617.827s.
AGE = "23844818 seconds"
HEADER = "public, expires=300"
PACKAGE_FILE = "package.json"


def cases():
    for label, q, lint, age, second in (
        ("below-latest", "1.4.0", None, None, 0),
        ("at-latest", "1.4.1", None, None, 0),
        ("above-latest", "2.0.0", None, None, 0),
        ("deprecated-age", None, "1.14.2", "442 days", 0),
        ("current-deprecated", None, "1.15.1", None, 0),
        ("combined-age", "1.4.0", "1.14.2", "442 days", 0),
        ("combined-partial", "1.4.1", "1.15.1", None, 0),
        ("age-before", None, "1.15.7", AGE, 0),
        ("age-after", None, "1.15.7", AGE, 1),
    ):
        doc = {"name": "demo", "private": True}
        if q:
            doc["dependencies"] = {"q": q}
        if lint:
            doc["devDependencies"] = {"coffeelint": lint}
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "combined-partial" else "\n")
        yield dict(label=label, now=NOW + second, config=config, manifest=manifest)


def owner_cases():
    now = int(datetime.fromisoformat("2018-09-01T00:00:00+00:00").timestamp())
    # Mix declaration order, age holds and already-current siblings.
    for label, direct, dev, age in (
        ("three-age",
         {"q": "1.4.0", "next": "4.2.2"}, {"coffeelint": "1.14.2"}, "864 days"),
        ("four-reverse",
         {"next": "4.2.2", "vue": "2.5.15"},
         {"webpack": "3.8.0", "coffeelint": "1.15.1"}, None),
        ("five-above-latest",
         {"q": "2.0.0", "next": "4.2.3", "vue": "2.5.13"},
         {"coffeelint": "1.16.0", "webpack": "3.8.0"}, None),
        ("six-age",
         {"q": "1.4.0", "next": "4.2.2", "vue": "2.5.15"},
         {"typescript": "2.9.1", "webpack": "3.8.0", "coffeelint": "1.15.1"}, "45 days"),
        ("six-at-latest",
         {"q": "1.4.1", "next": "4.2.3", "vue": "2.5.16"},
         {"typescript": "3.0.1", "webpack": "3.8.1", "coffeelint": "1.16.0"}, None),
    ):
        doc = dict(name="demo", private=True, dependencies=direct, devDependencies=dev)
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "four-reverse" else "\n")
        yield dict(label=label, now=now, config=config, manifest=manifest)


def scoped_cases():
    # Keep the identity in the manifest and at the datasource separate
    # from the URL spelling of its single scope separator.
    cutoff = "5985054 seconds"  # 479 ms short including the 30 minute buffer
    for label, direct, dev, age, tick in (
        ("scope-dev", {}, {SCOPED: "0.0.34"}, None, 0),
        ("scope-current", {SCOPED: "0.0.35"}, {}, None, 0),
        ("scope-age", {"q": "1.4.0"}, {SCOPED: "0.0.33", "coffeelint": "1.15.1"},
         "90 days", 0),
        ("scope-held", {SCOPED: "0.0.34"}, {"q": "2.0.0"}, "90 days", 0),
        ("scope-at-latest", {"coffeelint": "1.16.0", "q": "1.4.1"},
         {SCOPED: "0.0.35"}, None, 0),
        ("scope-before", {}, {SCOPED: "0.0.34"}, cutoff, 0),
        ("scope-after", {}, {SCOPED: "0.0.34"}, cutoff, 1),
    ):
        doc = dict(name="demo", private=True)
        if direct:
            doc["dependencies"] = direct
        if dev:
            doc["devDependencies"] = dev
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "scope-held" else "\n")
        yield dict(label=label, now=NOW + tick, config=config, manifest=manifest)


def range_cases():
    # Within each one-second pair, only the UTC clock moves. Both
    # candidate ages include the default additional 30 minutes.
    now = int(datetime.fromisoformat("2018-09-01T00:00:00+00:00").timestamp())
    ts_age = "2790527 seconds"
    webpack_age = "27504444 seconds"
    for label, direct, dev, age, strategy, tick in (
        ("caret-latest", {"q": "^1.4.0"}, {}, None, None, 0),
        ("tilde-cross", {"q": "~1.2.0"}, {}, None, None, 0),
        ("caret-above", {}, {"q": "^2.0.0"}, None, None, 0),
        ("absent-floor-before", {"typescript": "^2.9.1"}, {}, ts_age, None, 0),
        ("same-text-before", {}, {"webpack": "~3.7.0"}, webpack_age, None, 0),
        ("mixed-replace",
         {"vue": "^1.0.4", "typescript": "~2.9.0", "next": "^3.0.0"},
         {"coffeelint": "~1.14.2", "q": "1.4.0", "webpack": "3.7.1"}, None, "replace", 0),
        ("zero-caret", {SCOPED: "^0.0.34"}, {"coffeelint": "~1.15.1"}, None, "auto", 0),
        ("zero-tilde", {SCOPED: "~0.0.34"}, {}, None, None, 0),
        ("mixed-age",
         {"q": "~1.2.0", "next": "^3.0.0", "webpack": "~3.7.0", "typescript": "^2.9.0"},
         {"vue": "^1.0.3", "coffeelint": "~1.14.2", SCOPED: "^0.0.33"}, "45 days", None, 0),
        ("absent-floor-after", {"typescript": "^2.9.1"}, {}, ts_age, None, 1),
        ("same-text-after", {}, {"webpack": "~3.7.0"}, webpack_age, None, 1),
    ):
        doc = dict(name="demo", private=True)
        if direct:
            doc["dependencies"] = direct
        if dev:
            doc["devDependencies"] = dev
        config = dict(groupName="ordinary npm requirements", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        if strategy:
            config["rangeStrategy"] = strategy
        manifest = json.dumps(doc, indent=2) + ("" if label == "mixed-replace" else "\n")
        yield dict(label=label, now=now + tick, config=config, manifest=manifest)


def optional_text(doc, label):
    # The third layout is deliberately reversed in the JSON buffer.
    # The manager still visits direct, development, then optional.
    tabs = label == "optional-reversed"
    text = json.dumps(doc, ensure_ascii=False, indent="\t" if tabs else 2)
    if label != "optional-three":
        text += "\n"
    return text.replace("\n", "\r\n") if tabs else text


def optional_cases():
    cutoff = "5985054 seconds"
    for label, direct, dev, optional, age, tick in (
        ("optional-only", {}, {}, {"q": "1.4.0"}, None, 0),
        ("metadata-only", {"q": "1.4.0"}, {SCOPED: "0.0.34"}, {}, None, 0),
        ("optional-reversed", {"q": "1.4.0"}, {"coffeelint": "1.15.1"},
         {SCOPED: "0.0.33"}, None, 0),
        ("optional-held", {}, {}, {SCOPED: "0.0.34", "q": "2.0.0"}, "90 days", 0),
        ("optional-before", {}, {}, {SCOPED: "0.0.34"}, cutoff, 0),
        ("optional-ranges", {"coffeelint": "~1.15.1"}, {SCOPED: "^0.0.34"},
         {"q": "~1.2.0"}, None, 0),
        ("optional-three", {}, {}, {"q": "1.4.0", SCOPED: "0.0.34", "coffeelint": "1.15.1"},
         None, 0),
        ("optional-after", {}, {}, {SCOPED: "0.0.34"}, cutoff, 1),
    ):
        # Inert JSON data. The name q and the document version recur
        # outside dependency sections and must not be rewritten there.
        doc = dict(name="demo", version="1.4.0", private=True,
                   description="1.4.0" if label == "optional-only" else "Édition locale",
                   license="MIT", type="commonjs" if label == "metadata-only" else "module",
                   scripts={"lint": "coffeelint", "q": "q"})
        columns = [("dependencies", direct), ("devDependencies", dev),
                   ("optionalDependencies", optional)]
        if label == "optional-reversed":
            columns.reverse()
        doc.update((section, deps) for section, deps in columns if deps)
        config = dict(groupName="ordinary npm declarations", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        yield dict(label=label, now=NOW + tick, config=config, manifest=optional_text(doc, label))


def alias_cases():
    # npm aliases keep a local key, a separate registry name, and an exact
    # literal. Scope separators may occur on either side independently.
    q = "npm:q@1.4.0"
    types = "npm:@types/helmet@0.0.34"
    boundary = "5985054 seconds"
    local = dict(matchDepNames=["promise"], allowedVersions="<1.4.1")
    registry = dict(matchPackageNames=["q"], allowedVersions="<1.4.1")
    crossed = [dict(matchDepNames=["q"], allowedVersions="<1.4.1"),
               dict(matchPackageNames=["promise"], allowedVersions="<1.4.1")]
    for label, direct, dev, optional, age, rules in (
        ("alias-direct", {"promise": q}, {}, {}, None, []),
        ("alias-local-scope", {"@demo/promise": "npm:q@1.4.1"}, {}, {}, None, []),
        ("alias-registry-scope", {}, {"helmet-types": types}, {}, None, []),
        ("alias-both-scoped", {}, {}, {"@demo/types": "npm:@types/helmet@0.0.33"}, None, []),
        ("alias-above", {}, {"promise": "npm:q@2.0.0"}, {}, None, []),
        ("alias-mixed", {"q": "1.4.0"}, {"lint": "npm:coffeelint@1.14.2"},
         {"helmet-types": types}, "90 days", []),
        ("alias-all-sections", {"promise": q}, {"@demo/lint": "npm:coffeelint@1.15.1"},
         {"@demo/types": types}, None, []),
        ("alias-local-rule", {"promise": q}, {}, {}, None, [local]),
        ("alias-package-rule", {"promise": q}, {}, {}, None, [registry]),
        ("alias-crossed-rules", {"promise": q}, {}, {}, None, crossed),
        ("alias-before", {}, {}, {"@demo/types": types}, boundary, []),
        ("alias-after", {}, {}, {"@demo/types": types}, boundary, []),
    ):
        doc = dict(name="demo", version="1.4.0", private=True)
        for key, deps in (("dependencies", direct), ("devDependencies", dev),
                          ("optionalDependencies", optional)):
            if deps:
                doc[key] = deps
        config = dict(groupName="exact npm pins", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        if rules:
            config["packageRules"] = rules
        manifest = json.dumps(doc, indent=2) + ("" if label == "alias-mixed" else "\n")
        yield dict(label=label, now=NOW + int(label == "alias-after"), config=config, manifest=manifest)


def deno_cases():
    # Keep the import alias, manager spelling and registry name separate.
    cutoff = "5985054 seconds"
    for label, pins, age, tick in (
        ("deno-alias", {"q": "1.4.0"}, None, 0),
        ("deno-current", {"q": "1.4.1"}, None, 0),
        ("deno-above-latest", {"q": "2.0.0"}, None, 0),
        ("deno-age", {"q": "1.4.0", "coffeelint": "1.14.2"}, "442 days", 0),
        ("deno-three", {"q": "1.4.0", "coffeelint": "1.15.1", SCOPED: "0.0.33"}, None, 0),
        ("deno-held", {SCOPED: "0.0.34", "q": "2.0.0"}, "90 days", 0),
        ("deno-before", {SCOPED: "0.0.34"}, cutoff, 0),
        ("deno-after", {SCOPED: "0.0.34"}, cutoff, 1),
    ):
        aliases = {"q": "promise", "coffeelint": "linter", SCOPED: "helmet-types"}
        doc = {"imports": {aliases[name]: f"npm:{name}@{pin}" for name, pin in pins.items()}}
        if label == "deno-current":
            doc["lock"] = False
        config = dict(groupName="Deno imports", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        manifest = json.dumps(doc, indent=2) + ("" if label == "deno-three" else "\n")
        yield dict(label=label, now=NOW + tick, config=config, manifest=manifest)


def multi_cases():
    # An observation belongs to a registry name. Eligibility also
    # depends on the current version in each independent manifest.
    root = PACKAGE_FILE
    tools = "tools/package.json"
    app = "apps/web/package.json"
    low, high = "1.4.0", "2.0.0"
    cutoff = "5985054 seconds"
    timed = {
        root: {"dependencies": {"q": low}, "devDependencies": {"coffeelint": "1.15.1"}},
        tools: {"devDependencies": {"q": high}},
        app: {"optionalDependencies": {SCOPED: "0.0.34"}},
    }
    for label, files, age, tick in (
        ("two-lines", {
            root: {"dependencies": {"q": low}},
            tools: {"devDependencies": {"q": high}},
        }, None, 0),
        ("two-swapped", {
            root: {"dependencies": {"q": high}},
            tools: {"devDependencies": {"q": low}},
        }, None, 0),
        ("one-current", {
            root: {"dependencies": {"q": "1.4.1"}},
            tools: {"devDependencies": {"q": high}},
        }, None, 0),
        ("same-version", {
            tools: {"devDependencies": {"q": low}},
            app: {"optionalDependencies": {"q": low}},
        }, None, 0),
        ("disjoint", {
            root: {"dependencies": {"q": low}},
            tools: {"devDependencies": {"coffeelint": "1.15.1"}},
        }, None, 0),
        ("deprecated-current", {
            root: {"devDependencies": {"coffeelint": "1.14.2"}},
            tools: {"dependencies": {"q": low}, "optionalDependencies": {"coffeelint": "1.15.1"}},
        }, "442 days", 0),
        ("three-before", timed, cutoff, 0),
        ("three-after", timed, cutoff, 1),
        ("all-current", {
            root: {"dependencies": {"q": "1.4.1"}},
            tools: {"devDependencies": {"q": "2.0.3"}},
            app: {"optionalDependencies": {SCOPED: "0.0.35"}},
        }, None, 0),
    ):
        config = dict(groupName="independent npm manifests", separateMajorMinor=False)
        if age:
            config["minimumReleaseAge"] = age
        for path, sections in files.items():
            unit = {root: "root", tools: "tools", app: "web"}[path]
            doc = dict(name=f"demo-{unit}", private=True, version="1.4.0", **sections)
            manifest = json.dumps(doc, indent=2) + ("" if path == tools else "\n")
            yield dict(label=f"{label}-{unit}", snapshot=label, packageFile=path,
                       manifest=manifest, config=config, now=NOW + tick)


def multi_snapshots(inputs):
    """Keep path order and identify the source row for each file."""
    groups = {}
    for case in inputs:
        members = groups.setdefault(case["snapshot"], [])
        require(all(previous["packageFile"] != case["packageFile"] and
                    previous["now"] == case["now"] and previous["config"] == case["config"]
                    for previous in members))
        members.append(case)
    require(tuple(map(len, groups.values())) == (2, 2, 2, 2, 2, 2, 3, 3, 3))
    return [dict(label=label, files=[case["label"] for case in members])
            for label, members in groups.items()]


class Matrix(NamedTuple):
    fixtures: dict[str, str]
    specs: dict[str, str]
    widths: tuple[int, ...]
    counts: Counter
    manifests: Callable


def matrix(owners, scoped, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    require(sum((owners, scoped, ranges, optional, deno, multi, aliases)) <= 1)
    if aliases:
        widths = (1, 1, 1, 1, 1, 3, 3, 1, 1, 1, 1, 1)
        return Matrix(SCOPED_FIXTURES, ALIAS_SPECS, widths,
                      Counter({SCOPED: 6, "q": 8, "coffeelint": 2}), alias_cases)
    if multi:
        widths = (1,) * 10 + (1, 2) + (2, 1, 1) * 2 + (1, 1, 1)
        return Matrix(SCOPED_FIXTURES, OPTIONAL_SPECS, widths,
                      Counter({SCOPED: 3, "q": 16, "coffeelint": 5}), multi_cases)
    if deno:
        return Matrix(SCOPED_FIXTURES, DENO_SPECS, (1, 1, 1, 2, 3, 2, 1, 1),
                      Counter({SCOPED: 4, "q": 6, "coffeelint": 2}), deno_cases)
    if optional:
        return Matrix(SCOPED_FIXTURES, OPTIONAL_SPECS, (1, 2, 3, 2, 1, 3, 3, 1),
                      Counter({SCOPED: 7, "q": 6, "coffeelint": 3}), optional_cases)
    if ranges:
        widths = (1, 1, 1, 1, 1, 6, 2, 1, 7, 1, 1)
        counts = Counter({SCOPED: 3}, q=5, coffeelint=3, next=2, vue=2, webpack=4, typescript=4)
        return Matrix(RANGE_FIXTURES, RANGE_SPECS, widths, counts, range_cases)
    if scoped:
        return Matrix(SCOPED_FIXTURES, SCOPED_SPECS, (1, 1, 3, 2, 3, 1, 1),
                      Counter({SCOPED: 7, "q": 3, "coffeelint": 2}), scoped_cases)
    if owners:
        return Matrix(OWNER_FIXTURES, SPECS, (3, 4, 5, 6, 6), OWNER_COUNTS, owner_cases)
    return Matrix(FIXTURES, SPECS, (1, 1, 1, 1, 1, 2, 2, 1, 1), Counter(q=5, coffeelint=6), cases)


def bodies(root, *, owners=False, scoped=False, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    result = {}
    fixtures = matrix(owners, scoped, ranges, optional, deno, multi, aliases).fixtures
    for name, digest in fixtures.items():
        file = FILES.get(name, name + ".json")
        raw = (root / LOOKUP / file).read_bytes()
        require(sha(raw) == digest)
        body = load(raw)
        require(body["name"] == name)
        for version, entry in body["versions"].items():
            require(entry["name"] == name and entry["version"] == version)
            require(version in body["time"])
        result[name] = body
    return result


def projection(body):
    # Project fields used for selection. Run the full source a second
    # time to check the projection rather than assume it is sufficient.
    versions = {version: {k: item[k] for k in ("name", "version", "deprecated") if k in item}
                for version, item in body["versions"].items()}
    dates = {version: body["time"][version] for version in versions}
    return {"name": body["name"], "versions": versions, "time": dates, "dist-tags": body["dist-tags"]}


PROBE = r"""
import {json} from 'node:stream/consumers';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmResponse} from './lib/modules/datasource/npm/schema.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {api as npmVersioning} from './lib/modules/versioning/npm/index.ts';

const {registry,header,packageFile:defaultFile,originals,compact,cases,ranges,optional,aliases}=await json(process.stdin);
const deno=defaultFile==='deno.json';
const sections=deno?['imports']:['dependencies','devDependencies'];
if(optional) sections.push('optionalDependencies');
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const manager=deno?'deno':'npm', npm=getDatasourceFor('npm'), getReleases=npm.getReleases.bind(npm);
const denoManager=deno?await import('./lib/modules/manager/deno/index.ts'):null;
const versioning=deno?(await import('./lib/modules/versioning/deno/index.ts')).api:npmVersioning;
const write=deno?(await import('node:fs/promises')).writeFile:null;
const edit=deno?denoManager.updateDependency:updateDependency;
const catalogs={},rows=[];
let requests=0;

async function queryDeclaration(c,dep,bodies){
  const packageFile=c.packageFile??defaultFile;
  reset();
  normalizeDepNames(dep);
  const {depName,packageName,depType,datasource,currentValue}=dep;
  const alias=dep.npmPackageAlias===true;
  const identity=aliases?alias===(depName!==packageName):depName===packageName;
  if(!sections.includes(depType)||!identity||
     datasource!=='npm'||!bodies[packageName]||dep.skipReason||dep.lockedVersion)
    throw Error('unsupported declaration '+c.label);
  let query,raw;
  npm.http.getJson=async(url,opts,schema)=>{
    const expected=registry+'/'+packageName.replace('/', '%2F');
    if(query||String(url)!==expected||schema!==NpmResponse)
      throw Error('unexpected npm lookup '+c.label);
    requests++;
    query={packageName,url:String(url)};
    return {body:schema.parse(bodies[packageName]),headers:{'cache-control':header}};
  };
  npm.getReleases=async cfg=>{
    if(raw||cfg.registryUrl!==registry||cfg.packageName!==packageName)
      throw Error('unexpected source identity '+c.label);
    const result=await getReleases(cfg);
    if(!result?.tags?.latest||!result.releases?.length||result.isPrivate)
      throw Error('incomplete source response '+c.label);
    raw={tags:result.tags,releases:result.releases.map(r=>({
      version:r.version,published:r.releaseTimestamp,deprecated:r.isDeprecated??null,
    }))};
    return result;
  };
  const config=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),
    {...dep,...c.config,manager,packageFile}));
  config.versioning??=getDefaultVersioning(datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const strategy=ranges?{configuredStrategy:policy.rangeStrategy,
    effectiveStrategy:resolveRangeStrategy(policy)}:null;
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!query||!raw)
    throw Error('incomplete source lookup '+c.label+' '+packageName);
  const receipt={query,raw};
  if(catalogs[packageName]&&!isDeepStrictEqual(catalogs[packageName],receipt))
    throw Error('changed npm selection fields '+c.label);
  catalogs[packageName]=receipt;
  const observed={depName,packageName,depType,datasource,currentValue,
    current:val.currentVersion,currentTimestamp:val.currentVersionTimestamp,
    versioning:val.versioning,respectLatest:policy.respectLatest,
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    maxMajorIncrement:policy.maxMajorIncrement,minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp,pending:u.pendingChecks??false,waiting:u.pendingVersions??[],
      lockOnly:u.isLockfileUpdate??false}))};
  if(c.packageFile){
    if(policy.packageFile!==packageFile) throw Error('unexpected pre-lookup path '+c.label);
    observed.packageFile=policy.packageFile;
  }
  if(aliases) Object.assign(observed,{npmPackageAlias:alias,allowedVersions:policy.allowedVersions??null});
  if(deno) observed.currentRawValue=dep.currentRawValue;
  if(ranges){
    Object.assign(observed,strategy);
    observed.currentSatisfies=versioning.matches(observed.current,currentValue);
    for(const u of observed.updates) u.targetSatisfies=versioning.matches(u.version,u.value);
  }
  return {dep,observed,ready:val.updates.filter(u=>!u.pendingChecks)};
}

async function scan(c,content,bodies){
  const packageFile=c.packageFile??defaultFile;
  const items=[];
  if(deno){
    await write(process.env.HOME+'/deno.json',content);
    const files=await denoManager.extractAllPackageFiles(getManagerConfig(getConfig(),manager),[packageFile]);
    const [file]=files;
    if(files.length!==1||file.packageFile!==packageFile||file.lockFiles?.length!==0||
       file.managerData?.workspaces?.length||file.managerData?.importMapReferrer)
      throw Error('unexpected Deno manifest shape '+c.label);
    const imports=Object.entries(JSON.parse(content).imports);
    if(imports.length!==file.deps.length) throw Error('incomplete Deno owner set '+c.label);
    for(const [index,dep] of file.deps.entries()){
      const [alias,value]=imports[index];
      if(value!==dep.currentRawValue||dep.versioning!=='deno'||dep.depType!=='imports')
        throw Error('unexpected Deno import '+c.label);
      const item=await queryDeclaration(c,dep,bodies);
      item.observed.importAlias=alias;
      items.push(item);
    }
  }else{
    const doc=JSON.parse(content);
    const file=extractPackageJson(doc,packageFile);
    if(c.packageFile&&(!file||file.managerData.packageJsonName!==doc.name||
       file.packageFileVersion!==doc.version||file.managerData.hasPackageManager||file.managerData.workspaces))
      throw Error('unexpected standalone npm file '+c.label);
    for(const dep of file.deps) items.push(await queryDeclaration(c,dep,bodies));
  }
  return items;
}

async function cycle(c,bodies) {
  const packageFile=c.packageFile??defaultFile;
  const first=await scan(c,c.manifest,bodies);
  const edits=[];
  let after=c.manifest;
  for(const [depIndex,{dep,ready}] of first.entries()){
    if(ready.length>1) throw Error('multiple ready candidates '+c.label);
    if(!ready.length) continue;
    const {newVersion,newValue,isLockfileUpdate}=ready[0];
    if(!newVersion||!newValue||(!ranges&&newValue!==newVersion)||isLockfileUpdate)
      throw Error('not a direct manifest edit '+c.label);
    const before=after;
    after=edit({fileContent:before,packageFile,upgrade:{...dep,newVersion,newValue}});
    if(typeof after!=='string'||after===before) throw Error('source update failed '+c.label);
    edits.push({depIndex,after});
  }
  const fresh=await scan(c,after,bodies);
  if(fresh.some(item=>item.ready.length)) throw Error('another ready change '+c.label);
  return {label:c.label,first:first.map(item=>item.observed),edits,after,
          replan:fresh.map(item=>item.observed)};
}

for (const c of cases) {
  mock.timers.setTime(c.now*1000);
  const row=await cycle(c,originals);
  if(!isDeepStrictEqual(row,await cycle(c,compact)))
    throw Error('selection depends on omitted packument metadata '+c.label);
  rows.push(row);
}
console.log(JSON.stringify({requests,catalogs,rows}));
"""


def check_catalog(name, body, receipt):
    url = REGISTRY + "/" + name.replace("/", "%2F")
    require(receipt["query"] == dict(packageName=name, url=url))
    raw = receipt["raw"]
    tags = body["dist-tags"]
    require(raw["tags"] == tags and tags["latest"] in body["versions"])
    # No observed latest is package-wide deprecated. Only literal
    # non-empty notices flag individual older releases in these bodies.
    require(not body["versions"][tags["latest"]].get("deprecated"))
    expected = [dict(version=version, published=body["time"][version],
                     deprecated=True if entry.get("deprecated") else None)
                for version, entry in body["versions"].items()]
    require(raw["releases"] == expected)


def check_observation(obs, name, dep_type, current, body, fresh, *, strategy=None, alias=None, local=None):
    require(obs["packageName"] == name and obs["depType"] == dep_type)
    if local is None:
        require(obs["depName"] == name)
    else:
        require(obs["depName"] == local and obs["npmPackageAlias"] is (local != name))
    require(obs["datasource"] == "npm")
    if alias is None:
        require(obs["versioning"] == "npm")
    else:
        require(obs["versioning"] == "deno" and obs["importAlias"] == alias)
        require(obs["currentRawValue"] == f"npm:{name}@{current}")
        require(STABLE.fullmatch(current) and obs["current"] == current)
    require(obs["currentValue"] == current)
    if strategy is not None:
        require(obs["configuredStrategy"] == strategy and obs["currentSatisfies"] is True)
        expected = "update-lockfile" if strategy == "auto" else strategy
        require(obs["effectiveStrategy"] == expected)
        require(SIMPLE.fullmatch(current) and STABLE.fullmatch(obs["current"]))
    else:
        require(obs["current"] == current)
    require(obs["currentTimestamp"] == body["time"][obs["current"]])
    require(obs["respectLatest"] is True and obs["ignoreDeprecated"] is True)
    require(obs["ignoreUnstable"] is True and obs["minimumReleaseAgeBuffer"] == "30 minutes")
    ready = []
    for update in obs["updates"]:
        version = update["version"]
        value = update["value"]
        require(version in body["versions"] and version != obs["current"] and value != current)
        require(update["published"] == body["time"][version] and not update["lockOnly"])
        if strategy is not None:
            require(update["targetSatisfies"] is True and STABLE.fullmatch(version))
        if strategy is not None and current.startswith(("^", "~")):
            require(value.startswith(current[0]) and SIMPLE.fullmatch(value))
        else:
            require(value == version)
        if not update["pending"]:
            ready.append(value)
    require(len(ready) <= (0 if fresh else 1))
    return ready


def owner_projection(data):
    # In the wider fixture, store each version and date once. Retain the
    # actual datasource array order and the notices behind its bool flags.
    result = {}
    for name, observation in data["observed"]["catalogs"].items():
        raw = observation["raw"]
        notices = data["deprecation_notices"][name]
        versions, times = {}, {}
        for release in raw["releases"]:
            version = release["version"]
            require(version not in versions)
            item = dict(name=name, version=version)
            if release["deprecated"]:
                item["deprecated"] = notices[version]
            versions[version] = item
            times[version] = release["published"]
        require(set(notices) == {v for v in versions if "deprecated" in versions[v]})
        result[name] = {"name": name, "versions": versions, "time": times,
                        "dist-tags": raw["tags"]}
    return result


def check_aliases(inputs, compact, report, expected):
    require(inputs == list(expected.manifests()))
    counts = Counter()
    sections = ("dependencies", "devDependencies", "optionalDependencies")
    for case, row in zip(inputs, report["rows"], strict=True):
        require(case["label"] == row["label"])
        text = case["manifest"]
        suffix = "\n" if text.endswith("\n") else ""
        doc = load(text)
        pins = [(section, key) for section in sections for key in doc.get(section, {})]
        names, locals_seen, edits = set(), set(), []
        phases = zip(pins, row["first"], row["replan"], strict=True)
        for index, ((section, local), first, fresh) in enumerate(phases):
            raw = doc[section][local]
            if raw.startswith("npm:"):
                name, current = raw[4:].rsplit("@", 1)
                require(local != name)
                prefix = f"npm:{name}@"
            else:
                name, current, prefix = local, raw, ""
            require(name not in names and local not in locals_seen and STABLE.fullmatch(current))
            names.add(name)
            locals_seen.add(local)
            counts[name] += 1
            bound = "<1.4.1" if case["label"] in ("alias-local-rule", "alias-package-rule") else None
            require(first["allowedVersions"] == fresh["allowedVersions"] == bound)
            ready = check_observation(first, name, section, current, compact[name], False,
                                      strategy="auto", local=local)
            if ready:
                current = ready[0]
                doc[section][local] = prefix + current
                text = json.dumps(doc, indent=2) + suffix
                edits.append(dict(depIndex=index, after=text))
            check_observation(fresh, name, section, current, compact[name], True,
                              strategy="auto", local=local)
        require(row["edits"] == edits and row["after"] == text)
    require(counts == expected.counts)


def check_deno(inputs, compact, report, expected):
    require(inputs == list(deno_cases()))
    counts = Counter()
    for case, row in zip(inputs, report["rows"], strict=True):
        require(case["label"] == row["label"])
        text = case["manifest"]
        suffix = "\n" if text.endswith("\n") else ""
        doc = load(text)
        edits = []
        phases = zip(list(doc["imports"].items()), row["first"], row["replan"], strict=True)
        for index, ((alias, value), first, fresh) in enumerate(phases):
            name, current = value.removeprefix("npm:").rsplit("@", 1)
            require(value == f"npm:{name}@{current}" and alias != name and name in compact)
            counts[name] += 1
            ready = check_observation(first, name, "imports", current, compact[name], False,
                                      strategy="auto", alias=alias)
            if ready:
                current, = ready
                doc["imports"][alias] = f"npm:{name}@{current}"
                text = json.dumps(doc, indent=2) + suffix
                edits.append(dict(depIndex=index, after=text))
            check_observation(fresh, name, "imports", current, compact[name], True,
                              strategy="auto", alias=alias)
        require(row["edits"] == edits and row["after"] == text)
    require(counts == expected.counts)


def check(inputs, compact, report, *, owners=False, scoped=False, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    expected = matrix(owners, scoped, ranges, optional, deno, multi, aliases)
    require(len(inputs) == len(report["rows"]) == len(expected.widths))
    require(tuple(len(row["first"]) for row in report["rows"]) == expected.widths)
    require(report["requests"] == 4 * sum(expected.widths))
    require(set(report["catalogs"]) == set(compact))
    for name, body in compact.items():
        check_catalog(name, body, report["catalogs"][name])
    if aliases:
        return check_aliases(inputs, compact, report, expected)
    if deno:
        return check_deno(inputs, compact, report, expected)
    sections = ["dependencies", "devDependencies"]
    if optional or multi:
        require(inputs == list(expected.manifests()))
        sections.append("optionalDependencies")
    counts = Counter()
    for case, row in zip(inputs, report["rows"], strict=True):
        require(case["label"] == row["label"])
        strategy = case["config"].get("rangeStrategy", "auto") if ranges or optional or multi else None
        text = case["manifest"]
        suffix = "\n" if text.endswith("\n") else ""
        doc = load(text)
        pins = [(dep_type, name) for dep_type in sections for name in doc.get(dep_type, {})]
        edits = []
        phases = zip(pins, row["first"], row["replan"], strict=True)
        for index, ((dep_type, name), first, fresh) in enumerate(phases):
            counts[name] += 1
            target = doc[dep_type]
            if multi:
                require(first["packageFile"] == fresh["packageFile"] == case["packageFile"])
                require(STABLE.fullmatch(target[name]) and first["current"] == target[name])
                require(fresh["current"] == fresh["currentValue"])
            ready = check_observation(first, name, dep_type, target[name], compact[name], False,
                                      strategy=strategy)
            if ready:
                target[name] = ready[0]
                text = (optional_text(doc, case["label"]) if optional
                        else json.dumps(doc, indent=2) + suffix)
                edits.append(dict(depIndex=index, after=text))
            check_observation(fresh, name, dep_type, target[name], compact[name], True,
                              strategy=strategy)
        require(row["edits"] == edits and row["after"] == text)
    require(counts == expected.counts)


def capture(root, node, *, owners=False, scoped=False, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    flags = dict(owners=owners, scoped=scoped, ranges=ranges, optional=optional, deno=deno, multi=multi, aliases=aliases)
    profile = matrix(**flags)
    for path, digest in profile.specs.items():
        require(sha((root / path).read_bytes()) == digest)
    originals = bodies(root, **flags)
    compact = {key: projection(body) for key, body in originals.items()}
    inputs = list(profile.manifests())
    package_file = DENO_FILE if deno else PACKAGE_FILE
    payload = dict(registry=REGISTRY, header=HEADER, packageFile=package_file,
                   originals=originals, compact=compact, cases=inputs,
                   ranges=ranges or optional or deno or multi or aliases,
                   optional=optional or multi or aliases, aliases=aliases)
    with TemporaryDirectory(prefix="renovo-npm-packument-") as home:
        # Only Deno needs a file: run its real multi-file extractor, but
        # permit writing just this single disposable generated manifest.
        access = [f"--allow-fs-write={Path(home) / DENO_FILE}"] if deno else []
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}", *access,
             "--input-type=module", "-e", PROBE], cwd=root,
            env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    report = load(run.stdout)
    try:
        check(inputs, compact, report, **flags)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(report)) from exc
    result = dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, registry=REGISTRY,
                  upstream_specs_sha256=profile.specs, upstream_packuments_sha256=profile.fixtures,
                  synthetic_cache_control=HEADER, package_file=package_file,
                  cases=inputs, observed=report,
                  live_registry=False, project_code=False, tool_execution=False, stage=False)
    if not (owners or scoped or ranges or optional or deno or multi or aliases):
        return {**result, "packuments": compact}
    prior = PREVIOUS.read_bytes()
    require(sha(prior) == PREVIOUS_SHA)
    original = load(prior)["observed"]["catalogs"]
    require({k: report["catalogs"][k] for k in FIXTURES} == original)
    result.update(schema=3 if ranges or optional or deno or aliases else 2, previous_sha256=PREVIOUS_SHA)
    result["deprecation_notices"] = {
        name: {v: item["deprecated"] for v, item in body["versions"].items()
               if "deprecated" in item}
        for name, body in compact.items()
    }
    require(owner_projection(result) == compact)
    if multi:
        # No single package_file describes this set of independent files.
        del result["package_file"]
        result.update(schema=4, snapshots=multi_snapshots(inputs))
    if ranges or optional or deno or multi or aliases:
        result["prior_catalogs"] = {
            "npm-packument-scoped.reference.json":
                "4f0099c4475d5aa956ecc261d0f39dbe60add21acaa7325e23b823980a18cac3",
        }
        if ranges:
            result["prior_catalogs"]["npm-packument-owners.reference.json"] = (
                "e3e74c1426cf334f517db807e12244c41cef84093ec5fb9b12444b9c987c6f96")
        earlier = {}
        for filename, digest in result["prior_catalogs"].items():
            raw = PREVIOUS.with_name(filename).read_bytes()
            require(sha(raw) == digest)
            earlier.update(load(raw)["observed"]["catalogs"])
        require(earlier == report["catalogs"])
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    profile = cli.add_mutually_exclusive_group()
    profile.add_argument("--owners", action="store_true", help="observe three to six direct pins")
    profile.add_argument("--scoped", action="store_true", help="observe the scoped archive")
    profile.add_argument("--ranges", action="store_true", help="observe unlocked caret and tilde")
    profile.add_argument("--optional", action="store_true", help="observe optional declarations")
    profile.add_argument("--deno", action="store_true", help="observe exact npm imports in Deno")
    profile.add_argument("--aliases", action="store_true", help="observe npm local and registry names")
    profile.add_argument("--multi", action="store_true", help="observe independent npm manifests")
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    result = capture(args.reference_root.resolve(), args.node.resolve(),
                     owners=args.owners, scoped=args.scoped, ranges=args.ranges,
                     optional=args.optional, deno=args.deno, multi=args.multi, aliases=args.aliases)
    raw = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    report = result["observed"]
    print(json.dumps(dict(sha256=sha(raw), manifests=len(report["rows"]),
                          edits=sum(len(r["edits"]) for r in report["rows"]),
                          in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
