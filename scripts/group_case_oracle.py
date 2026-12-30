"""Compare group helpers and update flags on fixed minor updates against pinned Renovate."""
import argparse
from itertools import product
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, compare, load, require
from dep_types_oracle import PROBE as SECTION_PROBE
from groups_oracle import capture


BUCKET_PROBE = """
import { json } from 'node:stream/consumers';
import semver from './lib/modules/versioning/semver/index.ts';
import { groupReleasesIntoBuckets } from './lib/workers/repository/process/lookup/bucket.ts';
const cases = await json(process.stdin);
const targets = cases.map(({config, versions}) => {
  const releases = versions.map(version => ({ version }));
  const buckets = groupReleasesIntoBuckets(config, '1.0.0', releases, semver);
  return Object.values(buckets).map(bucket =>
    bucket.map(r => r.version).sort(semver.sortVersions).at(-1)
  ).sort();
});
console.log(JSON.stringify({targets}));
"""


def compare_buckets(root, binary):
    # capture() verifies the checkout before this second probe.
    cases = []
    versions = ["1.0.1", "1.2.0", "1.1.0", "3.0.0", "2.0.0"]
    for major, minor, patch in product((False, True), repeat=3):
        config = dict(separateMajorMinor=False, separateMultipleMajor=major,
                      separateMultipleMinor=minor, separateMinorPatch=patch,
                      groupName="{{updateType}}")
        for count in (1, 3, 5):
            cases.append(dict(config=config, versions=versions[:count]))
    cases.append(dict(config={**cases[-1]["config"], "separateMajorMinor": True},
                      versions=versions))
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", BUCKET_PROBE],
        input=json.dumps(cases).encode(), capture_output=True, timeout=120, check=True,
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
                       "LOG_LEVEL": "fatal"},
    )
    for case, expected in zip(cases, load(probe.stdout)["targets"], strict=True):
        snapshot = dict(config=json.dumps(case["config"]),
                        files={"package.json": '{"dependencies":{"tool":"1.0.0"}}'},
                        releases={"npm:tool": case["versions"]})
        proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                              env={}, capture_output=True, timeout=15, check=True)
        result = load(proc.stdout)
        actual = sorted(u["next"] for g in result["groups"]
                        for j in g["jobs"] for u in j["updates"])
        require(not result["warnings"] and actual == expected)
    return len(cases)


CONDITIONAL_PROBE = """
import { json } from 'node:stream/consumers';
import { getConfig } from './lib/config/defaults.ts';
import { applyUpdateConfig } from './lib/workers/repository/updates/flatten.ts';
const cases = await json(process.stdin);
const reports = cases.map(({config, kind, target, section}) => {
  const [newMajor, newMinor] = target.split('.').map(Number);
  const flag = 'is' + kind[0].toUpperCase() + kind.slice(1);
  const update = applyUpdateConfig({
    ...getConfig(), ...config, depName:'tool', packageName:'tool', manager:'npm',
    datasource:'npm', depType:section, packageFile:'package.json', currentValue:'1.0.0',
    newVersion:target, newValue:target, newMajor, newMinor, updateType:kind, [flag]:true,
  });
  return [update.groupName, update.groupSlug, update.branchName];
});
console.log(JSON.stringify({reports}));
"""


