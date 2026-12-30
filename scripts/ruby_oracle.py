#!/usr/bin/env python3
"""Compare literal Gemfiles with the pinned Bundler extractor and Ruby versioning API.

Use a trusted reference checkout prepared by verify_reference.sh. The inputs
are synthetic and never evaluated as Ruby. No lockfile resolution, registry
traffic or Ruby installation is needed. Compound bumps are counted separately
as explicit refusals and do not contribute to matching literal cases.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

from compare import REVISION, load, require
from groups_oracle import verify

PROBE = r"""
import { readFileSync } from 'node:fs';
import { extractPackageFile } from './lib/modules/manager/bundler/extract.ts';
import ruby from './lib/modules/versioning/ruby/index.ts';
const cases = JSON.parse(readFileSync(0, 'utf8'));
const answers = {};
for (const [id, {source, currentVersion, newVersion, rangeStrategy}] of Object.entries(cases)) {
  const {deps} = await extractPackageFile(source);
  if (deps.length !== 1) throw Error('Expected one synthetic dependency');
  const {depName, datasource, currentValue} = deps[0];
  if (!ruby.matches(currentVersion, currentValue)) throw Error('Invalid synthetic baseline');
  const next = ruby.getNewValue({currentValue, currentVersion, newVersion, rangeStrategy});
  answers[id] = {depName, datasource, currentValue, next};
}
console.log(JSON.stringify(answers));
"""


def cases():
    # The second field is one known compatible release for the reference API.
    rows = [
        ("1.2.3", "1.2.3", "1.2.4"),
        ("0.2.0", "0.2.0", "1.1.0"),
        ("~> 5", "5.1.0", "5.9.8"),
        ("~> 5", "5.1.0", "6.0.0"),
        ("~> 5", "5.1.0", "6.2.4"),
        ("~>3.11", "3.11.0", "3.12.0"),
        ("~> 3.11", "3.11.0", "4.7.3"),
        ("~> 0.4", "0.4.0", "0.8.0"),
        ("~> 0.4", "0.4.0", "1.2.0"),
        ("~> 1.2.3", "1.2.3", "1.2.9"),
        ("~> 1.2.3", "1.2.3", "1.3.9"),
        (">= 1.2.3", "1.2.3", "1.2.4"),
        (">=1.2.3", "1.2.3", "1.4.7"),
        (">= 1.2.3", "1.2.3", "3.0.0"),
    ]
    result = {}
    for i, (current, baseline, target) in enumerate(rows):
        quote = "'" if i % 2 else '"'
        literal = quote + current + quote
        source = f"  gem {quote}demo{quote}, {literal} # retained\r\n"
        strategies = ("auto", "replace", "bump") if current.startswith(("~>", ">=")) else ("auto",)
        for strategy in strategies:
            result[f"{i}-{strategy}"] = {
                "source": source, "currentVersion": baseline, "newVersion": target,
                "rangeStrategy": strategy, "literal": literal,
            }
    return result


def reference(root, samples):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(samples).encode(), timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        capture_output=True, check=True,
    )
    return load(proc.stdout)


def invoke(binary, payload, *args, denied=False):
    proc = subprocess.run([binary, *args], input=payload, env={}, capture_output=True, timeout=15)
    if denied:
        require(proc.returncode == 1 and not proc.stdout
                and proc.stderr == b"renovo: invalid or unsupported config\n")
        return None
    require(proc.returncode == 0 and not proc.stderr)
    return json.loads(proc.stdout)


def compare(binary, samples, answers):
    require(set(samples) == set(answers) and samples)
    edits = holds = unchanged = 0
    for key, case in samples.items():
        answer = answers[key]
        current = case["literal"]
        require(answer["currentValue"] == current and answer["depName"] == "demo"
                and answer["datasource"] == "rubygems")
        target = answer["next"]
        require(isinstance(target, str) and target.startswith(current[0])
                and target.endswith(current[0]) and len(target) > 2)
        strategy = case["rangeStrategy"]
        config = {} if strategy == "auto" else {"rangeStrategy": strategy}
        payload = json.dumps({
            "config": json.dumps(config), "files": {"Gemfile": case["source"]},
            "releases": {"rubygems:demo": [case["newVersion"]]},
        }).encode()
        dep = {"file": "Gemfile", "manager": "bundler", "datasource": "rubygems",
               "name": "demo", "current": current[1:-1]}
        require(invoke(binary, payload, "extract") == [dep])
        if "," in target:
            quote = current[0]
            require(strategy == "bump" and current[1:].startswith("~>")
                    and target.endswith(f"{quote}, {quote}>= {case['newVersion']}{quote}"))
            invoke(binary, payload, "plan", denied=True)
            holds += 1
            continue
        report = invoke(binary, payload, "plan")
        require(report["dependencies"] == 1 and report["warnings"] == [])
        if target == current:
            require(report["groups"] == [])
            unchanged += 1
            continue
        group, = report["groups"]
        job, = group["jobs"]
        require(job["manager"] == "bundler" and job["workspace"] == "."
                and job["updates"] == [{"dep": dep, "next": target[1:-1]}])
        patch = invoke(binary, payload, "patch", group["name"])
        require(patch == {"Gemfile": case["source"].replace(current, target)})
        edits += 1
    digest = hashlib.sha256(json.dumps(answers, sort_keys=True).encode()).hexdigest()
    return dict(revision=REVISION, edits=edits, unchanged=unchanged,
                compound_refusals=holds, cases=len(samples), reference_sha256=digest)


def graph_cases(binary):
    # Small synthetic graph based on locked versions from the Rails control.
    # Matching these declarations does not authorize a Gemfile or lock edit.
    manifest = """source 'https://rubygems.org'
