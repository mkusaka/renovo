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
import {getOptions} from './lib/config/options/index.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {calculateMinimumReleaseAgeMs, checkMinimumReleaseAge,
  calculatePackageManagerMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {extractPackageFile} from './lib/modules/manager/custom/regex/index.ts';

const effects = new Map([
  ['automerge','automerge'], ['automergeType','automerge'],
  ['platformAutomerge','automerge'], ['commitBodyTable','commit_body'],
  ['prConcurrentLimit','pr_limits'], ['prHourlyLimit','pr_limits'],
  ['dependencyDashboard','dashboard'], ['postUpdateOptions','post_update'],
]);
const output = {};
const defaults = getConfig();
for (const {project,raw,workflow,manifest} of JSON.parse(readFileSync(0,'utf8'))) {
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
  if (manifest) {
    // Resolve presets on the other copy. Only the hash-pinned public
    // configurations need an independent, unexpanded migration baseline.
    output[project].original = json5.parse(raw);
    if (inspection.custom_managers) {
      const names = ['dockerSidecarImage','binarySource','allowedCommands','allowedEnv','exposeAllEnv'];
      output[project].worker_options = names.map(name => {
        const matches = getOptions().filter(o => o.name === name);
        if (matches.length !== 1) throw Error();
        const option = matches[0];
        return [name,option.type,option.default,option.globalOnly];
      });
    }
    const npm = getManagerConfig(full,'npm');
    const checks = [];
    for (const updateType of ['major','minor','patch','pinDigest','pin','replacement',
                              'lockFileMaintenance','bump','lockfileUpdate','rollback']) {
      const probe = {manager:'npm',datasource:'npm',depType:'devDependencies',updateType,
        depName:'tool',packageName:'tool',currentValue:'1.2.3',packageFile:'package.json',
        isLockFileMaintenance:updateType === 'lockFileMaintenance'};
      const p = await applyPackageRules({...npm,...probe});
      const age = checkMinimumReleaseAge(p,null);
      const sync = calculatePackageManagerMinimumReleaseAgeMs({
        config:p,upgrades:[p],manager:'npm',packageFile:'package.json'});
      checks.push({update_type:updateType,internal_checks_filter:p.internalChecksFilter,
        effective_seconds:age.minimumReleaseAgeMs/1000,missing_timestamp_pending:age.isPending,
        package_manager_floor_seconds:toMs(p.minimumReleaseAgePackageManager)/1000,
        package_manager_sync:p.minimumReleaseAgePackageManagerSync,
        synchronized_age_seconds:sync === null ? null : sync/1000});
    }
    output[project].checks = checks;
    const ranges = [], actual = [];
    const apply = async dep => {
      normalizeDepNames(dep);
      const policy = await applyPackageRules({...npm,...dep,packageFile:'package.json'});
      return {configured:policy.rangeStrategy,strategy:resolveRangeStrategy(policy)};
    };
    for (const dep_type of ['dependencies','devDependencies','optionalDependencies','peerDependencies']) {
      for (const aliased of [false,true]) {
        for (const [requirement,value] of [['exact','1.2.3'],['caret','^1.2.3']]) {
          const key = aliased ? 'alias' : 'tool';
          const pin = aliased ? 'npm:tool@'+value : value;
          const [dep] = extractPackageJson({[dep_type]:{[key]:pin}},'package.json').deps;
          const observation = await apply(dep);
          if (dep.packageName !== 'tool' || dep.depName !== key || dep.depType !== dep_type ||
              dep.currentValue !== value || dep.skipReason) throw Error('Unexpected npm probe');
          ranges.push({dep_type,aliased,requirement,...observation});
        }
      }
    }
    for (const dep of extractPackageJson(JSON.parse(manifest),'package.json').deps) {
      if (dep.datasource !== 'npm' || !dep.currentValue) continue;
      if (dep.skipReason) throw Error('Unexpected skipped declaration');
      actual.push({dep_type:dep.depType,...await apply(dep)});
    }
    output[project].ranges = ranges;
    output[project].manifest_ranges = actual;
  }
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


def check_npm_checks(project, checks):
    require(project in (PI, ESLINT))
    kinds = ("major", "minor", "patch", "pinDigest", "pin", "replacement",
             "lockFileMaintenance", "bump", "lockfileUpdate", "rollback")
    ordinary = 606600 if project == PI else 261000
    ages = [ordinary] * 3 + [261000] + [0] * 6
    equal(checks, [
        dict(update_type=kind, effective_seconds=age, missing_timestamp_pending=age > 0,
             internal_checks_filter="strict", package_manager_floor_seconds=259200,
             package_manager_sync=False, synchronized_age_seconds=None)
        for kind, age in zip(kinds, ages, strict=True)
    ])


def check_ranges(project, facts):
    require(project in (PI, ESLINT))

    def observation(section):
        if section == "devDependencies":
            return dict(dep_type=section, configured="pin", strategy="pin")
        if project == ESLINT:
            return dict(dep_type=section, configured="bump", strategy="bump")
        effective = "widen" if section == "peerDependencies" else "update-lockfile"
        return dict(dep_type=section, configured="auto", strategy=effective)

    expected = [dict(observation(section), aliased=alias, requirement=kind)
                for section in ("dependencies", "devDependencies", "optionalDependencies", "peerDependencies")
                for alias in (False, True) for kind in ("exact", "caret")]
    equal(facts["ranges"], expected)
    counts = ({"devDependencies": 5, "peerDependencies": 1, "packageManager": 1}
              if project == PI else {"dependencies": 3, "devDependencies": 11, "peerDependencies": 3})
    equal(facts["manifest_ranges"], [observation(key) for key, n in counts.items() for _ in range(n)])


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
    def inspect(command, *args, data=None):
        proc = subprocess.run([binary, command, *args], input=(case["raw"] if data is None else data).encode(),
                              capture_output=True, check=True, timeout=15, env={})
        require(not proc.stderr)
        return load(proc.stdout)

    equal(inspect("inspect-best-practices"), facts["inspection"])
    equal(inspect("inspect-best-practices-ages"),
          dict(schema=1, full_config_supported=False, decisions=facts["ages"]))
    groups = group_decisions(facts)
    equal(inspect("inspect-best-practices-groups"),
          dict(schema=1, full_config_supported=False, decisions=groups))
    if "manifest" in case:
        check_npm_checks(case["project"], facts["checks"])
        equal(inspect("inspect-best-practices-ages", "--npm-checks"),
              dict(schema=1, full_config_supported=False, decisions=facts["checks"]))
        check_ranges(case["project"], facts)
        equal(inspect("inspect-best-practices-ranges"),
              dict(schema=1, full_config_supported=False, decisions=facts["ranges"]))
        counts = {}
        for entry in facts["manifest_ranges"]:
            key = (entry["dep_type"], entry["configured"], entry["strategy"])
            counts[key] = counts.get(key, 0) + 1
        expected = [dict(dep_type=d, configured=c, strategy=s, count=n)
                    for (d, c, s), n in sorted(counts.items())]
        request = json.dumps(dict(schema=1, manifest=case["manifest"], config=case["raw"]))
        report = inspect("inspect-best-practices-ranges", "--manifest", data=request)
        report["counts"].sort(key=lambda row: (row["dep_type"], row["configured"], row["strategy"]))
        equal(report, dict(schema=1, full_config_supported=False, declarations=len(facts["manifest_ranges"]),
                           counts=expected))
    return groups


def legacy_pi(original):
    """Construct the equivalent legacy spelling for this single public policy."""
    legacy = json.loads(json.dumps(original))
    legacy["packages"] = legacy.pop("packageRules")
    legacy["regexManagers"] = legacy.pop("customManagers")
    manager, = legacy["regexManagers"]
    require(manager.pop("customType") == "regex")
    patterns = manager.pop("managerFilePatterns")
    require(patterns and all(p.startswith("/") and p.endswith("/") for p in patterns))
    manager["fileMatch"] = [p[1:-1] for p in patterns]
    for scope in [legacy, *legacy["packages"]]:
        require(scope.pop("minimumReleaseAge") == "7 days")
        scope["stabilityDays"] = 7
        if scope.get("matchManagers") == ["custom.regex"]:
            scope["matchManagers"] = ["regex"]
    return legacy


def check_migration(binary, case, original):
    """These policies already use current keys. No active value may change."""
    require(case["project"] in (ESLINT, PI))

    def run(data, *args, denied=None):
        result = subprocess.run([binary, *args], env={}, timeout=15, capture_output=True, input=data)
        if denied is not None:
            require(result.returncode == 1 and not result.stdout and result.stderr == denied)
            return None
        require(result.returncode == 0 and not result.stderr)
        return result.stdout

    raw = case["raw"].encode()
    canonical = run(raw, "migrate")
    equal(load(canonical), original)
    require(run(canonical, "migrate") == canonical)
    if case["project"] == PI:
        legacy = json.dumps(legacy_pi(original)).encode()
        require(run(legacy, "migrate") == canonical)
    inspection = load(run(raw, "inspect-config"))
    equal(load(run(canonical, "inspect-config")), inspection)
    for source in (raw, canonical):
        snapshot = json.dumps(dict(config=source.decode(), files={}, releases={})).encode()
        run(snapshot, "plan", denied=b"renovo: invalid or unsupported config\n")
    for flags in (["--npm-auto"], ["--renovate-age-buffer"], ["--npm-auto", "--renovate-age-buffer"]):
        run(raw, "migrate", *flags, denied=b"renovo: migration failed\n")
    return dict(case, raw=canonical.decode())


def check_worker_options(binary, case, facts):
    """Apply one global option at a time to an otherwise actionable Pi policy."""
    pinned_image = "ghcr.io/renovatebot/base-image:14.24.3"
    candidate_image = "ghcr.io/renovatebot/base-image:14.27.0"
    equal(facts["worker_options"], [
        ["dockerSidecarImage", "string", pinned_image, True],
        ["binarySource", "string", "install", True],
        ["allowedCommands", "array", [], True],
        ["allowedEnv", "array", [], True],
        ["exposeAllEnv", "boolean", False, True],
    ])
    managers = facts["original"]["customManagers"]
    require(case["project"] == PI and len(managers) == 1 and managers[0]["customType"] == "regex")
    source = case["workflow"] + '\n  # renovate: datasource=npm depName=tool\n  DEMO_VERSION: "1.2.3"\n'
    rule = dict(matchManagers=["custom.regex"], groupName="trusted")
    config = dict(customManagers=managers, enabledManagers=["custom.regex"], packageRules=[rule])

    def plan(policy):
        snapshot = dict(config=json.dumps(policy), files={WORKFLOW: source}, releases={"npm:tool": ["1.2.4"]})
        return subprocess.run([binary, "plan"], env={}, capture_output=True,
                              input=json.dumps(snapshot).encode(), timeout=15)

    baseline = plan(config)
    require(baseline.returncode == 0 and not baseline.stderr)
    dependency = dict(current="1.2.3", datasource="npm", file=WORKFLOW, manager="custom.regex", name="tool")
    job = dict(manager="custom.regex", updates=[dict(dep=dependency, next="1.2.4")], workspace=".github/workflows")
    group = dict(name="trusted", checked_files=[WORKFLOW], jobs=[job])
    equal(load(baseline.stdout), dict(schema=1, dependencies=1, groups=[group], warnings=[]))

    for option, value in [
        ("dockerSidecarImage", pinned_image), ("dockerSidecarImage", candidate_image),
        ("binarySource", "docker"), ("allowedCommands", ["^example$"]),
        ("allowedEnv", ["EXAMPLE"]), ("exposeAllEnv", True),
    ]:
        for policy in ({**config, option: value}, dict(config, packageRules=[{**rule, option: value}])):
            result = plan(policy)
            require(result.returncode == 1 and not result.stdout
                    and result.stderr == b"renovo: invalid or unsupported config\n")


def run(root, binary, public):
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    cases = []
    for project in (ESLINT, PI):
        files = read_files(public / project, inventory[project]["files"])
        cases.append(dict(project=project, raw=files["renovate.json5"], manifest=files["package.json"],
                          workflow=files[WORKFLOW] if project == PI else None))
    reference = capture(root, cases)
    result = {}
    for case in cases:
        project = case["project"]
        facts = reference[project]
        check_effects(project, facts)
        if project == PI:
            check_worker_options(binary, case, facts)

        groups = compare_inspections(binary, case, facts)
        migrated = check_migration(binary, case, facts["original"])
        equal(compare_inspections(binary, migrated, facts), groups)
        result[project] = dict(inspection=facts["inspection"], age_probes=len(facts["ages"]),
                               range_probes=len(facts["ranges"]), check_probes=len(facts["checks"]),
                               manifest_ranges=len(facts["manifest_ranges"]),
                               group_probes=len(groups), grouped=sum(g["grouped"] for g in groups),
                               automerge_intents=sum(g["automerge"] for g in groups),
                               effective_seconds=sorted({row[-1] for row in facts["decisions"]}))
        result[project]["upstream_only"] = {
            "resolved_rules": facts["resolved_rules"], "resolved_managers": facts["resolved_managers"],
            "groups": facts["groups"], "decisions": len(facts["decisions"]),
            "dashboard": True, "actions_pin_digests": True, "maintenance": True,
        }
    return {"revision": REVISION, "projects": result}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--public", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True), args.public), sort_keys=True))
    except Exception as error:
        # The replay driver keeps exit codes and discards stderr. Never emit
        # the child command, arguments, paths, captured output or a traceback.
        print("best practices comparison failed or unavailable", file=sys.stderr)
        if isinstance(error, subprocess.TimeoutExpired):
            return 124
        if isinstance(error, subprocess.CalledProcessError) and -127 <= error.returncode < 0:
            return 128 - error.returncode
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