def compare_conditionals(root, binary):
    cases = []
    for kind, target in [("major", "2.0.0"), ("minor", "1.1.0"), ("patch", "1.0.1")]:
        for single in (True, False):
            config = dict(
                separateMajorMinor=False, groupSingleUpdates=single,
                groupName="{{#if (or isMinor isPatch)}}safe{{else}}breaking{{/if}} {{uppercase manager}}",
                groupSlug=("{{#if (equals manager 'npm')}}node-{{else}}other-{{/if}}"
                           "{{#unless (equals updateType 'major')}}safe-{{/unless}}{{updateType}}"),
            )
            cases.append(dict(config=config, kind=kind, target=target, section="dependencies"))
    for section in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"):
        config = dict(
            separateMajorMinor=False, groupSingleUpdates=True,
            groupName="{{#if (equals depType 'devDependencies')}}build{{else}}runtime{{/if}} tools",
            groupSlug="{{#unless (containsString depType 'peer')}}direct{{else}}peer{{/unless}}",
        )
        cases.append(dict(config=config, kind="minor", target="1.1.0", section=section))
    for component in ("0", "1", "10", "01"):
        config = dict(
            separateMajorMinor=False, groupSingleUpdates=True,
            groupName=("{{#if (includes (split currentValue '.') '" + component
                       + "')}}matched{{else}}other{{/if}} version"),
            groupSlug=("{{#unless (includes (split currentValue '.') '" + component
                       + "')}}other{{else}}matched{{/unless}}-version"),
        )
        cases.append(dict(config=config, kind="minor", target="1.1.0", section="dependencies"))
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", CONDITIONAL_PROBE],
        input=json.dumps(cases).encode(), capture_output=True, timeout=120, check=True, cwd=root,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    for case, expected in zip(cases, load(probe.stdout)["reports"], strict=True):
        title, slug, branch = expected
        require(branch == "renovate/" + slug)
        manifest = {case["section"]: {"tool": "1.0.0"}}
        snapshot = dict(config=json.dumps(case["config"]),
                        files={"package.json": json.dumps(manifest)},
                        releases={"npm:tool": [case["target"]]})
        proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                              env={}, capture_output=True, timeout=15, check=True)
        result = load(proc.stdout)
        require(not result["warnings"] and len(result["groups"]) == 1)
        group = result["groups"][0]
        require(group["name"] == f"{title} [{slug}]")
        require(group["display_group_name"] == (title if case["config"]["groupSingleUpdates"] else None))
    return len(cases)


def compare_rule_visibility(root, binary):
    # Reuse real npm extraction and branch generation. Singleton labels can
    # disappear upstream while the executable Renovo key must stay intact.
    common, marker, _ = SECTION_PROBE.partition("const primary=")
    require(marker)
    snapshot = dict(files={"package.json": '{"dependencies":{"tool":"1.0.0"}}'},
                    releases={"npm:tool": ["1.1.0"]})
    cases = []
    for base, visible, kind in product((False, True), (False, True), ("minor", "major")):
        rules = [dict(matchManagers=["npm"], groupSingleUpdates=not visible),
                 dict(matchPackageNames=["tool"], matchUpdateTypes=[kind],
                      groupSingleUpdates=visible)]
        config = dict(groupName="weekly", groupSingleUpdates=base, packageRules=rules)
        cases.append((config, visible if kind == "minor" else not visible))
    for base in (False, True):
        config = dict(groupName="weekly", groupSingleUpdates=base,
                      npm=dict(groupSingleUpdates=not base))
        cases.append((config, not base))
        config = dict(config, minor=dict(groupSingleUpdates=base))
        cases.append((config, base))
        config = dict(config, packageRules=[dict(matchUpdateTypes=["minor"],
                                                 groupSingleUpdates=not base)])
        cases.append((config, not base))
    for expression, visible in [
        (["updateType = 'minor'"], True),
        (["isMinor"], True),
        (["isMinor and packageName='tool'"], True),
        (["packageName='other' and isMinor"], False),
        (["isMinor and manager='cargo' or updateType='minor' and manager='npm'"], True),
        (["isMajor = true or isPatch"], False),
        (["isMinor = true", "updateType='major'"], True),
        (["updateType = 'major'"], False),
        (["updateType in ['minor','patch']"], True),
        (["updateType='major' or updateType='patch'"], False),
        (["updateType='major'", "updateType='minor'"], True),
    ]:
        cases.append((dict(groupName="weekly", groupSingleUpdates=False, packageRules=[
            dict(matchManagers=["npm"], matchJsonata=expression, groupSingleUpdates=True),
        ]), visible))
    probe = common + """
for (const config of """ + json.dumps([config for config, _ in cases]) + """) {
  const result = await observe(config);
  if (result.groups.length !== 1 || result.groups[0].updates.length !== 1)
    throw Error("Unexpected branch membership");
  console.log(JSON.stringify({display:result.groups[0].name ?? null}));
}
"""
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", probe],
        input=json.dumps(snapshot).encode(), capture_output=True, timeout=120, check=True, cwd=root,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    for (config, visible), line in zip(cases, proc.stdout.splitlines(), strict=True):
        label = load(line)["display"]
        require(label == ("weekly" if visible else None))
        snapshot["config"] = json.dumps(config)
        local = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                               env={}, capture_output=True, timeout=15, check=True)
        report = load(local.stdout)
        require(not report["warnings"] and len(report["groups"]) == 1)
        group = report["groups"][0]
        require(group["name"] == "weekly" and group["display_group_name"] == label)
        require([u["next"] for job in group["jobs"] for u in job["updates"]] == ["1.1.0"])
    return len(cases)


