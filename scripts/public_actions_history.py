"""Offline comparison of numeric action tags and annotated CodeQL pins."""
import argparse
from functools import partial
import json
from pathlib import Path
import re
import subprocess
import tempfile

from public_corpus import read_files
import public_action_lifecycle
import public_action_scm

TAG = re.compile(r"^[ \t]*(?:-\s+)?uses:\s+(actions/[\w-]+)@(v\d+)\b", re.MULTILINE)
PIN = re.compile(r"^[ \t]*(?:-\s+)?uses:\s+github/codeql-action/(init|analyze)@"
                 r"([a-f0-9]{40}) # (v\d+\.\d+\.\d+)[ \t]*\r?$", re.MULTILINE)


def require(condition):
    if not condition:
        raise ValueError("unexpected action history")


def invoke(binary, work, path, text, releases, *args):
    snapshot = {"config": "{versioning:'loose'}", "files": {path: text}, "releases": releases}
    result = subprocess.run([binary, *args], cwd=work, env={}, timeout=30, check=True,
                            input=json.dumps(snapshot).encode(), capture_output=True)
    require(not result.stderr)
    return json.loads(result.stdout)


def tags(binary, work, path, before, after):
    old, new = [TAG.findall(text) for text in (before, after)]
    require(len(old) == len(new) == len(dict(old)) == 3)
    require(dict(old).keys() == dict(new).keys())
    changed, = [name for name, value in old if dict(new)[name] != value]
    releases = {"github-tags:" + name: sorted({value, dict(new)[name]}) for name, value in old}

    for source, pins in ((before, old), (after, new)):
        expected = [dict(manager="github-actions", datasource="github-tags", file=path,
                         name=name, current=value) for name, value in pins]
        run = partial(invoke, binary, work, path, source, releases)
        require(run("extract") == expected)
        plan = run("plan")
        require(plan["dependencies"] == len(expected) and not plan["warnings"])
        if source == after:
            require(not plan["groups"])
        else:
            group, = plan["groups"]
            job, = group["jobs"]
            update, = job["updates"]
            require(update["dep"]["name"] == changed and update["next"] == dict(new)[changed])
            require(run("patch", group["name"]) == {path: after})
        edits = int(source == before)
        require(run("check-provider", binary) == dict(schema=1, manifests=1, dependencies=3,
                                                      custom_dependencies=0, groups=edits, edits=edits))
    return changed, dict(old)[changed], dict(new)[changed]


def pair(source):
    matches = PIN.findall(source)
    require([name for name, _, _ in matches] == ["init", "analyze"])
    require(matches[0][1:] == matches[1][1:])
    return matches[0][1:]


def check_pinned(binary, work, path, before, after):
    # Even an advertised newer tag must not authorize a SHA replacement.
    current, old = pair(before)
    target, new = pair(after)
    require(current != target and old != new)

    def replace(match):
        return match.group().replace(current, target).replace(old, new)

    require(PIN.sub(replace, before) == after)
    releases = {"github-tags:github/codeql-action": [old, new, "v999.0.0"]}
    for source in (before, after):
        run = partial(invoke, binary, work, path, source, releases)
        require(run("extract") == [])
        plan = run("plan")
        require(plan["dependencies"] == 0 and not plan["groups"] and not plan["warnings"])
        require(run("check-provider", binary) == dict(schema=1, manifests=1, dependencies=0,
                                                      custom_dependencies=0, groups=0, edits=0))


def annotated(helper, work, case, before, after):
    require(case["path"] == ".github/workflows/workflow-lint.yml")
    current, old = pair(before)
    target, new = pair(after)
    request = dict(workflow=before, source_sha256=list(bytes.fromhex(case["before"])),
                   current=current, next=target, old_label=old, new_label=new)

    def call(data):
        return subprocess.run([helper], cwd=work, env={}, timeout=30,
                              input=json.dumps(data).encode(), capture_output=True)

    result = call(request)
    require(result.returncode == 0 and result.stdout == (case["after"] + "\n").encode())
    stale = call(dict(request, workflow=after))
    require(stale.returncode == 1 and not stale.stdout and not stale.stderr)
    return 2


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--helper", type=Path, required=True)
    args = parser.parse_args()
    try:
        binary, helper = (p.resolve(strict=True) for p in (args.binary, args.helper))
        inventory = Path(__file__).resolve().parents[1] / "fixtures/public-actions-history.json"
        cases = json.loads(inventory.read_bytes())
        require(set(cases) == {"trending-pr374", "trending-pr379", "ghactivity-pr477", "ghactivity-pr487"})
        with tempfile.TemporaryDirectory() as work:
            for key, case in sorted(cases.items()):
                require(re.fullmatch("[0-9a-f]{40}", case["merge"]))
                path = case["path"]
                before, after = [read_files(args.root / f"{key}-{side}", {path: case[side]})[path]
                                 for side in ("before", "after")]
                if key.startswith("trending-"):
                    change = tags(binary, work, path, before, after)
                    checks = list(public_action_lifecycle.tag_controls(key, case, change))
                    require(len(checks) == 6)
                    for request, status in checks:
                        public_action_lifecycle.check(binary, request, status)
                    print(key, "6 lifecycle controls")
                    edits = 1
                else:
                    check_pinned(binary, work, path, before, after)
                    edits = annotated(helper, work, case, before, after)
                    current, target = pair(before)[0], pair(after)[0]
                    require(public_action_lifecycle.replay(binary, key, case, current, target) == 10)
                    require(public_action_scm.replay(binary, key, case, current, target) == 12)
                    print(key, "10 lifecycle and 12 SCM controls")
                print(key, case["merge"], edits, "identical")
    except (KeyError, IndexError, TypeError, ValueError, OSError, subprocess.SubprocessError):
        print("action history mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

