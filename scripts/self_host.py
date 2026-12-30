"""Exercise the shipped planner against this checkout's Cargo projects and pinned workflows."""
import argparse
from collections import Counter
import hashlib
import re
import json
from pathlib import Path
import subprocess
import sys
import tomllib

from compare import require


def inventory(manifest, lock):
    package = manifest["package"]["name"]
    root, = [p for p in lock["package"] if p["name"] == package and "source" not in p]
    selected = {}
    for alias, spec in manifest["dependencies"].items():
        fields = {"version": spec} if isinstance(spec, str) else spec
        if "path" in fields:
            continue
        name = fields.get("package", alias)
        entry, = [row for row in root["dependencies"] if row.split()[0] == name]
        match, = [p for p in lock["package"] if p["name"] == name and
                  (" " not in entry or entry.split()[1] == p["version"])]
        require(match["source"] == "registry+https://github.com/rust-lang/crates.io-index")
        require(name not in selected)
        selected[name] = fields["version"], match["version"]
    require(selected)
    return selected


def check(binary, prefix):
    path = prefix + "Cargo.toml"
    raw = Path(path).read_text()
    manifest = tomllib.loads(raw)
    locked = inventory(manifest, tomllib.loads(Path(prefix + "Cargo.lock").read_text()))
    snapshot = {"files": {path: raw}, "config": "{groupName:'self'}",
                "releases": {"crate:" + name: [version] for name, (_, version) in locked.items()}}

    def run(*args):
        proc = subprocess.run([binary, *args], env={}, capture_output=True,
                              input=json.dumps(snapshot).encode(), timeout=30, check=True)
        return json.loads(proc.stdout)

    deps = run("extract")
    require(len(deps) == len(locked))
    for dep in deps:
        require(dep["manager"] == "cargo" and dep["datasource"] == "crate" and dep["file"] == path)
    require({row["name"]: row["current"] for row in deps} ==
            {name: current for name, (current, _) in locked.items()})
    plan = run("plan")
    require(plan["dependencies"] == len(locked) and not plan["warnings"] and not plan["groups"])
    return len(locked)


WORKFLOWS = ("ci", "reference", "candidate")
PIN = re.compile(r"^( +(?:- )?uses: )([\w.-]+/[\w./-]+)@([0-9a-f]{40}) # (v\d+\.\d+\.\d+)$",
                 re.MULTILINE)
REVIEW_FIELDS = {"status", "group", "minimum_group_size", "minimum_age_seconds", "update_type"}


def pins(source):
    # Independent count, before passing the bytes to the native scanner.
    rows = PIN.findall(source)
    references = re.findall(r"^ +(?:- )?uses: (.+)$", source, re.MULTILINE)
    local = [value[2:] for value in references if value.startswith("./")]
    require(all(re.fullmatch(r"[\w./-]+", path) and not {"", ".", ".."}.intersection(path.split("/"))
                for path in local))
    require(rows and len(rows) + len(local) == len(references))
    counts = Counter((name, sha, tag) for _, name, sha, tag in rows)
    require(len(counts) == len({name for name, _, _ in counts}))
    return counts


def checked_pins(files):
    # Distinct actions in a repository can share the same release tag.
    # Reject contradictory resolutions before invoking the planner.
    tags = {}
    inventory = {}
    for path, source in files.items():
        rows = pins(source)
        for name, sha, tag in rows:
            repository = "/".join(name.split("/")[:2]).lower()
            require(sha != "0" * 40 and tags.setdefault((repository, tag), sha) == sha)
        inventory[path] = rows
    return inventory


def invoke(binary, command, snapshot):
    result = subprocess.run([binary, command], env={}, timeout=30, capture_output=True,
                            check=True, input=json.dumps(snapshot).encode())
    return json.loads(result.stdout)


def no_tag_edits(binary, files, releases, expected):
    request = dict(files=files, config="{versioning:'loose'}", releases=releases)
    deps = invoke(binary, "extract", request)
    require(all(d["manager"] == "github-actions" for d in deps))
    require(len(deps) == len(expected))
    require({(d["file"], d["datasource"], d["name"], d["current"]) for d in deps} == expected)
    report = invoke(binary, "plan", request)
    require(report["dependencies"] == len(expected) and not report["groups"] and not report["warnings"])


def workflows(binary):
    paths = [f".github/workflows/{stem}.yml" for stem in WORKFLOWS]
    files = {path: Path(path).read_bytes().decode() for path in paths}
    releases, expected = {}, set()
    references = reviews = 0
    for file, rows in checked_pins(files).items():
        source = files[file]
        for (name, sha, tag), count in rows.items():
            references += count
            repository = "/".join(name.split("/")[:2])
            releases["github-tags:" + repository] = ["v999.0.0"]
            target = "b" * 40 if sha != "b" * 40 else "c" * 40
            request = dict(schema=1, config="{}", workflow=source, file=file, action=name, tag=tag,
                           current=sha, next=target, occurrences=count, now=1700000000,
                           source_sha256=hashlib.sha256(source.encode()).hexdigest(),
                           metadata=dict(sha=target))
            report = invoke(binary, "review-digest", request)
            require(set(report) == REVIEW_FIELDS and report["update_type"] == "digest"
                    and report["status"] == "checks_passed")
            reviews += 1
        for month, suffix in re.findall(r"^ +(?:runner|runs-on): ubuntu-(\d+\.\d+)(-arm)?$", source, re.M):
            name = "ubuntu" + suffix
            expected.add((file, "github-runners", name, month))
            releases["github-runners:" + name] = [month]
        for major in re.findall(r"^ +node-version: '(\d+)'$", source, re.M):
            expected.add((file, "github-releases", "actions/node-versions", major))
            releases["github-releases:actions/node-versions"] = [major + ".0.0"]
    require(expected)
    no_tag_edits(binary, files, releases, expected)
    for prefix in ("tag=", "renovate: tag=", "@", "pin @"):
        def annotate(match):
            return match.group().replace(" # ", " # " + prefix)
        changed = {file: PIN.sub(annotate, source) for file, source in files.items()}
        no_tag_edits(binary, changed, releases, expected)

    # A local setup-node lookalike has no upstream runtime binding. Nor
    # should a local reusable job or a script literal initiate tag lookups.
    local = {".github/workflows/local.yml": """jobs:
  shared:
    uses: ./.github/workflows/shared.yml
  test:
    steps:
      - uses: ./.github/actions/setup-node
        with:
          node-version: '22'
      - run: |
          uses: actions/checkout@v2
""", ".github/actions/setup-node/action.yml": """runs:
  using: composite
  steps:
    - uses: ./scripts/helper
    - run: |
        uses: actions/setup-node@v2
      shell: bash
"""}
    no_tag_edits(binary, local, releases, set())
    return dict(workflows=len(files), pinned_references=references, digest_reviews=reviews,
                runtime_and_runner_inputs=len(expected), annotated_replays=4, local_files=len(local))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        counts = [check(args.binary, root) for root in ("", "fuzz/")]
        actions = workflows(args.binary)
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Self-hosted dependency check failed\n")
    print(json.dumps({"projects": len(counts), "dependencies": sum(counts), "updates": 0, "actions": actions}))


if __name__ == "__main__":
    main()
