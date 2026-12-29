"""Replay the pinned workflow's service and container images offline."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify

FILE = ".github/workflows/images.yml"
PINS = {
    "node": ("container", "16-bullseye", "18-bullseye", 2),
    "redis": ("service", "5", "6", 1),
    "postgres": ("service", "10", "11", 1),
}
RULES = [dict(matchDepTypes=[kind], groupName=kind) for kind in ("container", "service")]
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {actionsLockFile} from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import {buildCacheKey} from './lib/util/cache/package/key.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {compile} from './lib/util/template/index.ts';
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const {source,file,pins,packageRules} = JSON.parse(readFileSync(0,'utf8'));
const {deps} = await extractPackageFile(source,file,{});
const rows = await Promise.all(deps.map(async dep => {
  const {depType,datasource,depName,packageName,currentValue,replaceString,skipReason} = dep;
  if (depType === 'github-runner') return [depType,depName,currentValue,skipReason];
  if (datasource !== 'docker' || skipReason || dep.currentDigest) throw Error('Expected image tag');
  const policy = await applyPackageRules({...dep,manager:'github-actions',packageFile:file,packageRules});
  if (policy.groupName !== depType) throw Error('Unexpected grouping');
  const name = packageName ?? depName;
  const after = compile(dep.autoReplaceStringTemplate,{...dep,newValue:pins[name][2]});
  return [depType,name,currentValue,replaceString,after];
}));
console.log(JSON.stringify({rows}));
"""


def reference(root):
    verify(root)
    with tarfile.open(root / "renovate.tgz") as archive:
        base = f"renovate-{REVISION}/lib/modules/manager/github-actions/__fixtures__"
        entry = archive.getmember(f"{base}/workflow_1.yml")
        require(entry.isfile() and entry.size < 100_000)
        raw = archive.extractfile(entry).read().decode()
    marker = "  container-job:\n"
    require(raw.count(marker) == 1)
    source = "jobs:\n" + marker + raw.split(marker)[1]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(dict(file=FILE, source=source, pins=PINS, packageRules=RULES)).encode(),
        check=True, timeout=150, capture_output=True,
    )
    rows = load(proc.stdout)["rows"]
    expected = source
    for name, (kind, current, target, count) in PINS.items():
        before, after = f"{name}:{current}", f"{name}:{target}"
        for _ in range(count):
            rows.remove([kind, name, current, before, after])
        require(source.count(before) == count)
        expected = expected.replace(before, after)
    require(rows == [["github-runner", "ubuntu", "latest", "invalid-version"]] * 2)
    return source, expected


def compare(source, expected, binary):
    inputs = dict(files={FILE: source}, releases={"docker:" + name: [pin[2]] for name, pin in PINS.items()},
                  config="{versioning:'docker',separateMajorMinor:false,groupName:'workflow images'}")
    with tempfile.TemporaryDirectory() as work:
        def invoke(*args):
            proc = subprocess.run([binary, *args], input=json.dumps(inputs).encode(),
                                  cwd=work, env={}, timeout=30, check=True, capture_output=True)
            return json.loads(proc.stdout)

        def dependencies(position):
            return [dict(manager="github-actions", datasource="docker", name=name, file=FILE, current=pin[position])
                    for name, pin in PINS.items()]

        deps = dependencies(1)
        require(invoke("extract") == deps)
        plan = invoke("plan")
        require(plan["dependencies"] == 3 and not plan["warnings"])
        group, = plan["groups"]
        updates = [update for job in group["jobs"] for update in job["updates"]]
        for dep in deps:
            updates.remove(dict(dep=dep, next=PINS[dep["name"]][2]))
        require(not updates)
        inputs["files"] = invoke("patch", group["name"])
        require(inputs["files"] == {FILE: expected})
        require(invoke("extract") == dependencies(2))
        again = invoke("plan")
        require(again["dependencies"] == 3 and not again["groups"] and not again["warnings"])

        inputs["files"] = {FILE: source}
        inputs["config"] = json.dumps(dict(versioning="docker", separateMajorMinor=False,
                                           groupSingleUpdates=True, packageRules=RULES))
        grouped = invoke("plan")
        require(not grouped["warnings"] and grouped["dependencies"] == 3)
        require(sorted(g["name"] for g in grouped["groups"]) == ["container", "service"])
        for label in ("container", "service"):
            projected = source
            for name, (kind, current, target, _) in PINS.items():
                if kind == label:
                    projected = projected.replace(f"{name}:{current}", f"{name}:{target}")
            require(invoke("patch", label) == {FILE: projected})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        compare(*reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, updates=3, occurrences=4, held_runners=2, typed_groups=2), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Action service reference verification failed")


if __name__ == "__main__":
    main()
