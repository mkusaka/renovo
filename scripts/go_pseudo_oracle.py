"""Compare pinned Renovate and native plans for the public trending Go pin."""
import json
import os
import re
import subprocess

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
POLICY = dict(groupSingleUpdates=True, packageRules=[
    dict(matchManagers=["gomod"], matchPackageNames=[MODULE], matchUpdateTypes=[kind], groupName=group)
    for kind, group in GROUPS.items()
])
PROBE = """
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/gomod/extract.ts';
import {updateDependency} from './lib/modules/manager/gomod/update.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
const {source, policy, name, current, currentDigest, catalogs, tagDigests} = JSON.parse(readFileSync(0, 'utf8'));
GlobalConfig.set({localDir:process.cwd()});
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
  if (dep.packageName !== name || dep.depType !== 'require' || dep.datasource !== 'go' ||
      dep.currentValue !== current || dep.currentDigest !== currentDigest || dep.versioning !== 'loose' ||
      dep.skipReason)
    throw Error('unexpected Go pin');
  let queried = false;
  registry.getReleases = async ({packageName}) => {
    if (packageName !== name) throw Error('unexpected Go lookup');
    queried = true;
    return {releases: releases.map(row => ({...row}))};
  };
  const config = await applyPackageRules({...getConfig(), ...policy, ...dep, manager:'gomod',
                                         packageFile:'go.mod'}, 'pre-lookup');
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
  reports.push({kind:update.updateType, group:effective.groupName, next:update.newValue, patched});
}
console.log(JSON.stringify({reports}));
"""


def capture(root, source):
    verify(root)
    current_release = dict(version=CURRENT, newDigest=CURRENT_DIGEST, releaseTimestamp="2023-11-07T05:53:48.000Z")
    catalogs = []
    for target, digest, _ in CASES:
        # Proxy pseudo releases carry their commit in the catalog. A tag
        # instead resolves through the fixture-only getDigest adapter.
        day = "06" if "20231106" in target else "08"
        release = dict(version=target, releaseTimestamp=f"2023-11-{day}T05:53:48.000Z")
        if digest is not None:
            release["newDigest"] = digest
        catalogs.append([current_release, release])
    payload = dict(source=source, policy=POLICY, name=MODULE, current=CURRENT,
                   currentDigest=CURRENT_DIGEST, catalogs=catalogs, tagDigests={STABLE: STABLE_DIGEST})
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
        input=json.dumps(payload).encode(), check=True, capture_output=True, timeout=120,
    )
    reports = load(result.stdout)["reports"]
    require(isinstance(reports, list) and len(reports) == len(CASES))
    for (target, _, kind), row in zip(CASES, reports, strict=True):
        if kind is None:
            require(row is None)
        else:
            require(row == dict(kind=kind, group=GROUPS[kind], next=target,
                                patched=source.replace(f"{MODULE} {CURRENT}", f"{MODULE} {target}", 1)))
    return reports


def compare(binary, source, reports):
    pins = requirements(source)
    require(pins[MODULE] == CURRENT)
    toolchain, = re.findall(r"^toolchain go(\d+\.\d+\.\d+)$", source, re.MULTILINE)
    releases = {f"go:{name}": [pin] for name, pin in pins.items()}
    releases["golang-version:go"] = [toolchain]
    changes = 0
    for (candidate, _, _), row in zip(CASES, reports, strict=True):
        snapshot = dict(files={PATH: source}, config=json.dumps(POLICY),
                        releases={**releases, f"go:{MODULE}": [CURRENT, candidate]})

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
        update = ("gomod", "go", MODULE, CURRENT, PATH, row["next"])
        require(groups == {(row["group"], (update,)): 1})
        patched = invoke("patch", row["group"])
        require(patched == {PATH: row["patched"]})
        snapshot["files"] = patched
        groups, warnings = normalize(invoke("plan"), reference=False, require_checked_files=True)
        require(not groups and not warnings)
        changes += 1
    return dict(cases=len(CASES), changes=changes)


def run(root, corpus, binary):
    inventory = load(INVENTORY.read_bytes())
    source = read_files(corpus / PROJECT, {PATH: inventory[PROJECT]["files"][PATH]})[PATH]
    require(requirements(source)[MODULE] == CURRENT and source.count(f"{MODULE} {CURRENT}") == 1)
    return compare(binary, source, capture(root, source))
