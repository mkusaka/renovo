"""Compare explicit holds and separately check upstream effects on pinned public inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

ROOT = Path(__file__).resolve().parents[1]
ESLINT = "eslint-plugin-with-tsc-error"
PI = "pi-speed-mode"
WORKFLOW = ".github/workflows/ci.yml"

# Resolve only digest-checked public policies and the pinned fixture matrix.
PROBE = r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {toMs} from './lib/util/pretty-time.ts';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {extractPackageFile} from './lib/modules/manager/custom/regex/index.ts';

const effects = new Map([
  ['automerge','automerge'], ['automergeType','automerge'],
  ['platformAutomerge','automerge'], ['commitBodyTable','commit_body'],
  ['prConcurrentLimit','pr_limits'], ['prHourlyLimit','pr_limits'],
  ['dependencyDashboard','dashboard'], ['postUpdateOptions','post_update'],
]);
const output = {};
const defaults = getConfig();
for (const {project,raw,workflow} of JSON.parse(readFileSync(0,'utf8'))) {
  const original = json5.parse(raw);
  const allowed = new Set(['group:allNonMajor','group:definitelyTyped']);
  if (original.extends[0] !== 'config:best-practices' ||
      original.extends.slice(1).some(name=>!allowed.has(name)) ||
      original.packageRules?.some(rule=>'extends' in rule)) throw Error();
  const root = Object.keys(original).filter(k=>effects.has(k));
  const rules = (original.packageRules ?? []).flatMap(r=>Object.keys(r).filter(k=>effects.has(k)));
  const holds = new Set(['best_practices', ...[...root,...rules].map(k=>effects.get(k))]);
  const inspection = {
    schema:1, root_overrides:root.length, rule_overrides:rules.length,
    custom_managers:original.customManagers?.length ?? 0,
    full_config_supported:false, holds:[...holds].sort(),
  };
  const {config} = await resolveConfigPresets(original);
  const full = mergeChildConfig(defaults,config);
  if (inspection.custom_managers) {
    const manager = config.customManagers.at(-1);
    const file = '.github/workflows/ci.yml';
    const annotation = '# renovate: datasource=npm depName=tool\n  TOOL_VERSION: "1.2.3"\n';
    const empty = await extractPackageFile(workflow,file,manager);
    const found = await extractPackageFile(workflow+'\n'+annotation,file,manager);
    const dep = found?.deps[0];
    if (empty?.deps.length || found?.deps.length !== 1 || dep.depName !== 'tool' ||
        dep.currentValue !== '1.2.3' || dep.datasource !== 'npm') throw Error();
  }
  const groups = new Set();
  const decisions = [];
  const ages = [];
  for (const [manager,datasource,depType] of [
    ['npm','npm','dependencies'], ['npm','npm','devDependencies'],
    ['github-actions','github-tags','action'], ['custom.regex','npm',undefined],
  ]) {
    for (const updateType of ['major','minor','patch','digest','pinDigest']) {
      const probe = {manager,datasource,depType,updateType,
        depName:'tool',packageName:'tool',currentValue:'1.2.3'};
      const p = await applyPackageRules({...full,...probe});
      // Reapply only explicit rules to distinguish repository and rule ages
      // even when the two have equal durations.
      const explicit = await applyPackageRules({...probe,packageRules:original.packageRules ?? []});
      // These probes all use the npm age preset for npm-backed dependencies.
      // Match by presence so an explicit null or an equal duration retains its source.
      const age_source = Object.hasOwn(explicit,'minimumReleaseAge') ? 'package_rule' :
        datasource === 'npm' ? 'npm_preset' :
        Object.hasOwn(original,'minimumReleaseAge') ? 'repository' : 'default';
      const buffer_source = Object.hasOwn(explicit,'minimumReleaseAgeBuffer') ? 'package_rule' :
        Object.hasOwn(original,'minimumReleaseAgeBuffer') ? 'repository' : 'default';
      const effective_seconds = calculateMinimumReleaseAgeMs(p)/1000;
      const age_seconds = calculateMinimumReleaseAgeMs({...p,minimumReleaseAgeBuffer:null})/1000;
      ages.push({manager,datasource,dep_type:depType ?? null,update_type:updateType,
        age_source,buffer_source,age_seconds,effective_seconds,
        buffer_seconds:p.minimumReleaseAgeBuffer == null ? 0 : toMs(p.minimumReleaseAgeBuffer)/1000});
      if (p.groupName) groups.add(p.groupName);
      decisions.push([p.pinDigests,p.dependencyDashboard?.enabled ?? p.dependencyDashboard,
        p.lockFileMaintenance.enabled,Boolean(p.groupName),p.automerge,p.platformAutomerge,
        effective_seconds]);
    }
  }
  output[project] = {inspection, decisions, ages, groups:groups.size,
    resolved_rules:config.packageRules.length, resolved_managers:config.customManagers.length};
}
console.log(JSON.stringify(output));
"""


