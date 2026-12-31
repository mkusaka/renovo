#!/usr/bin/env python3
"""Compare the reviewed NuGet lock-path candidate without changing the reference pin."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory

from compare import load, require
from nuget_lock_oracle import CANDIDATE_PATHS, FILES, PINNED, PROJECTS, replay, stage

REVISION = "7415feefa29e4967ae73567ed702203db69d6aaf"
ARCHIVE_SHA256 = "d7bd13aeb2a20bcfbe7ed946fa81210f7714cf98f30cff081f69f9c6e8908247"
REQUIRED = {
    "package.json", "pnpm-lock.yaml",
    "lib/modules/manager/nuget/lock-file.ts",
    "lib/modules/manager/nuget/extract.ts",
}
PROBE = """
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile} from './lib/modules/manager/nuget/extract.ts';
import {getLockFileName} from './lib/modules/manager/nuget/lock-file.ts';
GlobalConfig.set({localDir:process.env.HOME});
const rows=[];
for (const [path,source] of Object.entries(JSON.parse(readFileSync(0,'utf8')))) {
  const selected=await getLockFileName(path);
  const result=await extractPackageFile(source,path,{});
  rows.push([path,selected,result.deps.map(d=>[d.datasource,d.depName,d.currentValue]),result.lockFiles??[]]);
}
console.log(JSON.stringify({rows}));
"""

def verify_candidate(root):
    # Verify the entire runtime TypeScript input, not just the file under
    # comparison. The operator still prepares trusted locked dependencies.
    seen = set()
    with (root / "renovate.tgz").open("rb") as source:
        require(hashlib.file_digest(source, "sha256").hexdigest() == ARCHIVE_SHA256)
        source.seek(0)
        with tarfile.open(fileobj=source, mode="r:gz") as package:
            for item in package:
                if not item.isfile():
                    continue
                folder, _, name = item.name.partition("/")
                require(folder == f"renovate-{REVISION}")
                if name in REQUIRED or name == "lib/data/monorepo.json" or (
                    name.startswith("lib/") and name.endswith(".ts") and not name.endswith(".spec.ts")
                ):
                    require(name not in seen)
                    seen.add(name)
                    path = root / name
                    require(not path.is_symlink() and path.read_bytes() == package.extractfile(item).read())
    require(REQUIRED <= seen)


def verify_rows(rows):
    expected = [
        [path, CANDIDATE_PATHS[path], [["nuget", "Alpha", "1.0.0"]],
         [CANDIDATE_PATHS[path]] if CANDIDATE_PATHS[path] in FILES else []]
        for path in PROJECTS
    ]
    require(rows == expected)
    return dict(
        projects=len(expected),
        discovered_locks=sum(bool(row[3]) for row in expected),
        changed_discovery=sum(row[3] != ([PINNED[row[0]]] if row[0] in PINNED else [])
                              for row in expected),
    )


def capture(root):
    verify_candidate(root)
    with TemporaryDirectory() as home:
        stage(Path(home))
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps({path: FILES[path] for path in PROJECTS}).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    report = load(result.stdout)
    require(set(report) == {"rows"})
    return verify_rows(report["rows"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Prepared reviewed candidate tree")
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = capture(args.root.resolve(strict=True))
        result["native_snapshots"] = replay(args.binary.resolve(strict=True))
        print(json.dumps({"revision": REVISION, **result}, sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "NuGet candidate lock comparison failed\n")


if __name__ == "__main__":
    main()
