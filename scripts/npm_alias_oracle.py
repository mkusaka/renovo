"""Replay literal npm aliases against the pinned manifest extractor and updater."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = "package.json"
GROUP = "aliased packages"
# Section, manifest key, registry package, version prefix.
ROWS = (
    ("dependencies", "web-ui", "@example/ui", "^"),
    ("devDependencies", "@local/tool", "server-tool", "~"),
    ("optionalDependencies", "helper", "@example/addon", ""),
    ("peerDependencies", "host", "host-kit", "^"),
)
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import npm from './lib/modules/versioning/npm/index.ts';
const inputs = JSON.parse(readFileSync(0,'utf8'));
const results = [];
for (const {files, config, releases} of inputs) {
  const packageFile = 'package.json';
  let fileContent = files[packageFile];
  const rows = [];
  for (const dep of extractPackageJson(JSON.parse(fileContent), packageFile).deps) {
    normalizeDepNames(dep);
    const {depName, packageName, depType, currentValue} = dep;
    if (dep.skipReason || !dep.npmPackageAlias || dep.datasource !== 'npm') {
      throw Error('Unexpected dependency');
    }
    const policy = await applyPackageRules({...JSON.parse(config), ...dep, manager:'npm', packageFile});
    const [currentVersion,newVersion] = releases['npm:' + packageName];
    const newValue = npm.getNewValue({currentValue, currentVersion, newVersion,
                                      rangeStrategy:policy.rangeStrategy});
    if (!newValue || policy.enabled === false) throw Error('Missing expected edit');
    fileContent = updateDependency({fileContent, packageFile, upgrade:{...dep, newValue, newVersion}});
    if (!fileContent) throw Error('Failed alias replacement');
    rows.push([depType,depName,packageName,currentValue,newValue,policy.groupName]);
  }
  results.push({rows,fileContent});
}
console.log(JSON.stringify({results}));
"""


def manifest(version, newline):
    body = {section: {alias: f"npm:{name}@{prefix}{version}"}
            for section, alias, name, prefix in ROWS}
    # A string outside the dependency sections must remain untouched.
    body["description"] = "npm:@example/ui@^1.2.3"
    return (json.dumps(body, indent=2) + "\n").replace("\n", newline)


def snapshot(newline, *, local=False, typed=True):
    rules = []
    for section, alias, name, _ in ROWS:
        rule = dict(matchPackageNames=[name], groupName=GROUP)
        if local:
            rule["matchDepNames"] = [alias]
        if typed:
            rule["matchDepTypes"] = [section]
        rules.append(rule)
    if local:
        rules.append(dict(matchDepNames=[name for _, _, name, _ in ROWS], enabled=False))
    rules.append(dict(matchPackageNames=[alias for _, alias, _, _ in ROWS], enabled=False))
    config = dict(rangeStrategy="bump", packageRules=rules, separateMajorMinor=False)
    releases = {"npm:" + name: ["1.2.3", "1.3.4"] for _, _, name, _ in ROWS}
    releases.update({"npm:" + alias: ["9.9.9"] for _, alias, _, _ in ROWS})
    return dict(files={FILE: manifest("1.2.3", newline)}, config=json.dumps(config), releases=releases)


def command(work, binary, data, *args):
    return subprocess.run([binary, *args], input=json.dumps(data).encode(), timeout=30, env={},
                          capture_output=True, cwd=work)


def compare(work, binary, data, reference, newline):
    def invoke(*args):
        result = command(work, binary, data, *args)
        result.check_returncode()
        return json.loads(result.stdout)

    expected = [[section, alias, name, prefix + "1.2.3", prefix + "1.3.4", GROUP]
                for section, alias, name, prefix in ROWS]
    require(sorted(reference["rows"]) == sorted(expected))
    require(reference["fileContent"] == manifest("1.3.4", newline))

    def identity(row):
        require(row["manager"] == row["datasource"] == "npm" and row["file"] == FILE)
        return row["name"], row["current"]

    require(sorted(map(identity, invoke("extract"))) == sorted((r[2], r[3]) for r in expected))
    report = invoke("plan")
    require(report["dependencies"] == len(expected) and not report["warnings"])
    group, = report["groups"]
    job, = group["jobs"]
    require(job["manager"] == "npm" and group["name"] == GROUP)
    actual = [(*identity(u["dep"]), u["next"]) for u in job["updates"]]
    require(sorted(actual) == sorted(tuple(r[2:5]) for r in reference["rows"]))
    data["files"] = invoke("patch", GROUP)
    require(data["files"] == {FILE: reference["fileContent"]})
    again = invoke("plan")
    require(again["dependencies"] == len(expected) and not again["groups"] and not again["warnings"])


def replay(root, binary):
    verify(root)
    endings = ("\n", "\r\n", "\n")
    inputs = [snapshot(endings[0]), snapshot(endings[1], local=True),
              snapshot(endings[2], local=True, typed=False)]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(inputs).encode(), capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    results = load(proc.stdout)["results"]
    with tempfile.TemporaryDirectory() as work:
        for data, reference, newline in zip(inputs, results, endings, strict=True):
            compare(work, binary, data, reference, newline)
        duplicate = snapshot("\n")
        body = load(duplicate["files"][FILE])
        body["dependencies"]["other-ui"] = body["dependencies"]["web-ui"]
        duplicate["files"][FILE] = json.dumps(body)
        for args in [("plan",), ("patch", GROUP)]:
            result = command(work, binary, duplicate, *args)
            require(result.returncode == 1 and not result.stdout)
    return dict(revision=REVISION, manifests=len(results), grouped_edits=len(results) * len(ROWS),
                ambiguous_holds=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("npm alias reference verification failed")


if __name__ == "__main__":
    main()