def compare_directory_fallbacks(root, binary):
    config = dict(groupSingleUpdates=True, groupName=(
        "{{#if parentDir}}{{parentDir}}{{else}}root{{/if}}"
        "{{#unless packageFileDir}} workspace{{else}} {{packageFileDir}}{{/unless}}"))
    layouts = {"package.json": "root workspace",
               "app/front-admin/package.json": "front-admin app/front-admin"}
    for path, title in layouts.items():
        snapshot = json.dumps(dict(
            config=json.dumps(config), files={path: '{"dependencies":{"tool":"1.0.0"}}'},
            releases={"npm:tool": ["1.1.0"]},
        )).encode()
        reference = capture(root, snapshot)
        require(not reference["warnings"] and [g["name"] for g in reference["groups"]] == [title])
        require(compare(snapshot, reference, binary) == 0)
    return len(layouts)


def run(root, binary):
    names = ["Alpha-Core", "Beta-Thing", "other", "two", "core-core-web", "core-web", "api-ui-kit"]
    names.extend(["api-tools", "db-tools", "@org/helper", "small", "govern", "first", "second"])
    names.extend(["flag-probe", "if-probe", "unless-probe", "nested-probe", "else-probe"])
    names.extend(["part-ui", "part--ui", "part"])
    names.extend(["Api-Core", "Db-CORE", "nested-dir"])
    names.extend(["@org/kit", "base-helper"])
    names.extend(["@first/widget", "@second/widget", "lib-lib-item", "old-old", "exact"])
    names.extend(["@team/shared", "if-local", "if-directory"])
    names.extend(["@left/Box", "@right/BOX", "top-ui"])
    rules = [
        dict(matchDepNames=["@left/Box", "@right/BOX"],
             groupName="Ui {{lowercase (replace '^@[^/]+/' '' depName)}}"),
        dict(matchDepNames=["top-ui"], groupName="Ui {{uppercase (replace '-' ' ' packageName)}}"),
        dict(matchDepNames=["@team/shared", "if-local"],
             groupName="{{#if (containsString depName '@team/')}}owned{{else}}outside{{/if}} tools"),
        dict(matchDepNames=["if-directory"], groupName=(
            "{{#if (equals manager 'npm')}}"
            "{{#unless (containsString packageFileDir 'api')}}outside{{/unless}} tools"
            "{{else}}wrong{{/if}}")),
        dict(matchDepNames=["@first/widget", "@second/widget"],
             groupName="scope {{replace '^@[^/]+/' '' packageName}}"),
        dict(matchDepNames=["lib-lib-item"], groupName="start {{replace '^lib-' '' depName}}"),
        dict(matchDepNames=["old-old"], groupName="end {{replace '-old$' '-new' depName}}"),
        dict(matchDepNames=["exact"], groupName="whole {{replace '^exact$' 'all' depName}}"),
        dict(matchDepNames=["@org/kit"], groupName="uri {{encodeURIComponent packageName}}"),
        dict(matchDepNames=["base-helper"], groupName="base {{{encodeBase64 packageFileDir}}}"),
        dict(matchDepNames=["if-probe"],
             groupName="{{#if isMinor}}conditional {{uppercase manager}}{{else}}wrong{{/if}}"),
        dict(matchDepNames=["unless-probe"],
             groupName="{{#unless (and isMajor isPatch)}}conditional NPM{{/unless}}"),
        dict(matchDepNames=["nested-probe"],
             groupName="{{#if isMajor}}wrong{{else}}{{#unless isPatch}}nested {{updateType}}{{/unless}}{{/if}}"),
        dict(matchDepNames=["else-probe"],
             groupName="{{#unless isMinor}}wrong{{else}}nested minor{{/unless}}"),
        dict(matchDepNames=["flag-probe"], matchUpdateTypes=["@(MINOR|patch)"],
             groupName="flags major={{isMajor}} minor={{{isMinor}}} patch={{isPatch}}"),
        dict(matchDepNames=["flag-probe"], matchUpdateTypes=["!@(minor|patch)"],
             groupName="unexpected update type"),
        dict(matchDepNames=["part-ui", "part--ui", "part"],
             groupName="{{#if (equals (lookup (split packageName '-') 1) '')}}blank part{{else}}other part{{/if}}"),
        dict(matchDepNames=["Api-Core", "Db-CORE"],
             groupName="shared {{lowercase (lookup (split packageName '-') 1)}}"),
        dict(matchDepNames=["nested-dir"],
             groupName="ui {{{uppercase (lookup (split parentDir '-') 1)}}}"),
        dict(matchDepNames=["api-tools", "db-tools"], groupName="{{lookup (split packageName '-') 1}}"),
        dict(matchDepNames=["@org/helper"], groupName='service {{{lookup (split depName "/") 1}}}'),
        dict(matchDepNames=["small"], groupName="missing:{{lookup (split packageName '-') 9}}end"),
        dict(matchDepNames=["govern"], groupName="major {{lookup (split currentValue '.') 0}}"),
        dict(matchDepNames=["first"], groupName="folder {{lookup (split packageFileDir '/') 0}}"),
        dict(matchDepNames=["second"], groupName="parent {{lookup (split parentDir '-') 1}}"),
        dict(matchDepNames=["Alpha-Core"], groupName="{{ lowercase depName }} {{uppercase manager}}"),
        dict(matchDepNames=["Beta-Thing"], groupName="{{{uppercase packageName}}} {{lowercase datasource}}"),
        dict(matchDepNames=["other", "two"], groupName="{{uppercase updateType}} {{lowercase packageFile}}"),
        dict(matchDepNames=["core-core-web", "core-web"], groupName="{{replace 'core-' '' depName}}"),
        dict(matchDepNames=["api-ui-kit"], groupName='{{{replace "-" " " packageName}}}'),
    ]
    snapshot = json.dumps(dict(
        files={"app/front-admin/package.json": json.dumps(dict(dependencies=dict.fromkeys(names, "1.0.0")))},
        config=json.dumps(dict(packageRules=rules, groupSingleUpdates=True)),
        releases={"npm:" + name: ["1.1.0"] for name in names},
    )).encode()
    reference = capture(root, snapshot)
    observed = sorted((g["name"], sorted(u["dep"]["name"] for u in g["updates"]))
                      for g in reference["groups"])
    require(observed == [("BETA-THING npm", ["Beta-Thing"]),
                         ("MINOR app/front-admin/package.json", ["other", "two"]),
                         ("Ui TOP UI", ["top-ui"]),
                         ("Ui box", ["@left/Box", "@right/BOX"]),
                         ("alpha-core NPM", ["Alpha-Core"]),
                         ("api ui kit", ["api-ui-kit"]),
                         ("base YXBwL2Zyb250LWFkbWlu", ["base-helper"]),
                         ("blank part", ["part--ui"]),
                         ("conditional NPM", ["if-probe", "unless-probe"]),
                         ("end old-new", ["old-old"]),
                         ("flags major= minor=true patch=", ["flag-probe"]),
                         ("folder app", ["first"]),
                         ("major 1", ["govern"]),
                         ("missing:end", ["small"]),
                         ("nested minor", ["else-probe", "nested-probe"]),
                         ("other part", ["part", "part-ui"]),
                         ("outside tools", ["if-directory", "if-local"]),
                         ("owned tools", ["@team/shared"]),
                         ("parent admin", ["second"]),
                         ("scope widget", ["@first/widget", "@second/widget"]),
                         ("service helper", ["@org/helper"]),
                         ("shared core", ["Api-Core", "Db-CORE"]),
                         ("start lib-item", ["lib-lib-item"]),
                         ("tools", ["api-tools", "db-tools"]),
                         ("ui ADMIN", ["nested-dir"]),
                         ("uri %40org%2Fkit", ["@org/kit"]),
                         ("web", ["core-core-web", "core-web"]),
                         ("whole all", ["exact"])])
    require(not reference["warnings"] and compare(snapshot, reference, binary) == 0)
    return dict(revision=REVISION, groups=len(observed), updates=len(names),
                bucket_cases=compare_buckets(root, binary),
                conditional_cases=compare_conditionals(root, binary),
                rule_visibility_cases=compare_rule_visibility(root, binary),
                directory_cases=compare_directory_fallbacks(root, binary), differences=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Group case helper replay failed")
