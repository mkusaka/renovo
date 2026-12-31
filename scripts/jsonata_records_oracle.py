"""Compare direct JSON records and literal-key projections against the pinned Renovate manager."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import REVISION, load, require, unique
from groups_oracle import verify

FILE = "tools.json"
PROBE = """
import { json } from 'node:stream/consumers';
import { extractPackageFile } from './lib/modules/manager/custom/jsonata/index.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { JsonataMatcher } from './lib/util/package-rules/jsonata.ts';
const {config} = await resolveConfigPresets({extends: ['customManagers:biomeVersions']});
if(config.customManagers.length!==1) throw Error();
const {cases, inputs, clauses} = await json(process.stdin);
const matcher = new JsonataMatcher();
const outcomes = [];
for (const matchJsonata of clauses) {
  const row = [];
  for (const input of inputs) row.push(await matcher.matches(input, {matchJsonata}));
  outcomes.push(row);
}
const rows = [];
for (const {source, manager, file} of cases) {
  const result = await extractPackageFile(source, file, manager ?? config.customManagers[0]);
  rows.push((result?.deps ?? []).map(d => [d.depName ?? d.packageName, d.datasource, d.currentValue]));
}
console.log(JSON.stringify({rows, outcomes}));
"""


def fixtures():
    first = dict(depName="alpha", datasource="npm", currentValue="1.0.0")
    second = dict(packageName="beta", datasource="npm", currentValue="1.0.0")
    yield "$", [first, second], {}, ["alpha", "beta"]
    yield "$", first, {}, ["alpha"]
    yield "$.tools", dict(tools=[first]), {}, ["alpha"]
    yield "tools.pins", dict(tools=[dict(pins=[first]), {}, dict(pins=[second])]), {}, ["alpha", "beta"]
    yield "tools", dict(tools=[dict(depName="alpha", currentValue="1.0.0")]), dict(datasourceTemplate="npm"), ["alpha"]
    yield "tools", dict(tools=dict(currentValue="1.0.0")), dict(packageNameTemplate="beta", datasourceTemplate="npm"), ["beta"]
    yield "tools", dict(tools=[]), {}, []
    yield "tools", {}, {}, []
    yield "$.`@team/tools`.`v.1`", {"@team/tools": {"v.1": [first], "v": {"1": second}}}, {}, ["alpha"]
    yield "`tool records`.`release-pins`", {"tool records": [{"release-pins": second}]}, {}, ["beta"]
    selector = ('`pinned-tools`.{"depName":`package-name`, "currentValue":pin.`release version`, '
                '"datasource":"npm"}')
    data = {"pinned-tools": [{"package-name": "alpha", "pin": {"release version": "1.0.0"}}]}
    yield selector, data, {}, ["alpha"]
    mixed = {"tools": [first, dict(second, datasource="crate"), {}, dict(first, datasource="NPM")]}
    yield "tools[datasource='npm']", mixed, {}, ["alpha"]
    yield '$.tools[ datasource = "absent" ]', mixed, {}, []
    unequal = {"tools": [first, dict(second, datasource="crate"), {},
                         dict(first, depName="gamma", datasource="NPM")]}
    yield "tools[datasource!='npm']", unequal, {}, [("beta", "crate", "1.0.0"), ("gamma", "NPM", "1.0.0")]
    selector = """tools.pins[`tool type`='node'].{"depName":name,"currentValue":pin.version,"datasource":"npm"}"""
    data = {"tools": [{"pins": [{"tool type": "ruby"}]},
                      {"pins": [{"tool type": "node", "name": "beta", "pin": {"version": "1.0.0"}}]}]}
    yield selector, data, {}, ["beta"]


# The same two manifest rows exercise different roles, paths and alias keys.
CLAUSES = [
    ["$uppercase(packageName) = 'LIBRARY'"],
    ["$length(depName) < 7"],
    ["$length(depName) <= 5"],
    ["$length(depName) > 5"],
    ["$length(depName) >= 7"],
    ["$uppercase(depName) = 'local'"],
    ["$lowercase(packageFile) = 'web/package.json'"],
    ["$lowercase(depType) != 'dependencies'"],
    ["$not($uppercase(manager) = 'PIPENV')"],
    ["$substringBefore(packageFile, '/') = 'web'"],
    ["$substringAfter(packageName, '/') = 'tool'"],
    ["$substringBefore(depName, '-') = 'local'"],
    ["$split(packageName, '/')[1] = 'tool'"],
    ["$not($contains(depName,'local')) and manager = 'npm'"],
    ["depType in ['dependencies']", "packageName = '@scope/tool'"],
    ["depName = 'local' and depType = 'devDependencies'"],
]


def inputs():
    return [dict(depName=name, packageName=package, depType=role, packageFile=path,
                 manager="npm", datasource="npm", currentValue="1.0.0")
            for name, package, role, path in [
                ("local", "library", "dependencies", "web/package.json"),
                ("builder", "@scope/tool", "devDependencies", "api/package.json"),
            ]]


def check_rules(binary, outcomes):
    entries = inputs()
    payload = dict(files={}, releases={})
    for row in entries:
        pin = "npm:" + row["packageName"] + "@1.0.0"
        payload["files"][row["packageFile"]] = json.dumps({row["depType"]: {row["depName"]: pin}})
        payload["releases"]["npm:" + row["packageName"]] = ["1.1.0"]
    for clauses, expected in zip(CLAUSES, outcomes, strict=True):
        payload["config"] = json.dumps(dict(groupName="default", packageRules=[
            dict(matchJsonata=clauses, groupName="selected")]))
        proc = subprocess.run([binary, "plan"], input=json.dumps(payload).encode(), env={},
                              capture_output=True, timeout=30, check=True)
        require(not proc.stderr)
        plan = load(proc.stdout)
        require(plan["dependencies"] == 2 and not plan["warnings"])
        actual = {}
        for group in plan["groups"]:
            require(group["name"] in ("selected", "default"))
            for job in group["jobs"]:
                for update in job["updates"]:
                    path = update["dep"]["file"]
                    require(path not in actual and update["next"] == "1.1.0")
                    actual[path] = group["name"] == "selected"
        require(all(type(v) is bool for v in expected))
        require(actual == {row["packageFile"]: v for row, v in zip(entries, expected, strict=True)})


def compare(root, binary):
    verify(root)
    rows = []
    names = []
    for selector, data, templates, expected in fixtures():
        manager = dict(customType="jsonata", fileFormat="json", managerFilePatterns=[FILE],
                       matchStrings=[selector], **templates)
        rows.append(dict(source=json.dumps(data), file=FILE, manager=manager))
        names.append(expected)
    for path in ("biome.json", "config/.biome.json", ".biome.jsonc", "ui/biome.jsonc"):
        source = '{"$schema":"https://biomejs.dev/schemas/1.0.0/schema.json","note":"1.0.0"}'
        if path.endswith(".jsonc"):
            source = "// release 1.0.0\r\n" + source
        rows.append(dict(source=source, file=path))
        names.append(["@biomejs/biome"])
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(cases=rows, inputs=inputs(), clauses=CLAUSES)).encode(),
        capture_output=True, check=True, timeout=240,
        env=dict(PATH=os.environ["PATH"], LOG_LEVEL="fatal", RENOVATE_X_IGNORE_RE2="true"))
    report = load(proc.stdout)
    check_rules(binary, report["outcomes"])
    reference = report["rows"]
    for case, expected, upstream in zip(rows, names, reference, strict=True):
        records = [(item, "npm", "1.0.0") if isinstance(item, str) else item for item in expected]
        require(upstream == [list(record) for record in records])
        config = dict(enabledManagers=["custom.jsonata"])
        if "manager" in case:
            config["customManagers"] = [case["manager"]]
        else:
            config["extends"] = ["customManagers:biomeVersions"]
        payload = dict(files={case["file"]: case["source"]}, config=json.dumps(config),
                       releases={f"{datasource}:{name}": ["1.1.0"] for name, datasource, _ in records})
        result = subprocess.run([binary, "extract"], input=json.dumps(payload).encode(),
                                env={}, capture_output=True, check=True, timeout=30)
        require(not result.stderr)
        deps = json.loads(result.stdout, object_pairs_hook=unique)
        require(deps == [dict(manager="custom.jsonata", file=case["file"], name=name,
                              datasource=source, current=current)
                         for name, source, current in upstream])
    return dict(revision=REVISION, cases=len(names), rule_decisions=len(CLAUSES) * len(inputs()),
                dependencies=sum(map(len, names)), differences=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "JSON record comparison failed\n")
