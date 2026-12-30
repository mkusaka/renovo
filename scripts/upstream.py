#!/usr/bin/env python3
"""Inventory Renovate's module trees and detect changes without executing upstream code."""

import argparse
import difflib
import hashlib
import json
from pathlib import Path
import re
import sys
from urllib.request import urlopen

REVISION = "f9ee0f07010bbb1d12c10a3119d24c4d916ff114"
REPO = "renovatebot/renovate"
REPORT = Path(__file__).resolve().parents[1] / "docs" / "upstream.md"
KINDS = ("manager", "datasource", "versioning", "platform")


def checked_revision(value):
    if not isinstance(value, str) or not re.fullmatch("[a-f0-9]{40}", value) or not value.strip("0"):
        raise ValueError("expected a nonzero full lowercase commit SHA")
    return value


def metadata(stream):
    def unique(pairs):
        result = dict(pairs)
        if len(result) != len(pairs):
            raise ValueError("ambiguous GitHub metadata")
        return result

    limit = 16 << 20
    raw = stream.read(limit + 1)
    if len(raw) > limit:
        raise ValueError("oversized GitHub metadata")
    data = json.loads(raw, object_pairs_hook=unique)
    if not isinstance(data, dict):
        raise ValueError("invalid GitHub metadata")
    return data


def tree(revision, source=None):
    checked_revision(revision)
    if source:
        with source.open("rb") as stream:
            data = metadata(stream)
    else:
        url = f"https://api.github.com/repos/{REPO}/git/trees/{revision}?recursive=1"
        with urlopen(url, timeout=45) as response:
            data = metadata(response)
    if data.get("truncated") is not False:
        raise ValueError("incomplete Git tree")
    if data.get("sha") != revision:
        raise ValueError("Git tree does not match the requested revision")
    rows = data.get("tree")
    if not isinstance(rows, list) or not rows:
        raise ValueError("empty Git tree")
    entries = {}
    for row in rows:
        if not isinstance(row, dict):
            raise ValueError("invalid Git tree entry")
        path, sha = row.get("path"), row.get("sha")
        if (not isinstance(path, str) or not path or path in entries
                or not isinstance(sha, str) or not re.fullmatch("[a-f0-9]{40}", sha) or not sha.strip("0")):
            raise ValueError("ambiguous Git tree entry")
        entries[path] = sha
    return entries


# Only print reviewed path literals. A candidate can add or remove an input.
REFERENCE_INPUTS = (
    ".node-version", ".npmrc", ".nvmrc", "package.json", "patches",
    "pnpm-lock.yaml", "pnpm-workspace.yaml", "tsconfig.json",
)


def reference_delta(original, candidate):
    for path in REFERENCE_INPUTS:
        if original.get(path) != candidate.get(path):
            status = "added" if path not in original else "removed" if path not in candidate else "modified"
            yield status, path


def inventory(entries):
    result = {}
    for kind in KINDS:
        prefix = f"lib/modules/{kind}/"
        for path in entries:
            if path.startswith(prefix) and path.endswith("/index.ts"):
                name = path[len(prefix):-len("/index.ts")]
                if not name:
                    continue
                if kind == "manager" and name == "custom":
                    continue
                if kind == "platform" and name == "utils":
                    continue
                if "/" not in name or (kind == "manager" and name.startswith("custom/") and name.count("/") == 1):
                    key = kind + "/" + name.replace("/", ".")
                    if not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]*", key.split("/", 1)[1]) or key in result:
                        raise ValueError("unsafe or ambiguous module name")
                    result[key] = entries[path.removesuffix("/index.ts")]
        if not any(key.startswith(kind + "/") for key in result):
            raise ValueError(f"no {kind} modules detected; check the upstream layout")
    for path in ("lib/config", "lib/workers", "lib/util", "lib/modules"):
        result[path] = entries[path]
    return result


def render(entries, paths):
    # Hash every recursive path, including files outside provider directories.
    # JSON pairs frame names and IDs unambiguously and preserve path spelling.
    encoded = json.dumps(sorted(paths.items()), ensure_ascii=True, separators=(",", ":")).encode("ascii")
    digest = hashlib.sha256(encoded).hexdigest()
    lines = [
        "# Renovate source inventory", "",
        f"Reference commit [{REVISION}](https://github.com/{REPO}/commit/{REVISION}).", "",
        f"Reviewed recursive inventory of {len(paths):,} paths. SHA-256 `{digest}`.", "",
        "These are upstream source modules, not Renovo support claims. Count one direct",
        "`index.ts` per module directory, expand custom managers, and exclude platform",
        "utilities. Names reflect directory names and may differ from public aliases.", "",
        "Run `python3 scripts/upstream.py` to verify this report. Run",
        "`python3 scripts/upstream.py --compare COMMIT_SHA` to list changed module trees.",
        "A changed shared tree can affect every provider. Changes include tests and docs.",
        "Exit codes are 0 for no differences, 1 for changes and 2 for errors.",
        "After review, update the script pin and run `python3 scripts/upstream.py --write`.", "",
    ]
    for kind in KINDS:
        names = sorted(key.split("/", 1)[1] for key in entries if key.startswith(kind + "/"))
        lines.extend([f"## {kind.title()} ({len(names)})", "", ", ".join(f"`{name}`" for name in names), ""])
    return "\n".join(lines)


def reviewed(paths):
    baseline = inventory(paths)
    if render(baseline, paths) != REPORT.read_text(encoding="utf-8"):
        raise ValueError("reviewed inventory mismatch")
    return baseline


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tree", type=Path, help="Offline recursive GitHub tree response for the pinned revision")
    parser.add_argument("--compare-tree", type=Path, help="Offline recursive GitHub tree for --compare")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--write", action="store_true")
    modes.add_argument("--compare", metavar="COMMIT_SHA")
    args = parser.parse_args()
    if args.compare_tree and (not args.tree or not args.compare):
        parser.error("--compare-tree requires --tree and --compare")
    if args.compare is not None:
        checked_revision(args.compare)
    original = tree(REVISION, args.tree)
    if args.compare:
        before = reviewed(original)
        candidate = tree(args.compare, args.compare_tree)
        if args.compare == REVISION and candidate != original:
            raise ValueError("inconsistent same-revision captures")
        after = inventory(candidate)
        changed = False
        for name in sorted(before.keys() | after.keys()):
            if before.get(name) != after.get(name):
                status = "added" if name not in before else "removed" if name not in after else "modified"
                print(status, name)
                changed = True
        for status, path in reference_delta(original, candidate):
            print(status, path)
            changed = True
        return int(changed)
    report = render(inventory(original), original)
    if args.write:
        REPORT.write_text(report, encoding="utf-8")
        return 0
    previous = REPORT.read_text(encoding="utf-8")
    sys.stdout.writelines(difflib.unified_diff(previous.splitlines(True), report.splitlines(True),
                                               fromfile="recorded", tofile="generated"))
    return int(report != previous)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(f"Inventory unavailable: {exc}", file=sys.stderr)
        sys.exit(2)
