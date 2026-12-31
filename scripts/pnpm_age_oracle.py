"""Compare pnpm importer selection and grouping-only age rules using a synthetic v9 lock."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from age_migration_oracle import call
from compare import load, normalize, require
from groups_oracle import verify


NOW = 1700000000
PINS = {"apps/api/package.json": "1.1.0", "apps/web/package.json": "1.0.1"}
RULES = [{"matchCurrentAge": ">= 1 day", "groupName": "aged"}]
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GlobalConfig} from './lib/config/global.ts';
import {getLockedVersions} from './lib/modules/manager/npm/extract/post/locked-versions.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const {directory,paths,clock,history,rules,linked}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:directory});
mock.timers.enable({apis:['Date'],now:clock*1000});
const files=paths.map(packageFile=>({
  packageFile,managerData:{pnpmLockFile:'pnpm-lock.yaml'},
  deps:[{depName:'demo',depType:'devDependencies',currentValue:'^1.0.0',datasource:'npm'}]
}));
if (linked) files[0].deps.push({depName:'web',depType:'devDependencies',currentValue:linked,datasource:'npm'});
await getLockedVersions(files);
if (linked && files[0].deps[1].lockedVersion !== undefined) throw Error('unexpected registry version');
const observations=[];
for (const published of history) {
  const groups={};
  for(const {packageFile,deps:[dep]} of files) {
    const currentVersionTimestamp=new Date(published[dep.lockedVersion]*1000).toISOString();
    const result=await applyPackageRules({...dep,manager:'npm',packageFile,
      currentVersionTimestamp,groupName:'recent',packageRules:rules});
    groups[packageFile]=result.groupName;
  }
  observations.push({published,groups});
}
console.log(JSON.stringify({observations,pins:Object.fromEntries(
  files.map(f=>[f.packageFile,f.deps[0].lockedVersion]))}));
"""


def capture(root, files, *, linked=None):
    verify(root)
    history = [{"1.0.1": NOW - a, "1.1.0": NOW - b}
               for a, b in ((86400, 86399), (86399, 86400), (86401, 86400), (86399, 86398))]
    with TemporaryDirectory() as directory:
        (Path(directory) / "pnpm-lock.yaml").write_text(files["pnpm-lock.yaml"], encoding="utf-8")
        payload = dict(directory=directory, paths=list(PINS), clock=NOW, history=history, rules=RULES, linked=linked)
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + directory,
             "--input-type=module", "-e", PROBE], cwd=root, input=json.dumps(payload).encode(),
            env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=120)
    report = load(result.stdout)
    require(report["pins"] == PINS)
    expected = [dict(published=row, groups={path: "aged" if NOW - row[pin] >= 86400 else "recent"
                                            for path, pin in PINS.items()}) for row in history]
    require(report["observations"] == expected)
    return report["observations"]


def compare_plans(binary, files, observations, *, linked=False):
    releases = {"npm:demo": ["1.2.0"]}
    if linked:
        releases["npm:web"] = ["9.0.0"]
    count = 0
    for row in observations:
        config = dict(rangeStrategy="bump", groupName="recent", packageRules=RULES)
        plan = call(binary, ["plan"], dict(files=files, config=json.dumps(config),
                    releases=releases,
                    time=dict(now=NOW, published={"npm:demo": row["published"]})))
        groups, warnings = normalize(plan, reference=False, require_checked_files=True)
        # A local workspace link must never enter the registry inventory.
        require(not warnings and plan["dependencies"] == 2)
        affected = {}
        for path, label in sorted(row["groups"].items()):
            affected.setdefault(label, []).append(path)
        expected = {(label, tuple(("npm", "npm", "demo", "^1.0.0", path, "^1.2.0")
                                  for path in paths)): 1 for label, paths in affected.items()}
        require(groups == expected)
        owner, = plan["workspaces"]
        require(owner["manager"] == "pnpm" and owner["root"] == "." and owner["manifest"] == "pnpm-workspace.yaml"
                and owner["members"] == sorted(PINS) and owner["lockfile"] == "pnpm-lock.yaml")
        shared = owner["shared_lock"]
        require(shared == dict(affected_groups=affected, conflicts=[], blockers=["shared_resolution_disabled"]))
        count += len(PINS)
    return count


def fixture(pins=PINS, names=("demo",)):
    files = {path: json.dumps(dict(name=Path(path).parent.name, private=True,
                                   devDependencies=dict.fromkeys(names, "^1.0.0"))) for path in pins}
    files["pnpm-workspace.yaml"] = "packages: ['apps/*']\n"
    lock = ["lockfileVersion: '9.0'", "", "settings:", "  autoInstallPeers: true",
            "  excludeLinksFromLockfile: false", "", "importers:", ""]
    for path, pin in pins.items():
        lock.extend([f"  {Path(path).parent}:", "    devDependencies:"])
        for name in names:
            lock.extend([f"      {name}:", "        specifier: ^1.0.0", f"        version: {pin}"])
        lock.append("")
    keys = [f"{name}@{pin}" for name in names for pin in sorted(set(pins.values()))]
    lock.extend(["packages:", ""])
    for key in keys:
        lock.extend([f"  {key}:", "    resolution: {integrity: sha512-" + "A" * 86 + "==}", ""])
    lock.extend(["snapshots:", ""])
    for key in keys:
        lock.extend([f"  {key}: {{}}", ""])
    files["pnpm-lock.yaml"] = "\n".join(lock)
    return files


def run(root, binary):
    files = fixture()
    count = compare_plans(binary, files, capture(root, files))
    for shorthand in ("workspace:*", "workspace:^", "workspace:~"):
        linked = with_link(files, shorthand)
        reports = capture(root, linked, linked=shorthand)
        count += compare_plans(binary, linked, reports, linked=True)
    return count


def with_link(files, shorthand):
    files = files.copy()
    api = "apps/api/package.json"
    manifest = json.loads(files[api])
    manifest["devDependencies"]["web"] = shorthand
    files[api] = json.dumps(manifest)
    anchor = "        version: 1.1.0"
    files["pnpm-lock.yaml"] = files["pnpm-lock.yaml"].replace(
        anchor, anchor + f"\n      web:\n        specifier: {shorthand}\n        version: link:../web", 1)
    return files


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(dict(pnpm_age_decisions=run(args.root, args.binary))))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "pnpm importer age comparison failed\n")
