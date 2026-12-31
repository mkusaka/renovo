"""Compare pinned Renovate and native plans for public Go pins."""
import json
import os
import re
import subprocess
from datetime import datetime

from compare import load, normalize, require
from groups_oracle import verify
from public_corpus import read_files
from public_go_sums import INVENTORY, requirements


PROJECT = "trending"
PATH = "go.mod"
MODULE = "github.com/motemen/go-loghttp"
CURRENT = "v0.0.0-20231107055348-29ae44b293f4"
CURRENT_DIGEST = "29ae44b293f4"
STABLE = "v0.0.1"
STABLE_DIGEST = "62759503f434" + "1" * 28
GROUPS = {"digest": "go-commits", "patch": "go-releases"}
# Frozen release values and metadata, followed by the required lookup kind.
CASES = (
    ("v0.0.0-20231108055348-62759503f434", "62759503f434", "digest"),
    ("v0.0.0-20231106055348-62759503f434", "62759503f434", None),
    ("v0.0.0-20231108055348-29ae44b293f4", CURRENT_DIGEST, "patch"),
    ("v0.0.0-20231108055348-62759503f434.extra", "62759503f434", "patch"),
    (STABLE, None, "patch"),
)
MODI_CASES = (
    ("github.com/go-git/gcfg", "v1.5.1-0.20230307220236-3a3c6141e376",
     "v1.5.1-0.20230308220236-62759503f434"),
    ("github.com/sergi/go-diff", "v1.3.2-0.20230802210424-5b0b94c5c0d3",
     "v1.3.2-0.20230803210424-4ab92cf65dd2"),
)
MONDAY = 1704067200
SCHEDULE_INSTANTS = tuple(MONDAY + delta for delta in (-1, 0, 3599, 3600, 9 * 3600))
SCHEDULE_CASES = (CASES[0], CASES[-1])
SCHEDULE_WINDOWS = ((False, True, True, False, False), (True,) * len(SCHEDULE_INSTANTS))


def policy(module, dep_type):
    match = dict(matchManagers=["gomod"], matchPackageNames=[module], matchDepTypes=[dep_type])
    rules = [dict(**match, matchUpdateTypes=[kind], groupName=group) for kind, group in GROUPS.items()]
    if dep_type == "indirect":
        rules.insert(0, dict(**match, enabled=True))
    return dict(groupSingleUpdates=True, packageRules=rules)


def schedule_policy():
    config = policy(MODULE, "require")
    config.update(timezone="UTC", gomod=dict(timezone="Asia/Tokyo"))
    config["packageRules"].append(dict(matchManagers=["gomod"], matchPackageNames=[MODULE],
                                       matchUpdateTypes=["digest"], schedule=["* 9 * * MON"]))
    return config


def release_row(version, digest):
    stamp = re.search(r"(\d{14})-[0-9a-f]{12}", version)
    timestamp = (datetime.strptime(stamp[1], "%Y%m%d%H%M%S").isoformat() if stamp
                 else "2023-11-08T05:53:48")
    row = dict(version=version, releaseTimestamp=timestamp + ".000Z")
    if digest is not None:
        row["newDigest"] = digest
    return row


PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/gomod/extract.ts';
import {updateDependency} from './lib/modules/manager/gomod/update.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {hasValidSchedule,isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';
import {reset} from './lib/util/cache/memory/index.ts';
const {source, policy, name, depType, current, currentDigest, catalogs, tagDigests, instants} =
  JSON.parse(readFileSync(0, 'utf8'));
