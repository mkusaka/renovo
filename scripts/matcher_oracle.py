"""Compare package-rule glob boundaries with a pinned Renovate checkout."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import load, require
from groups_oracle import verify

PROBE = """
import { readFileSync } from 'node:fs';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
const { selectors, dependencies } = JSON.parse(readFileSync(0, 'utf8'));
const matrix = [];
for (const selector of selectors) {
  const packageRules = [{ ...selector, enabled: false }];
  const matched = [];
  for (const dep of dependencies) {
    const result = await applyPackageRules({ ...dep, packageRules, manager:'npm', datasource:'npm' });
    if (result.enabled === false) matched.push(dep.packageName);
  }
  matrix.push(matched.sort());
}
console.log(JSON.stringify({matrix}));
"""
CASES = [
    ("root", "package.json", "https://github.com/example/root"),
    ("@scope/core", "web/package.json", "https://github.com/example/core"),
    ("@scope/tools", "web/tools/package.json", "https://github.com/example/web/tools"),
    ("other", "web/.private/package.json", "https://gitlab.com/example/other"),
    ("@other/lib", ".ci/package.json", None),
]
SELECTORS = [
    {"matchFileNames": ["*.json"]},
    {"matchFileNames": ["*"]},
    {"matchFileNames": ["!*"]},
    {"matchFileNames": ["**/package.json", "!web/*/package.json"]},
    {"matchFileNames": ["web/**/package.json", "!**/.private/**"]},
    {"matchFileNames": ["!web/?ools/package.json"]},
    {"matchFileNames": ["{web,.ci}/package.json"]},
    {"matchPackageNames": ["@scope*"]},
    {"matchPackageNames": ["@SCOPE/*", "!@scope/tools"]},
    {"matchPackageNames": ["*", "!/^@other/"]},
    {"matchDepNames": ["*core"]},
    {"matchDepNames": ["*/core"]},
    {"matchSourceUrls": ["https://github.com/*"]},
    {"matchSourceUrls": ["https://github.com/EXAMPLE/*"]},
    {"matchSourceUrls": ["https://github.com/**", "!**/core"]},
    {"matchSourceUrls": ["!https://github.com/example/*"]},
    {"matchSourceUrls": ["*"], "matchFileNames": ["web/*/package.json"]},
    {"matchSourceUrls": ["!/^https:\\/\\/gitlab/"], "matchPackageNames": ["*"]},
]


def reference(root):
    verify(root)
    deps = [dict(packageFile=file, sourceUrl=source, packageName=name, depName=name)
            for name, file, source in CASES]
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(selectors=SELECTORS, dependencies=deps)).encode(),
        capture_output=True, check=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    return load(result.stdout)["matrix"]


def native(binary, selector):
    snapshot = {
        "config": json.dumps({"packageRules": [{**selector, "enabled": False}]}),
        "files": {path: json.dumps({"dependencies": {name: "1.0.0"}}) for name, path, _ in CASES},
        "releases": {"npm:" + name: ["1.1.0"] for name, _, _ in CASES},
        "sources": {"npm:" + name: source for name, _, source in CASES},
    }
    proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                          env={}, capture_output=True, timeout=15, check=True)
    result = load(proc.stdout)
    require(not result["warnings"] and result["dependencies"] == len(CASES))
    kept = [u["dep"]["name"] for g in result["groups"] for j in g["jobs"] for u in j["updates"]]
    names = {name for name, _, _ in CASES}
    require(len(set(kept)) == len(kept) and set(kept) <= names)
    return sorted(names - set(kept))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    expected = reference(args.root)
    require(len(expected) == len(SELECTORS))
    mismatches = [i for i, rule in enumerate(SELECTORS) if native(args.binary, rule) != expected[i]]
    if mismatches:
        print("mismatched selector indexes", mismatches)
        return 1
    print(f"{len(CASES) * len(SELECTORS)} package-rule decisions match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