ruby '2.7.3'
gem 'rails', '5.2.6'
gem 'sqlite3', '~>1.4', '!=1.4.1'
"""
    lock = """GEM
  remote: https://rubygems.org/
  specs:
    actionpack (5.2.6)
    rails (5.2.6)
      actionpack (= 5.2.6)
      bundler (>= 1.3.0, != 2.2.15)
    sqlite3 (1.4.2)

PLATFORMS
  x86_64-darwin-19

DEPENDENCIES
  rails (= 5.2.6)
  sqlite3 (~> 1.4, != 1.4.1)

RUBY VERSION
   ruby 2.7.3p183

BUNDLED WITH
   2.2.16
"""
    cases = [
        (manifest, lock, True),
        (manifest.replace("'5.2.6'", "'=5.2.6'"), lock, True),
        (manifest, lock.replace("rails (= 5.2.6)", "rails (>= 5.2.6)"), False),
        (manifest.replace("!=1.4.1", "!=1.4.2"), lock.replace("!= 1.4.1", "!= 1.4.2"), False),
        (manifest, lock.replace("!= 2.2.15", "!= 2.2.16"), False),
    ]
    expected = dict(schema=1, direct=2, specs=3, edges=2, platform_without_spec=0, unversioned=0)
    for source, text, accept in cases:
        payload = json.dumps(dict(schema=1, manifest=source, lock=text)).encode()
        proc = subprocess.run([binary, "verify-bundler-graph"], input=payload,
                              env={}, capture_output=True, timeout=15)
        if accept:
            require(proc.returncode == 0 and not proc.stderr and load(proc.stdout) == expected)
        else:
            require(proc.returncode == 1 and not proc.stdout
                    and proc.stderr == b"renovo: invalid or unsupported Bundler graph\n")
    return len(cases)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        samples = cases()
        summary = compare(args.binary, samples, reference(args.root, samples))
        require(summary["compound_refusals"] == 3)
        summary["native_graph_cases"] = graph_cases(args.binary)
        print(json.dumps(summary, sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Ruby reference verification failed")


if __name__ == "__main__":
    main()