GlobalConfig.set({localDir:process.cwd()});
const managerConfig = getManagerConfig(mergeChildConfig(getConfig(), policy), 'gomod');
const registry = getDatasourceFor('go');
registry.getDigest = async ({packageName}, version) => {
  if (packageName !== name || !Object.hasOwn(tagDigests, version)) throw Error('unexpected digest lookup');
  return tagDigests[version];
};
const reports = [];
for (const releases of catalogs) {
  reset();
  const deps = extractPackageFile(source).deps.filter(dep => dep.depName === name);
  if (deps.length !== 1) throw Error('unexpected declaration');
  const [dep] = deps;
  normalizeDepNames(dep);
  if (dep.packageName !== name || dep.depType !== depType || dep.datasource !== 'go' ||
      dep.currentValue !== current || dep.currentDigest !== currentDigest || dep.versioning !== 'loose' ||
      dep.skipReason)
    throw Error('unexpected Go pin');
  let queried = false;
  registry.getReleases = async ({packageName}) => {
    if (packageName !== name) throw Error('unexpected Go lookup');
    queried = true;
    return {releases: releases.map(row => ({...row}))};
  };
  const config = await applyPackageRules({...managerConfig, ...dep, packageFile:'go.mod'}, 'pre-lookup');
  const {val, err} = (await lookupUpdates(config)).unwrap();
  if (!queried || err || !val || val.warnings.length || val.updates.length > 1)
    throw Error('unexpected Go lookup outcome');
  if (!val.updates.length) {
    reports.push(null);
    continue;
  }
  const [update] = val.updates;
  const effective = await resolveUpdateTypeConfig(config, update.updateType);
  if (!effective.enabled || update.pendingChecks || !update.newValue)
    throw Error('unexpected Go update status');
  const patched = updateDependency({fileContent:source, upgrade:{...dep, ...update}});
  if (!patched || patched === source) throw Error('missing Go edit');
  const report = {kind:update.updateType, group:effective.groupName, next:update.newValue, patched};
  // Project one selected upgrade's schedule using the branch scheduler.
  if (instants.length) {
    if (effective.timezone !== 'Asia/Tokyo' || !hasValidSchedule(effective.schedule)[0])
      throw Error('unexpected Go scheduling policy');
    mock.timers.enable({apis:['Date'],now:instants[0]*1000});
    try {
      report.windows = instants.map(now => {
        mock.timers.setTime(now*1000);
        return isScheduledNow(effective);
      });
    } finally {
      mock.timers.reset();
    }
  }
  reports.push(report);
}
console.log(JSON.stringify({reports}));
"""


def capture(root, source, module=MODULE, current=CURRENT, cases=CASES, dep_type="require",
            *, schedule=False):
    verify(root)
    current_digest = current.rsplit("-", 1)[1]
    current_release = release_row(current, current_digest)
    catalogs = [[current_release, release_row(target, digest)] for target, digest, _ in cases]
    # Proxy pseudo releases have embedded digests. A tag uses the fixture-only adapter.
    tag_digests = {STABLE: STABLE_DIGEST} if dep_type == "require" else {}
    if schedule:
        require((module, current, cases, dep_type) == (MODULE, CURRENT, SCHEDULE_CASES, "require"))
    payload = dict(source=source, policy=schedule_policy() if schedule else policy(module, dep_type),
                   name=module, depType=dep_type, current=current, currentDigest=current_digest,
                   catalogs=catalogs, tagDigests=tag_digests,
                   instants=SCHEDULE_INSTANTS if schedule else ())
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
        input=json.dumps(payload).encode(), check=True, capture_output=True, timeout=120,
    )
    reports = load(result.stdout)["reports"]
    require(isinstance(reports, list) and len(reports) == len(cases))
    for index, ((target, _, kind), row) in enumerate(zip(cases, reports, strict=True)):
        if kind is None:
            require(row is None)
        else:
            expected = dict(kind=kind, group=GROUPS[kind], next=target,
                            patched=source.replace(f"{module} {current}", f"{module} {target}", 1))
            if schedule:
                expected["windows"] = list(SCHEDULE_WINDOWS[index])
                require(all(type(value) is bool for value in row["windows"]))
            require(row == expected)
    return reports


def fixture_catalog(source, module, current):
    pins = requirements(source)
    require(pins[module] == current)
    toolchain, = re.findall(r"^toolchain go(\d+\.\d+\.\d+)$", source, re.MULTILINE)
    releases = {f"go:{name}": [pin] for name, pin in pins.items()}
    releases["golang-version:go"] = [toolchain]
    return releases


def compare(binary, source, reports, module=MODULE, current=CURRENT, cases=CASES, dep_type="require"):
    releases = fixture_catalog(source, module, current)
    changes = 0
    for (candidate, _, _), row in zip(cases, reports, strict=True):
        snapshot = dict(files={PATH: source}, config=json.dumps(policy(module, dep_type)),
                        releases={**releases, f"go:{module}": [current, candidate]})

        def invoke(*args):
            proc = subprocess.run([binary, *args], env={}, timeout=60, capture_output=True, check=True,
                                  input=json.dumps(snapshot).encode())
            require(not proc.stderr)
            return load(proc.stdout)

        groups, warnings = normalize(invoke("plan"), reference=False, require_checked_files=True)
        require(not warnings)
        if row is None:
            require(not groups)
            continue
        update = ("gomod", "go", module, current, PATH, row["next"])
        require(groups == {(row["group"], (update,)): 1})
        patched = invoke("patch", row["group"])
        require(patched == {PATH: row["patched"]})
        snapshot["files"] = patched
        groups, warnings = normalize(invoke("plan"), reference=False, require_checked_files=True)
        require(not groups and not warnings)
        changes += 1
    return dict(cases=len(cases), changes=changes)


def compare_schedule(binary, source, reports):
    releases = fixture_catalog(source, MODULE, CURRENT)
    checks = 0
    for (candidate, _, _), row in zip(SCHEDULE_CASES, reports, strict=True):
        for now, open_window in zip(SCHEDULE_INSTANTS, row["windows"], strict=True):
            snapshot = dict(files={PATH: source}, config=json.dumps(schedule_policy()),
                            releases={**releases, f"go:{MODULE}": [CURRENT, candidate]},
                            time=dict(now=now, published={}))
            proc = subprocess.run([binary, "plan"], env={}, timeout=60, capture_output=True,
                                  check=True, input=json.dumps(snapshot).encode())
            require(not proc.stderr)
            groups, warnings = normalize(load(proc.stdout), reference=False, require_checked_files=True)
            update = ("gomod", "go", MODULE, CURRENT, PATH, row["next"])
            expected = {(row["group"], (update,)): 1} if open_window else {}
            require(not warnings and groups == expected)
            checks += 1
    return checks


def run(root, corpus, binary):
    inventory = load(INVENTORY.read_bytes())
    source = read_files(corpus / PROJECT, {PATH: inventory[PROJECT]["files"][PATH]})[PATH]
    require(requirements(source)[MODULE] == CURRENT and source.count(f"{MODULE} {CURRENT}") == 1)
    results = compare(binary, source, capture(root, source))
    modi = read_files(corpus / "modi", {PATH: inventory["modi"]["files"][PATH]})[PATH]
    pins = requirements(modi)
    for module, current, target in MODI_CASES:
        require(pins[module] == current and modi.count(f"{module} {current} // indirect") == 1)
        cases = ((target, target.rsplit("-", 1)[1], "digest"),)
        reports = capture(root, modi, module, current, cases, "indirect")
        result = compare(binary, modi, reports, module, current, cases, "indirect")
        results = dict(cases=results["cases"] + result["cases"], changes=results["changes"] + result["changes"])
    reports = capture(root, source, cases=SCHEDULE_CASES, schedule=True)
    results["schedule_checks"] = compare_schedule(binary, source, reports)
    return results
