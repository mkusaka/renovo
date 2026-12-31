"""Compare installed age grouping and candidate age holds on public pnpm locks."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from age_migration_oracle import call
from compare import load, normalize, require
from groups_oracle import verify
from public_corpus import read_files


NOW = 1_700_000_000
LOCK = "pnpm-lock.yaml"
MANIFEST = "package.json"
CASES = {
    "pi-speed-mode": ("@earendil-works/pi-coding-agent", "devDependencies", "1.8.0", "1.11.0", "1.12.0"),
    "mcp-shell-server": ("commander", "dependencies", "13.1.0", "13.1.0", "13.2.0"),
}
AGES = [(older, candidate)
        for older in (2 * 86400 - 1, 2 * 86400)
        for candidate in (86400 - 1, 86400)]

PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GlobalConfig} from './lib/config/global.ts';
import {getLockedVersions} from './lib/modules/manager/npm/extract/post/locked-versions.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
const {directory,packageFile,lock,name,depType,spec,now,ages,rules,minimumReleaseAge}=
  JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:directory});
mock.timers.enable({apis:['Date'],now:now*1000});
const dep={depName:name,packageName:name,depType,currentValue:spec,datasource:'npm'};
await getLockedVersions([{packageFile,managerData:{pnpmLockFile:lock},deps:[dep]}]);
const groups=[];
for (const [installedAge,candidateAge] of ages) {
  const currentVersionTimestamp=new Date((now-installedAge)*1000).toISOString();
  const group=await applyPackageRules({...dep,manager:'npm',packageFile,groupName:'recent',
    currentVersionTimestamp,packageRules:rules});
  const timestamp=new Date((now-candidateAge)*1000).toISOString();
  const release=checkMinimumReleaseAge({
    minimumReleaseAge,minimumReleaseAgeBuffer:null,minimumReleaseAgeBehaviour:'timestamp-required',
  },timestamp);
  groups.push(release.isPending?null:group.groupName);
}
console.log(JSON.stringify({lockedVersion:dep.lockedVersion,groups}));
"""


def policy(name):
    return dict(
        rangeStrategy="bump", groupName="recent", minimumReleaseAge="1 day",
        minimumReleaseAgeBuffer=None, packageRules=[
            dict(matchPackageNames=["*"], enabled=False),
            dict(matchPackageNames=[name], enabled=True),
            dict(matchPackageNames=[name], matchCurrentAge=">= 2 days", groupName="aged"),
        ],
    )


def capture(root, files, case, *, prefix=""):
    name, dep_type, floor, locked, _ = case
    spec = "^" + floor
    manifest = prefix + MANIFEST
    lock = prefix + LOCK
    require(load(files[manifest])[dep_type][name] == spec)
    config = policy(name)
    with TemporaryDirectory() as directory:
        lock_path = Path(directory) / lock
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        lock_path.write_bytes(files[lock].encode())
        payload = dict(directory=directory, packageFile=manifest, lock=lock,
                       name=name, depType=dep_type, spec=spec, now=NOW,
                       ages=AGES, rules=config["packageRules"], minimumReleaseAge=config["minimumReleaseAge"])
        process = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + directory,
             "--input-type=module", "-e", PROBE], cwd=root, input=json.dumps(payload).encode(),
            env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=120)
    reference = load(process.stdout)
    require(reference == dict(lockedVersion=locked, groups=[None, "recent", None, "aged"]))
    return reference["groups"]


def compare(binary, files, case, labels, *, prefix=""):
    name, _, floor, locked, target = case
    key = "npm:" + name
    config = json.dumps(policy(name))
    for (installed_age, candidate_age), label in zip(AGES, labels, strict=True):
        # A timestamp on the floor must not make a newer installed pin older.
        published = {floor: NOW - 200000, locked: NOW - installed_age, target: NOW - candidate_age}
        payload = dict(files=files, config=config, releases={key: [target]},
                       time=dict(now=NOW, published={key: published}))
        plan = call(binary, ["plan"], payload)
        groups, warnings = normalize(plan, reference=False, require_checked_files=True)
        update = ("npm", "npm", name, "^" + floor, prefix + MANIFEST, "^" + target)
        require(groups == ({} if label is None else {(label, (update,)): 1}))
        require(not warnings and not plan.get("workspaces"))


def run(root, binary, corpus):
    verify(root)
    inventory = load((Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json").read_bytes())
    for project, case in CASES.items():
        hashes = {path: inventory[project]["files"][path] for path in (MANIFEST, LOCK)}
        files = read_files(corpus / project, hashes)
        for prefix in ("", f"tools/{project}/"):
            placed = {prefix + path: source for path, source in files.items()}
            reference = capture(root, placed, case, prefix=prefix)
            compare(binary, placed, case, reference, prefix=prefix)
    return 2 * len(CASES) * len(AGES)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True, help="prepared pinned Renovate checkout")
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(dict(pnpm_standalone_age_guards=run(
            args.root, args.binary.resolve(strict=True), args.corpus))))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "public pnpm candidate and installed age comparison failed\n")