def equal(actual, expected):
    # Python's standard equality regards false, 0 and 0.0 as identical.
    require(json.dumps(actual, sort_keys=True) == json.dumps(expected, sort_keys=True))


def check_effects(project, facts):
    require(project in (ESLINT, PI))
    pi = project == PI
    equal(facts["resolved_rules"], 796 if pi else 793)
    equal(facts["resolved_managers"], 5 if pi else 4)
    equal(facts["groups"], 4 if pi else 1)
    expected = []
    sources = []
    for manager in ("runtime", "development", "actions", "custom"):
        actions = manager == "actions"
        for kind in ("major", "minor", "patch", "digest", "pinDigest"):
            digest = kind in ("digest", "pinDigest")
            grouped = kind in ("minor", "patch") or (pi and actions and digest)
            age = 606600 if actions or (pi and not digest) else 261000
            expected.append([actions, True, True, grouped, pi, not pi, age])
            if actions:
                sources.append("package_rule" if pi and grouped else "repository")
            else:
                sources.append("package_rule" if pi and not digest else "npm_preset")
    equal(facts["decisions"], expected)
    for row, decision, source in zip(facts["ages"], expected, sources, strict=True):
        equal(row["age_source"], source)
        equal(row["buffer_source"], "default")
        equal(row["effective_seconds"], decision[-1])
        equal(row["age_seconds"], decision[-1] - 1800)
        equal(row["buffer_seconds"], 1800)


def group_decisions(facts):
    keys = ("manager", "datasource", "dep_type", "update_type")
    return [
        dict({key: age[key] for key in keys}, grouped=row[3], automerge=row[4],
             platform_automerge=row[5])
        for age, row in zip(facts["ages"], facts["decisions"], strict=True)
    ]


def capture(root, cases):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(cases).encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    reference = load(proc.stdout)
    require(set(reference) == {case["project"] for case in cases})
    return reference


def compare_inspections(binary, case, facts):
    def inspect(command):
        proc = subprocess.run([binary, command], input=case["raw"].encode(),
                              capture_output=True, check=True, timeout=15, env={})
        require(not proc.stderr)
        return load(proc.stdout)

    equal(inspect("inspect-best-practices"), facts["inspection"])
    equal(inspect("inspect-best-practices-ages"),
          dict(schema=1, full_config_supported=False, decisions=facts["ages"]))
    groups = group_decisions(facts)
    equal(inspect("inspect-best-practices-groups"),
          dict(schema=1, full_config_supported=False, decisions=groups))
    return groups


def run(root, binary, public):
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    cases = []
    for project in (ESLINT, PI):
        files = read_files(public / project, inventory[project]["files"])
        cases.append(dict(project=project, raw=files["renovate.json5"],
                          workflow=files[WORKFLOW] if project == PI else None))
    reference = capture(root, cases)
    result = {}
    for case in cases:
        project = case["project"]
        facts = reference[project]
        check_effects(project, facts)

        groups = compare_inspections(binary, case, facts)
        result[project] = dict(inspection=facts["inspection"], age_probes=len(facts["ages"]),
                               group_probes=len(groups), grouped=sum(g["grouped"] for g in groups),
                               automerge_intents=sum(g["automerge"] for g in groups),
                               effective_seconds=sorted({row[-1] for row in facts["decisions"]}))
        result[project]["upstream_only"] = {
            "resolved_rules": facts["resolved_rules"], "resolved_managers": facts["resolved_managers"],
            "groups": facts["groups"], "decisions": len(facts["decisions"]),
            "dashboard": True, "actions_pin_digests": True, "maintenance": True,
        }
    return {"revision": REVISION, "projects": result}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--public", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True), args.public), sort_keys=True))
    except Exception:
        sys.exit("best practices comparison failed or unavailable")
