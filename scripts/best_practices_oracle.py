"""Compare explicit holds and separately check upstream effects on pinned public inputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from public_corpus import read_files

ROOT = Path(__file__).resolve().parents[1]
ESLINT = "eslint-plugin-with-tsc-error"
PI = "pi-speed-mode"
WORKFLOW = ".github/workflows/ci.yml"
ESLINT_PROBE_NOW = 1_700_000_000
# Exercise the policy on real declarations with synthetic next releases and
# timestamps. Neither target availability nor lockfile changes are tested.
ESLINT_PATCHES = {
    "@types/eslint": ("^7.2.11", "7.2.12"),
    "@types/estree": ("^0.0.47", "0.0.48"),
    "compare-versions": ("^3.6.0", "3.6.1"),
    "tslib": ("^2.2.0", "2.2.1"),
}
ESLINT_AGES = (None, 260999, 261000)


# Resolve only digest-checked public policies and the pinned fixture matrix.
PROBE = r"""
import {readFileSync} from 'node:fs';
import {isDeepStrictEqual} from 'node:util';
import {mock} from 'node:test';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import npmVersioning from './lib/modules/versioning/npm/index.ts';
import json5 from 'json5';
import {toMs} from './lib/util/pretty-time.ts';
import {getConfig} from './lib/config/defaults.ts';
import {migrateConfig} from './lib/config/migration.ts';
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
async function npmChecks(config) {
  const checks = [];
  for (const updateType of ['major','minor','patch','pinDigest','pin','replacement',
                            'lockFileMaintenance','bump','lockfileUpdate','rollback']) {
    const probe = {manager:'npm',datasource:'npm',depType:'devDependencies',updateType,
      depName:'tool',packageName:'tool',currentValue:'1.2.3',packageFile:'package.json',
      isLockFileMaintenance:updateType === 'lockFileMaintenance'};
    const p = await applyPackageRules({...config,...probe});
    const age = checkMinimumReleaseAge(p,null);
    const sync = calculatePackageManagerMinimumReleaseAgeMs({
      config:p,upgrades:[p],manager:'npm',packageFile:'package.json'});
    checks.push({update_type:updateType,internal_checks_filter:p.internalChecksFilter,
      effective_seconds:age.minimumReleaseAgeMs/1000,missing_timestamp_pending:age.isPending,
      package_manager_floor_seconds:toMs(p.minimumReleaseAgePackageManager)/1000,
      package_manager_sync:p.minimumReleaseAgePackageManagerSync,
      synchronized_age_seconds:sync === null ? null : sync/1000});
  }
  return checks;
}

