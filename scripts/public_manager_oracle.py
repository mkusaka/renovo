"""Compare pinned regex and JSONata extraction on hash-checked public inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import REVISION, load, require, unique
from groups_oracle import verify
from public_corpus import read_files
from public_custom import CONFIG, DENY, PROJECT, WORKFLOW, pinned

PROBE = """
import {writeFileSync} from 'node:fs';
import {json} from 'node:stream/consumers';
import JSON5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile} from './lib/modules/manager/custom/regex/index.ts';
import {extractPackageFile as extractJson} from './lib/modules/manager/custom/jsonata/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {raw, file, sources, held, projection, pins} = await json(process.stdin);
const [manager] = JSON5.parse(raw).customManagers;
GlobalConfig.set({localDir:process.env.HOME});
const cases = [];
for (const [index, source] of sources.entries()) {
  const deps = (await extractPackageFile(source, file, manager))?.deps ?? [];
  let edited = source;
  if (index !== 0) {
    writeFileSync(process.env.HOME + '/' + file, source);
    for (const [depIndex, dep] of deps.entries()) {
      const upgrade = {...manager, ...dep, manager:'regex', packageFile:file, depIndex,
        newValue:'1.2.4', newVersion:'1.2.4', autoReplaceGlobalMatch:true};
      edited = await doAutoReplace(upgrade, edited, false, depIndex === 0);
    }
  }
  cases.push({deps:deps.map(d => [d.depName,d.datasource,d.currentValue]),edited});
}
const controls = [];
for (const source of held) {
  const deps = (await extractPackageFile(source, file, manager))?.deps ?? [];
  controls.push(deps.map(({depName,datasource,currentValue,packageName,
                           versioning,extractVersion,registryUrls}) =>
    ({depName,datasource,currentValue,packageName,versioning,extractVersion,registryUrls})));
}
const catalog = await extractJson(JSON.stringify({devDependencies:pins}), 'package.json', projection);
const tools = catalog.deps.map(d => [d.depName, d.datasource, d.currentValue]);
console.log(JSON.stringify({manager,cases,controls,tools}));
"""


ANNOTATION = '  # renovate: datasource=npm depName=tool\n  TOOL_VERSION: "1.2.3"\n'


def cases():
    plain = ANNOTATION
    yield "env:\n" + plain
    yield "env:\n" + plain.replace("tool", "tool packageName=tool").replace('"', "'")
    yield "env:\r\n" + plain.replace("tool", "tool lookupName=tool versioning=semver").replace(
        '"', '').replace('\n', '\r\n')
    yield "env:\n  UNRELATED: '1.2.3'\n" + plain + "  # Keep 1.2.3 in comments\n"
    block = "    env:\n" + "".join("    " + line for line in plain.splitlines(keepends=True))
    yield "jobs:\n  first:\n" + block + "  second:\n" + block
    yield "env:\n" + plain + plain.replace("TOOL_VERSION", "SECOND_VERSION").replace('"', "'")


def held_cases():
    fields = {
        " registryUrl=https://example.invalid": {"registryUrls": ["https://example.invalid/"]},
        " extractVersion=custom": {"extractVersion": "custom"},
        " versioning=pep440": {"versioning": "pep440"},
        " packageName=different": {"packageName": "different"},
    }
    require(set(DENY) == set(fields))
    base = dict(depName="tool", datasource="npm", currentValue="1.2.3")
    for option in DENY:
        source = ANNOTATION.replace("TOOL_VERSION", "SECOND_VERSION")
        source = source.replace("depName=tool", "depName=tool" + option)
        metadata = base | fields[option]
        yield "env:\n" + source, [metadata]
        yield "env:\n" + ANNOTATION + source, [base, metadata]
        yield "env:\n" + source + ANNOTATION, [metadata, base]


MANIFEST = "package.json"
PINS = {"oxfmt": "0.81.0", "oxlint": "1.96.0"}
PROJECTION = dict(
    customType="jsonata", fileFormat="json", managerFilePatterns=[MANIFEST],
    matchStrings=['devDependencies.{"depName":"' + tool + '","currentValue":`' + tool
                  + '`,"datasource":"npm"}' for tool in PINS],
)


def mixed_group(run, managers, reference, manifest):
    # The pinned reference receives just the two exact strings. Native
    # reconstruction uses the complete hash-checked manifest, including ranges.
    require(reference == [[tool, "npm", version] for tool, version in PINS.items()])
    config = json.dumps(dict(customManagers=[*managers, PROJECTION],
                             enabledManagers=["custom.regex", "custom.jsonata"],
                             groupName="tooling"))
    releases = {"npm:tool": ["1.2.4"], "npm:oxfmt": ["0.81.1"], "npm:oxlint": ["1.96.1"]}
    files = {MANIFEST: manifest, WORKFLOW: "env:\n" + ANNOTATION}

    def snapshot(inputs):
        return json.dumps(dict(config=config, files=inputs, releases=releases))

    raw = snapshot(files)
    deps = run("extract", data=raw)
    require([[d["name"], d["datasource"], d["current"]] for d in deps
             if d["manager"] == "custom.jsonata"] == reference)
    report = run("plan", data=raw)
    require(not report["warnings"] and len(report["groups"]) == 1)
    group = report["groups"][0]
    require(group["name"] == "tooling" and sorted(group["checked_files"]) == sorted(files))
    require(sorted((j["manager"], j["workspace"], len(j["updates"])) for j in group["jobs"]) ==
            [("custom.jsonata", ".", 2), ("custom.regex", ".github/workflows", 1)])
    patch = run("patch", "tooling", data=raw)
    expected = manifest
    for name, old in PINS.items():
        require(expected.count(old) == 1)
        expected = expected.replace(old, releases["npm:" + name][0])
    require(patch == {MANIFEST: expected, WORKFLOW: files[WORKFLOW].replace("1.2.3", "1.2.4")})
    again = run("plan", data=snapshot(patch))
    require(not again["warnings"] and not again["groups"])
    for key in tuple(releases):
        page = releases.pop(key)
        held = run("plan", data=snapshot(files))
        require(held["warnings"] and not held["groups"])
        releases[key] = page


def compare(root, corpus, binary):
    verify(root)
    inventory = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
    inventory = load(inventory.read_bytes())
    files = pinned(corpus, inventory)
    digest = inventory[PROJECT]["files"][MANIFEST]
    manifest = read_files(corpus / PROJECT, {MANIFEST: digest})[MANIFEST]
    dev = load(manifest)["devDependencies"]
    require({name: dev[name] for name in PINS} == PINS)
    sources = [files[WORKFLOW], *cases()]
    held = list(held_cases())
    payload = dict(raw=files[CONFIG], file=WORKFLOW, sources=sources, projection=PROJECTION, pins=PINS,
                   held=[text for text, _ in held])
    with tempfile.TemporaryDirectory() as scratch:
        (Path(scratch) / WORKFLOW).parent.mkdir(parents=True)
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             f"--allow-fs-write={scratch}", "--input-type=module", "-e", PROBE],
            cwd=root, input=json.dumps(payload).encode(), capture_output=True, check=True,
            timeout=240, env=dict(PATH=os.environ["PATH"], HOME=scratch, LOG_LEVEL="fatal",
                                  RENOVATE_X_IGNORE_RE2="true"))
        reference = load(proc.stdout)

        def run(*args, data):
            proc = subprocess.run([binary, *args], input=data.encode(), cwd=scratch, env={},
                                  timeout=30, check=True, capture_output=True)
            require(not proc.stderr)
            return json.loads(proc.stdout, object_pairs_hook=unique)

        managers = run("migrate", data=files[CONFIG])["customManagers"]
        require(managers == [reference["manager"]])
        mixed_group(run, managers, reference["tools"], manifest)
        config = json.dumps(dict(customManagers=managers, enabledManagers=["custom.regex"]))

        def snapshot(source):
            return json.dumps(dict(config=config, files={WORKFLOW: source},
                                   releases={"npm:tool": ["1.2.4"]}))

        def dependencies(version, rows):
            return [dict(manager="custom.regex", file=WORKFLOW, name="tool",
                         datasource="npm", current=version)] * rows

        count = 0
        for source, expected, rows in zip(sources, reference["cases"], [0, 1, 1, 1, 1, 2, 2],
                                          strict=True):
            data = snapshot(source)
            require(expected["deps"] == [["tool", "npm", "1.2.3"]] * rows)
            require(run("extract", data=data) == dependencies("1.2.3", rows))
            count += rows
            if not rows:
                require(expected["edited"] == source)
                continue
            patch = run("patch", "npm:tool", data=data)
            require(patch == {WORKFLOW: expected["edited"]})
            require(patch[WORKFLOW].count("1.2.4") == rows)
            require(patch[WORKFLOW].replace("1.2.4", "1.2.3") == source)
            updated = snapshot(patch[WORKFLOW])
            require(run("extract", data=updated) == dependencies("1.2.4", rows))
            followup = run("plan", data=updated)
            require(followup["dependencies"] == rows and not followup["groups"]
                    and not followup["warnings"])
        for (source, expected), fields in zip(held, reference["controls"], strict=True):
            require(fields == expected)
            for args in (("extract",), ("plan",), ("patch", "npm:tool")):
                proc = subprocess.run([binary, *args], input=snapshot(source).encode(), cwd=scratch,
                                      env={}, timeout=30, capture_output=True)
                require(proc.returncode == 1 and not proc.stdout
                        and proc.stderr == b"renovo: custom extraction failed\n")
    return dict(revision=REVISION, cases=len(sources), dependencies=count,
                patches=len(sources) - 1, different=0, held_controls=len(DENY),
                held_inputs=len(held), jsonata_pins=len(PINS), mixed_jobs=2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root.resolve(), args.corpus, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Custom manager comparison failed\n")

