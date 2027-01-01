"""Check supplied HTML/cdnjs plan, literal patch and fresh replan offline.

The fixture contains only text and an upstream JSON page. No script, browser
or network call runs here. An optional old binary checks the pre-existing
HTML, JavaScript import and inventory contracts separately.
"""
import argparse
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from html_cdnjs_source import ARCHIVE_SHA, NOW, PACKAGE, body, check, ready

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/html-cdnjs.reference.json"
SOURCE_SHA = "78ae908104aa935051d3373c83d97f36458b22fe2badf86d91f060d262d3b98d"


def request(data, case, *, supplied=True):
    q = dict(files={case["packageFile"]: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=data["now"]), config=json.dumps(case["config"], sort_keys=True))
    if supplied:
        q["html_cdnjs"] = dict(observed_at=data["now"], query=data["observed"]["catalog"]["query"],
                              body=data["body"])
    return q


def array(binary, args, q):
    run = subprocess.run([binary, *args], input=json.dumps(q).encode(),
                         check=True, env={}, capture_output=True, timeout=20)
    items = json.loads(run.stdout)
    require(not run.stderr and isinstance(items, list))
    return dict(items=items, stdout_sha256=sha(run.stdout))


def cycle(binary, q, expected):
    path = expected["file"]
    first, plan = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    output = [plan]
    selected = None
    if first["groups"]:
        (group,) = first["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        require(group["checked_files"] == [path] and job["manager"] == expected["manager"])
        require(update["dep"] == expected)
        selected = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [path] and edit[path] != q["files"][path])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and second["groups"] == [] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][path], stdout_sha256=output)


def legacy(binary, data):
    empty = []
    for case in data["cases"]:
        q = request(data, case, supplied=False)
        deps = array(binary, ["extract"], q)
        report, plan = command(binary, ["plan"], q)
        require(not deps["items"] and report["dependencies"] == 0)
        require(not report["groups"] and not report["warnings"])
        empty.append(dict(label=case["label"], stdout_sha256=[deps["stdout_sha256"], plan]))
    existing = []
    for path, manager, text in (
            ("index.html", "html", '<script src="https://cdn.jsdelivr.net/npm/widget@1.2.3/app.js"></script>\n'),
            ("docs/index.html", "html", '<script src="https://unpkg.com/widget@1.2.3/app.js"></script>\r\n'),
            ("lib.mjs", "cdnurl", 'import widget from "https://cdn.jsdelivr.net/npm/widget@1.2.3/app.js";\n')):
        q = dict(files={path: text}, config="{}", releases={"npm:widget": ["1.2.3", "1.2.4"]})
        expected = dict(manager=manager, file=path, datasource="npm", name="widget", current="1.2.3")
        deps = array(binary, ["extract"], q)
        require(deps["items"] == [expected])
        result = cycle(binary, q, expected)
        require(result["selected"] == "1.2.4" and result["after"] == text.replace("1.2.3", "1.2.4"))
        result["stdout_sha256"].insert(0, deps["stdout_sha256"])
        existing.append(dict(path=path, **result))
    return dict(unsupplied=empty, npm=existing)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["revision"] == REVISION and data["now"] == NOW)
    require(data["upstream_fixture_sha256"] == ARCHIVE_SHA)
    require(not any(data[k] for k in ("live_registry", "project_code", "asset_download",
                                      "asset_existence_checked", "stage")))
    check(data["cases"], data["body"], data["observed"])
    if root:
        require(body(root) == data["body"])
    inventory = array(binary, ["releases", "cdnjs"], data["body"])
    require(inventory["items"] == sorted(data["body"]["versions"]))
    rows = []
    commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        expected = dict(file=case["packageFile"], manager="html", datasource="cdnjs",
                        name=PACKAGE, current=case["current"])
        actual = cycle(binary, request(data, case), expected)
        commands += len(actual["stdout_sha256"])
        edits = [u["value"] for u in ready(source["first"])]
        require(edits == ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        rows.append(dict(label=case["label"], result=actual))
    require(len(rows) == 8 and commands == 22)
    prior, old = None, 0
    if previous:
        require(array(previous, ["releases", "cdnjs"], data["body"]) == inventory)
        prior = legacy(previous, data)
        require(legacy(binary, data) == prior)
        old = sum(len(v["stdout_sha256"]) for entries in prior.values() for v in entries)
        require(old == 28)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                source_commands=commands, legacy_commands=2 * old, inventory_commands=1 + int(bool(previous)),
                source_body_checked=bool(root), inventory=inventory, legacy=prior, rows=rows,
                live_registry=False, asset_download=False, asset_existence_checked=False,
                project_code=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path)
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root.resolve() if args.reference_root else None),
                     sort_keys=True))


if __name__ == "__main__":
    main()