for (const {project,raw,workflow,manifest,patchProbe,candidateProbes} of JSON.parse(readFileSync(0,'utf8'))) {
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
      const scoped = original[manager] ?? {};
      const policy = Object.keys(scoped).length ? getManagerConfig(full,manager) : full;
      const p = await applyPackageRules({...policy,...probe});
      // Reapply only explicit rules to distinguish repository and rule ages
      // even when the two have equal durations.
      const explicit = await applyPackageRules({...probe,packageRules:original.packageRules ?? []});
      // These probes all use the npm age preset for npm-backed dependencies.
      // Match by presence so an explicit null or an equal duration retains its source.
      const age_source = Object.hasOwn(explicit,'minimumReleaseAge') ? 'package_rule' :
        datasource === 'npm' ? 'npm_preset' :
        Object.hasOwn(scoped,'minimumReleaseAge') ? 'manager' :
        Object.hasOwn(original,'minimumReleaseAge') ? 'repository' : 'default';
      const buffer_source = Object.hasOwn(explicit,'minimumReleaseAgeBuffer') ? 'package_rule' :
        Object.hasOwn(scoped,'minimumReleaseAgeBuffer') ? 'manager' :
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
  const effectsByKey={},matchersByKey={};
  for(const rule of config.packageRules) for(const key of Object.keys(rule)) {
    const table=key.startsWith('match')?matchersByKey:effectsByKey;
    table[key]=(table[key]??0)+1;
  }
  const inventory={root_keys:Object.keys(config).sort(),effects:effectsByKey,matchers:matchersByKey};
  output[project] = {inspection, decisions, ages, inventory, groups:groups.size,
    resolved_rules:config.packageRules.length, resolved_managers:config.customManagers.length};
  if (!manifest && Object.hasOwn(original,'npm')) {
    output[project].checks = await npmChecks(getManagerConfig(full,'npm'));
  }
  if (manifest) {
    // Resolve presets on the other copy. Only the hash-pinned public
    // configurations need an independent, unexpanded migration baseline.
    output[project].original = json5.parse(raw);
    if(project==='pi-speed-mode') {
      const {packageRules}=output[project].original;
      const legacy=structuredClone(packageRules);
      for(const rule of legacy) {
        if(rule.matchManagers) {
          rule.managers=rule.matchManagers.map(value=>value==='custom.regex'?'regex':value);
          delete rule.matchManagers;
        }
        if(rule.matchDatasources) {
          rule.datasources=rule.matchDatasources;
          delete rule.matchDatasources;
        }
      }
      for(const rule of legacy) {
        if(rule.matchDepTypes) {
          rule.depTypeList=rule.matchDepTypes;
          delete rule.matchDepTypes;
        }
        if(rule.matchUpdateTypes) {
          rule.updateTypes=rule.matchUpdateTypes;
          delete rule.matchUpdateTypes;
        }
      }
      const migratedRules=migrateConfig({packageRules:legacy}).migratedConfig.packageRules;
      if(!isDeepStrictEqual(migratedRules,packageRules)) throw Error('legacy public rules changed');
      const legacySelector={depTypeList:['devDependencies'],updateTypes:['patch'],groupName:'tools'};
      const {migratedConfig:selectors}=migrateConfig({packageRules:[legacySelector]});
      if(!isDeepStrictEqual(selectors.packageRules,
          [{matchDepTypes:['devDependencies'],matchUpdateTypes:['patch'],groupName:'tools'}]))
        throw Error('legacy selector mapping differs');
      for(const [depType,updateType,expected] of [
        ['dependencies','patch',undefined],
        ['devDependencies','patch','tools'],
        ['devDependencies','minor',undefined],
      ]) {
        const resolved=await applyPackageRules({manager:'npm',datasource:'npm',depType,updateType,
          packageName:'builder',packageRules:selectors.packageRules});
        if(resolved.groupName!==expected) throw Error('legacy selector decision differs');
      }
      const scopedCases = [
        {packageRules:[{managers:'regex',datasources:'node'}]},
        {npm:{packageRules:[{managers:['npm'],datasources:['npm']}]}},
        {packageRules:[{managers:['regex'],matchManagers:['npm'],
                        datasources:['node'],matchDatasources:['npm']}]},
        {packageRules:[{matchManagers:['npm'],managers:['regex'],
                        matchDatasources:['npm'],datasources:['node']}]},
      ];
      const scopedExpected = [
        {packageRules:[{matchManagers:'regex',matchDatasources:'node'}]},
        {npm:{packageRules:[{matchManagers:['npm'],matchDatasources:['npm']}]}},
        {packageRules:[{matchManagers:['npm'],matchDatasources:['npm']}]},
        {packageRules:[{matchManagers:['custom.regex'],matchDatasources:['node-version']}]},
      ];
      if(!scopedCases.every((row,index)=>
          isDeepStrictEqual(migrateConfig(row).migratedConfig,scopedExpected[index])))
        throw Error('legacy selector boundary changed');
    }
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
    output[project].checks = await npmChecks(npm);
    const originalPolicy = output[project].original;
    if (Object.hasOwn(originalPolicy,'minimumReleaseAgeBehaviour')) throw Error();
    const modified = {...originalPolicy,minimumReleaseAgeBehaviour:'timestamp-optional'};
    const optional = await resolveConfigPresets(modified);
    output[project].modified_optional_checks = await npmChecks(
      getManagerConfig(mergeChildConfig(defaults,optional.config),'npm')
    );
    if (patchProbe) {
      const {now,patches,ages}=patchProbe;
      mock.timers.enable({apis:['Date'],now:now*1000});
      const rows=[];
      for (const dep of extractPackageJson(JSON.parse(manifest),'package.json').deps) {
        normalizeDepNames(dep);
        const proposal=patches[dep.packageName];
        if (!proposal) continue;
        const [current,target]=proposal;
        if(dep.currentValue!==current || dep.datasource!=='npm' ||
            !['dependencies','devDependencies'].includes(dep.depType)) throw Error();
        const kind=classifyRelease(npmVersioning,current.slice(1),target);
        if(kind!=='patch') throw Error();
        const policy=await resolveUpdateTypeConfig({...npm,...dep,manager:'npm',packageFile:'package.json'},kind);
        rows.push({
          name:dep.packageName,
          group:policy.groupName,
          decisions:ages.map(age=>{
            const timestamp=age===null?undefined:new Date((now-age)*1000).toISOString();
            const check=checkMinimumReleaseAge(policy,timestamp);
            return {pending:check.isPending,has_timestamp:check.hasTimestamp};
          }),
        });
      }
      mock.timers.reset();
      output[project].patch_probe=rows;
    }
    if (candidateProbes) {
      // Compare the same real manifest declarations and supplied stable
      // target versions. The clock and timestamps are synthetic; do not
      // derive a reference from a native plan or claim registry availability.
      const declarations = new Map();
      for(const dep of extractPackageJson(JSON.parse(manifest),'package.json').deps) {
        normalizeDepNames(dep);
        const key=JSON.stringify([dep.depType,dep.depName]);
        if(declarations.has(key)) throw Error('ambiguous candidate declaration');
        declarations.set(key,dep);
      }
      mock.timers.enable({apis:['Date'],now:1700000000000});
      try {
        const rows=[],groupRows=[];
        for(const probe of candidateProbes) {
          const dep=declarations.get(JSON.stringify([probe.dep_type,probe.dep_name]));
          if(!dep || dep.skipReason || dep.datasource!=='npm') throw Error('candidate declaration absent');
          const current=dep.currentValue.replace(/^[\^~]/,'');
          const kind=classifyRelease(npmVersioning,current,probe.target);
          if(!['major','minor','patch'].includes(kind)) throw Error('candidate not ordinary');
          const pre=await applyPackageRules({...npm,...dep,manager:'npm',packageFile:'package.json'});
          const policy=await resolveUpdateTypeConfig({...pre,manager:'npm',packageFile:'package.json'},kind);
          const timestamp=probe.publication_age_seconds===null ? null :
            new Date((1700000000-probe.publication_age_seconds)*1000).toISOString();
          const age=checkMinimumReleaseAge(policy,timestamp);
          rows.push({dep_type:dep.depType,update_type:kind,
            configured_range_strategy:pre.rangeStrategy,range_strategy:resolveRangeStrategy(pre),
            effective_seconds:age.minimumReleaseAgeMs/1000,
            has_timestamp:age.hasTimestamp,age_pending:age.isPending,
            automerge:policy.automerge,platform_automerge:policy.platformAutomerge,
            automerge_type:policy.automergeType});
          if(probe.publication_age_seconds===null) {
            if(dep.sourceUrl != null) throw Error('unreviewed source metadata');
            groupRows.push({group_name:policy.groupName??null,group_slug:policy.groupSlug??null});
          }
        }
        output[project].candidate_policy=rows;
        output[project].candidate_groups=groupRows;
      } finally {
        mock.timers.reset();
      }
    }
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
    if "manifest" not in case and "checks" in facts:
        equal(inspect("inspect-best-practices-ages", "--npm-checks"),
              dict(schema=1, full_config_supported=False, decisions=facts["checks"]))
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


def compare_modified_optional_npm_checks(binary, facts):
    # The original policy is independently checked by compare_inspections.
    # Change only this one root value in the diagnostic variant.
    behaviour = "minimumReleaseAgeBehaviour"
    original = facts["original"]
    require(behaviour not in original)
    config = dict(original, minimumReleaseAgeBehaviour="timestamp-optional")
    required = facts["checks"]
    modified = facts["modified_optional_checks"]
    require(len(required) == 10 and any(row["missing_timestamp_pending"] for row in required))
    equal(modified, [dict(row, missing_timestamp_pending=False) for row in required])

    proc = subprocess.run(
        [binary, "inspect-best-practices-ages", "--npm-checks"],
        input=json.dumps(config).encode(), env={}, capture_output=True, check=True, timeout=15,
    )
    require(not proc.stderr)
    equal(load(proc.stdout), dict(schema=1, full_config_supported=False, decisions=modified))

    # The standalone control isolates optional behavior from other unsupported
    # bundle settings. Both controls must fail ordinary planning before any
    # artifact or publication decision is possible.
    standalone = {behaviour: config[behaviour]}
    for policy in (config, standalone):
        payload = json.dumps(dict(config=json.dumps(policy), files={}, releases={})).encode()
        result = subprocess.run([binary, "plan"], input=payload,
                                env={}, capture_output=True, timeout=15)
        require(result.returncode == 1 and not result.stdout
                and result.stderr == b"renovo: invalid or unsupported config\n")
    return dict(decisions=len(modified), plan_rejections=2)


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
        if "matchManagers" in scope:
            scope["managers"] = scope.pop("matchManagers")
        if "matchDatasources" in scope:
            scope["datasources"] = scope.pop("matchDatasources")
        if "matchDepTypes" in scope:
            scope["depTypeList"] = scope.pop("matchDepTypes")
        if "matchUpdateTypes" in scope:
            scope["updateTypes"] = scope.pop("matchUpdateTypes")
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
        for policy in [
            {"packageRules": [{"managers": "regex", "datasources": "node"}]},
            {"packageRules": [{"managers": ["regex"], "matchManagers": ["npm"],
                               "datasources": ["node"], "matchDatasources": ["npm"]}]},
            {"packageRules": [{"matchManagers": ["npm"], "managers": ["regex"],
                               "matchDatasources": ["npm"], "datasources": ["node"]}]},
        ]:
            run(json.dumps(policy).encode(), "migrate", denied=b"renovo: migration failed\n")
        nested = {"npm": {"packageRules": [{"managers": ["npm"], "datasources": ["npm"]}]}}
        nested_raw = json.dumps(nested).encode()
        equal(load(run(nested_raw, "migrate")), nested)
        nested_snapshot = json.dumps(dict(config=nested_raw.decode(), files={}, releases={})).encode()
        run(nested_snapshot, "plan", denied=b"renovo: invalid or unsupported config\n")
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


def compare_eslint_patches(binary, manifest, rows):
    """Compare an explicit native policy projection against the original policy."""
    names = sorted(ESLINT_PATCHES)
    expected = {row["name"]: row for row in rows}
    require(len(rows) == len(names) and sorted(expected) == names)
    for row in rows:
        require(len(row["decisions"]) == len(ESLINT_AGES))

    # Keep exactly the ordered grouping and age behavior under inspection.
    # The full public policy stays rejected by check_migration.
    policy = {
        "extends": ["group:allNonMajor"],
        "rangeStrategy": "bump",
        "minimumReleaseAge": "3 days",
        "minimumReleaseAgeBuffer": "30 minutes",
        "groupSingleUpdates": True,
        "packageRules": [
            {"matchPackageNames": ["*"], "enabled": False},
            {"matchPackageNames": names, "enabled": True},
            {"matchPackageNames": ["@types/**"], "groupName": "definitelyTyped"},
        ],
    }
    snapshot = dict(files={"package.json": manifest}, config=json.dumps(policy),
                    releases={"npm:" + name: [target] for name, (_, target) in ESLINT_PATCHES.items()})
    for index, age in enumerate(ESLINT_AGES):
        published = {} if age is None else {
            "npm:" + name: {target: ESLINT_PROBE_NOW - age} for name, (_, target) in ESLINT_PATCHES.items()
        }
        snapshot["time"] = dict(now=ESLINT_PROBE_NOW, published=published)
        proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                              capture_output=True, check=True, timeout=15, env={})
        require(not proc.stderr)
        report = load(proc.stdout)
        groups, warnings = normalize(report, reference=False, require_checked_files=True)

        reference_groups = {}
        reference_warnings = []
        for name, (current, target) in ESLINT_PATCHES.items():
            row = expected[name]
            case = row["decisions"][index]
            require(case["has_timestamp"] is (age is not None))
            require(case["pending"] is (index < len(ESLINT_AGES) - 1))
            if case["pending"]:
                if not case["has_timestamp"]:
                    reference_warnings.append(f"npm:{name}: missing release timestamp")
                continue
            dep = dict(manager="npm", datasource="npm", name=name, current=current, file="package.json")
            reference_groups.setdefault(row["group"], []).append(dict(dep=dep, next="^" + target))
        reference = dict(schema=1, groups=[
            dict(name=name, updates=updates) for name, updates in reference_groups.items()
        ], warnings=reference_warnings)
        require((groups, warnings) == normalize(reference, reference=True))
    return dict(declarations=len(names), decisions=len(names) * len(ESLINT_AGES), different=0)


def check_inventory(project, observed):
    """Keep the full pinned rule surface visible, not just supported probes."""
    require(project in (PI, ESLINT))
    pi = project == PI
    root = ["configMigration", "customManagers", "dependencyDashboard", "description",
            "ignorePaths", "lockFileMaintenance", "minimumReleaseAge", "npm", "nuget", "packageRules"]
    root += (["$schema", "automerge", "platformAutomerge"] if pi else
             ["commitBodyTable", "postUpdateOptions", "prConcurrentLimit", "prHourlyLimit", "rangeStrategy"])
    effects = dict(
        semanticCommitType=16, description=509 if pi else 508,
        groupName=540 if pi else 538, commitMessageTopic=2, groupSlug=5 if pi else 6,
        prBodyColumns=1, replacementName=165, replacementVersion=157,
        extractVersion=1, versioning=23, replacementNameTemplate=5,
        replacementVersionTemplate=1, prBodyNotes=7, commitMessageExtra=1,
        allowedVersions=10, versionCompatibility=2, enabled=5, overrideDatasource=1,
        registryUrls=1, isVulnerabilityAlert=2, schedule=2, changelogUrl=8,
        prBodyDefinitions=3, pinDigests=3, rangeStrategy=1,
        abandonmentThreshold=4, internalChecksFilter=1, minimumReleaseAge=10 if pi else 5)
    if pi:
        effects.update(automerge=4, automergeType=4)
    matchers = dict(
        matchPackageNames=281 if pi else 283, matchDepTypes=21 if pi else 19,
        matchDatasources=240 if pi else 239, matchManagers=28 if pi else 24,
        matchJsonata=8, matchSourceUrls=464, matchUpdateTypes=507 if pi else 503,
        matchDepNames=6, matchCurrentVersion=118, matchCurrentValue=19)
    equal(observed, dict(root_keys=sorted(root), effects=effects, matchers=matchers))
    return dict(root_options=len(root), rule_effect_types=len(effects),
                matcher_types=len(matchers), group_rules=effects["groupName"],
                replacement_rules=effects["replacementName"],
                source_selectors=matchers["matchSourceUrls"])


def candidate_probes(manifest):
    """Construct fixed ordinary candidates from every stable literal npm declaration."""
    package = json.loads(manifest)
    probes = []

    def append(section, name, version):
        # The wildcard peer declarations are independently covered by the
        # manifest-range lane; they do not supply a numeric lower bound.
        if version == "*" and section == "peerDependencies":
            return
        if version.startswith("npm:"):
            _, version = version.removeprefix("npm:").rsplit("@", 1)
        numbers = version.removeprefix("^").removeprefix("~").split(".")
        require(len(numbers) == 3 and all(s.isascii() and s.isdecimal() for s in numbers))
        major, minor, patch = map(int, numbers)
        for target in (f"{major}.{minor}.{patch + 1}", f"{major}.{minor + 1}.0", f"{major + 1}.0.0"):
            for age in (None, -1, 260999, 261000, 606599, 606600):
                probes.append(dict(dep_type=section, dep_name=name, target=target,
                                   publication_age_seconds=age))

    for section in ("dependencies", "devDependencies", "optionalDependencies", "peerDependencies"):
        for name, version in package.get(section, {}).items():
            append(section, name, version)
    if "packageManager" in package:
        name, version = package["packageManager"].split("@", 1)
        append("packageManager", name, version)
    require(probes)
    return probes


def compare_candidates(binary, case, facts):
    candidates = case["candidateProbes"]
    require(candidates == candidate_probes(case["manifest"]))
    decisions = facts["candidate_policy"]
    require(len(decisions) == len(candidates))
    request = dict(schema=1,config=case["raw"],manifest=case["manifest"],candidates=candidates)
    proc = subprocess.run([binary, "inspect-best-practices-candidates"],
                          input=json.dumps(request).encode(), env={}, capture_output=True,
                          check=True, timeout=15)
    require(not proc.stderr)
    equal(load(proc.stdout), dict(schema=1, full_config_supported=False, decisions=decisions))
    return len(decisions)


def compare_candidate_groups(binary, case, facts, catalog):
    # Group assignment is independent of the synthetic publication timestamp.
    # Check one row for each declaration and update kind, with explicit absent
    # source metadata. The separate monorepo oracle exercises source URLs.
    selected = [probe for probe in case["candidateProbes"]
                if probe["publication_age_seconds"] is None]
    observed = facts["candidate_groups"]
    require(selected and len(selected) == len(observed))
    candidates = []
    for probe, group in zip(selected, observed, strict=True):
        require(set(group) == {"group_name", "group_slug"})
        candidates.append(dict(dep_type=probe["dep_type"], dep_name=probe["dep_name"],
                               target=probe["target"], source_url=None,
                               expected_group_name=group["group_name"],
                               expected_group_slug=group["group_slug"]))
    request = dict(schema=1, config=case["raw"], manifest=case["manifest"],
                   catalog=catalog, candidates=candidates)
    proc = subprocess.run([binary, "inspect-best-practices-candidate-groups"],
                          input=json.dumps(request).encode(), env={}, capture_output=True,
                          check=True, timeout=30)
    require(not proc.stderr)
    equal(load(proc.stdout), dict(schema=1, full_config_supported=False, group_rules=536,
                                 checked=len(candidates), mismatches=[]))
    return len(candidates)


def run(root, binary, public):
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    cases = []
    for project in (ESLINT, PI):
        files = read_files(public / project, inventory[project]["files"])
        case = dict(project=project, raw=files["renovate.json5"], manifest=files["package.json"],
                    workflow=files[WORKFLOW] if project == PI else None,
                    candidateProbes=candidate_probes(files["package.json"]))
        if project == ESLINT:
            case["patchProbe"] = dict(now=ESLINT_PROBE_NOW, patches=ESLINT_PATCHES, ages=ESLINT_AGES)
        cases.append(case)
    reference = capture(root, cases)
    catalog = (root / "lib/data/monorepo.json").read_bytes().decode("utf-8")
    result = {}
    for case in cases:
        project = case["project"]
        facts = reference[project]
        check_effects(project, facts)
        inventory = check_inventory(project, facts["inventory"])
        if project == PI:
            check_worker_options(binary, case, facts)

        groups = compare_inspections(binary, case, facts)
        migrated = check_migration(binary, case, facts["original"])
        equal(compare_inspections(binary, migrated, facts), groups)
        observations = compare_candidates(binary, case, facts)
        equal(compare_candidates(binary, migrated, facts), observations)
        group_checks = compare_candidate_groups(binary, case, facts, catalog)
        equal(compare_candidate_groups(binary, migrated, facts, catalog), group_checks)
        result[project] = dict(inspection=facts["inspection"], age_probes=len(facts["ages"]),
                               range_probes=len(facts["ranges"]), check_probes=len(facts["checks"]),
                               manifest_ranges=len(facts["manifest_ranges"]),
                               group_probes=len(groups), grouped=sum(g["grouped"] for g in groups),
                               automerge_intents=sum(g["automerge"] for g in groups),
                               effective_seconds=sorted({row[-1] for row in facts["decisions"]}))
        result[project]["candidate_policy_observations"] = observations
        result[project]["candidate_group_checks"] = group_checks
        result[project]["resolved_inventory"] = inventory
        result[project]["modified_optional_npm_checks"] = compare_modified_optional_npm_checks(
            binary, facts)
        if project == ESLINT:
            result[project]["manifest_patch_probe"] = compare_eslint_patches(
                binary, case["manifest"], facts["patch_probe"])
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

