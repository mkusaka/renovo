"""Check Docker action steps against the pinned GitHub Actions extractor."""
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

FILE = ".github/workflows/ci.yml"
RULES = [dict(matchDepTypes=["docker"], groupName="steps")]
PROBE = """
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/github-actions/extract.ts';
import { actionsLockFile } from './lib/modules/manager/github-actions/common.ts';
import * as memory from './lib/util/cache/memory/index.ts';
import { buildCacheKey } from './lib/util/cache/package/key.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { compile } from './lib/util/template/index.ts';
// The synthetic repository contains one workflow and no actions lockfile.
memory.init();
memory.set(buildCacheKey('github-actions', actionsLockFile), Promise.resolve({type:'missing'}));
const rows = [];
const {cases,packageRules} = JSON.parse(readFileSync(0,'utf8'));
for (const [file,source,newValue] of cases) {
  const extracted = await extractPackageFile(source,file,{});
  if (extracted.deps.length !== 1) throw Error('Unexpected workflow dependencies');
  const [dep] = extracted.deps;
  const {depType,datasource,packageName,currentValue,currentDigest,replaceString} = dep;
  if (dep.skipReason || depType !== 'docker' || datasource !== 'docker') throw Error('Expected Docker step');
  const policy = await applyPackageRules({...dep,manager:'github-actions',packageFile:file,packageRules});
  if (policy.groupName !== 'steps') throw Error('Unexpected grouping');
  const after = newValue ? compile(dep.autoReplaceStringTemplate,{...dep,newValue}) : null;
  rows.push({name:packageName,current:currentValue ?? null,pinned:Boolean(currentDigest),before:replaceString,after});
}
console.log(JSON.stringify({rows}));
"""


def cases(root):
    # Read only the isolated reference lines from the verified source archive.
    # No workflow code from the reference checkout is copied or executed.
    with tarfile.open(root / "renovate.tgz") as archive:
        def uses(index):
            folder = f"renovate-{REVISION}/lib/modules/manager/github-actions/__fixtures__"
            entry = archive.getmember(f"{folder}/workflow_{index}.yml")
            require(entry.isfile() and entry.size < 100_000)
            return [line.strip() for line in archive.extractfile(entry).read().decode().splitlines()
                    if line.strip().startswith("uses:") and "docker://" in line]

        quoted, = uses(3)
        untagged, digest = uses(1)

    return (
        (quoted, "busybox", "1.37.0-glibc", "1.38.0-glibc", False),
        ("uses: docker://alpine:3.18 # keep", "alpine", "3.18", "3.19", False),
        ("uses: 'docker://registry.example:5000/team/tool:2-slim'", "registry.example:5000/team/tool",
         "2-slim", "10-slim", False),
        (untagged, "replicated/dockerfilelint", None, None, False),
        (digest, "node", "6", None, True),
    )


def replay(root, binary):
    verify(root)
    fixtures = cases(root)
    data = [(FILE, f"jobs:\n  check:\n    steps:\n      - name: Image\n        {line}\n", target)
            for line, _, _, target, _ in fixtures]
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        input=json.dumps(dict(cases=data, packageRules=RULES)).encode(),
        timeout=300, check=True, capture_output=True,
    )
    rows = load(proc.stdout)["rows"]
    with tempfile.TemporaryDirectory() as work:
        for fixture, (_, source, target), row in zip(fixtures, data, rows, strict=True):
            _, image, current, _, pinned = fixture
            require((row["name"], row["current"], row["pinned"]) == (image, current, pinned))
            require(source.count("docker://" + row["before"]) == 1)
            inputs = dict(config=json.dumps(dict(versioning="docker", separateMajorMinor=False,
                                                 groupSingleUpdates=True, packageRules=RULES)),
                          files={FILE: source}, releases={"docker:" + image: [target or "99"]})

            def invoke(*args):
                result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(),
                                        check=True, capture_output=True, timeout=30, cwd=work, env={})
                return json.loads(result.stdout)

            report = invoke("plan")
            require(not report["warnings"])
            if target is None:
                require(invoke("extract") == [] and not report["groups"] and report["dependencies"] == 0)
                continue
            dep = dict(manager="github-actions", datasource="docker", name=image, current=current, file=FILE)
            require(invoke("extract") == [dep] and report["dependencies"] == 1)
            group, = report["groups"]
            require(group["name"] == "steps")
            job, = group["jobs"]
            require(job["manager"] == "github-actions" and job["updates"] == [dict(dep=dep, next=target)])
            require(row["before"] == f"{image}:{current}" and row["after"] == f"{image}:{target}")
            inputs["files"] = invoke("patch", group["name"])
            require(inputs["files"] == {FILE: source.replace(row["before"], row["after"])})
            require(invoke("extract") == [dict(dep, current=target)])
            again = invoke("plan")
            require(again["dependencies"] == 1 and not again["groups"] and not again["warnings"])
    return dict(revision=REVISION, exact_edits=3, metadata_only=2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Docker action reference verification failed")


if __name__ == "__main__":
    main()
