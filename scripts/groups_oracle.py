#!/usr/bin/env python3
"""Capture pinned Renovate package rules and branch grouping for a synthetic npm fixture."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

from compare import REVISION, load, normalize, require
from semver_oracle import ARCHIVE_SHA256

FIXTURE = Path(__file__).resolve().parents[1] / "fixtures/oracle/groups.snapshot.json"

PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
const snapshot = JSON.parse(readFileSync(0, 'utf8'));
let options = JSON.parse(snapshot.config);
if (options.extends) {
  const profiles = [
    ['group:all', ...[
      'arrow-rs', 'astro', 'aws-cdk', 'axum',
      'nuxtjs', 'opentelemetry-rust', 'opentelemetry-rust-contrib', 'prisma',
      'rust-analyzer', 'rust-futures', 'rust-wasm-bindgen', 'sentry-rust',
      'tanstack-form', 'tanstack-query', 'tanstack-router', 'tanstack-table',
      'tanstack-virtual', 'tokio-prost', 'turbo', 'vue-language-tools'
    ].map(id => 'group:' + id + 'Monorepo')],
    ['group:all', 'group:reactMonorepo', 'group:jestMonorepo'],
    ['group:linters', 'group:jsTest', 'group:oxlintMonorepo'],
    ['group:all', 'group:allApollographql', 'group:remark', 'group:vitePlus',
      'group:gatsbyMonorepo', 'group:polymer', 'group:primer', 'group:socketio',
      'group:glimmer', 'group:fusionjs']
  ];
  const allowed = profiles.map(extendsList => ({extends: extendsList}))
    .find(profile => JSON.stringify(options) === JSON.stringify(profile));
  if (!allowed) throw Error('Unexpected presets');
  const {resolveConfigPresets} = await import('./lib/config/presets/index.ts');
  options = (await resolveConfigPresets(allowed)).config;
}
const config = mergeChildConfig(
  {...getConfig(), errors: [], warnings: [], semanticCommits: 'disabled'},
  options
);
// One fixed nested synthetic fixture also exercises directory templates.
const file = Object.hasOwn(snapshot.files, 'package.json') ? 'package.json' : 'app/front-admin/package.json';
const manifest = JSON.parse(snapshot.files[file]);
const extracted = extractPackageJson(manifest, file);
if (extracted.deps.length !== Object.keys(manifest.dependencies).length) {
  throw Error('Unexpected extraction result');
}
for (const dep of extracted.deps) {
  normalizeDepNames(dep);
  const key = dep.datasource + ':' + dep.depName;
  const releases = snapshot.releases[key];
  if (snapshot.sources?.[key]) dep.sourceUrl = snapshot.sources[key];
  if (dep.currentValue !== '1.0.0' || releases.length !== 1 || releases[0] !== '1.1.0') {
    throw Error('Expected a single synthetic minor release');
  }
  const next = releases[0];
  dep.updates = [{newValue: next, newVersion: next, newMajor: 1, updateType: 'minor'}];
}
const result = await branchifyUpgrades(config, {npm: [{...extracted, packageFile: file}]});
if (result.errors.length || result.warnings.length) throw Error('Unexpected diagnostic');
const groups = result.branches.map(branch => ({
  name: branch.groupName,
  updates: branch.upgrades.map(u => ({
    dep: {manager: u.manager, datasource: u.datasource, name: u.depName,
          current: u.currentValue, file: u.packageFile},
    next: u.newValue
  }))
}));
console.log(JSON.stringify({groups, warnings: result.warnings}));
"""


def verify(root):
    archive = root / "renovate.tgz"
    with archive.open("rb") as source:
        require(hashlib.file_digest(source, "sha256").hexdigest() == ARCHIVE_SHA256)
        source.seek(0)
        with tarfile.open(fileobj=source, mode="r:gz") as package:
            for item in package:
                if not item.isfile():
                    continue
                folder, _, name = item.name.partition("/")
                require(folder == f"renovate-{REVISION}")
                if name in ("pnpm-lock.yaml", "package.json", "lib/data/monorepo.json") or (
                    name.startswith("lib/") and name.endswith(".ts") and not name.endswith(".spec.ts")
                ):
                    require((root / name).read_bytes() == package.extractfile(item).read())


def capture(root, snapshot):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
                       "LOG_LEVEL": "fatal"},
        input=snapshot, capture_output=True, timeout=300, check=True,
    )
    result = load(proc.stdout)
    result.update(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(snapshot).hexdigest())
    normalize(result, reference=True)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Prepared and pinned Renovate source directory")
    cases = parser.add_mutually_exclusive_group()
    cases.add_argument("--monorepos", action="store_true", help="Resolve explicit source repository presets")
    cases.add_argument("--ecosystems", action="store_true", help="Resolve mixed ecosystem grouping presets")
    cases.add_argument("--sources", action="store_true", help="Resolve source URL grouping presets")
    cases.add_argument("--presets", action="store_true", help="Resolve built-in grouping presets")
    cases.add_argument("--templates", action="store_true", help="Use the group template fixture")
    args = parser.parse_args()
    fixture = FIXTURE.with_name("templates.snapshot.json") if args.templates else FIXTURE
    if args.monorepos:
        fixture = FIXTURE.with_name("monorepos.snapshot.json")
    if args.ecosystems:
        fixture = FIXTURE.with_name("ecosystems.snapshot.json")
    if args.sources:
        fixture = FIXTURE.with_name("sources.snapshot.json")
    if args.presets:
        fixture = FIXTURE.with_name("presets.snapshot.json")
    try:
        print(json.dumps(capture(args.root.resolve(), fixture.read_bytes()), indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        print(f"Grouping capture failed ({type(exc).__name__})", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
