"""Verify pinned, locally staged npm v3 graphs without running npm or repository code."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from public_corpus import read_files

MANIFEST = "package.json"
LOCK = "package-lock.json"


def require(test):
    if not test:
        raise ValueError("replay mismatch")


def trial(binary, request, expected, object_format):
    """Use only the approved bytes in a disposable repository without remotes."""
    with tempfile.TemporaryDirectory() as home:
        root = Path(home) / "trial"
        root.mkdir()
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_TERMINAL_PROMPT": "0"}

        def run(*args, data=None, fail=False):
            result = subprocess.run(args, env=env, cwd=root, timeout=30, capture_output=True,
                                    input=json.dumps(data).encode() if data is not None else b"")
            if fail:
                require(result.returncode == 1 and not result.stdout)
            else:
                require(result.returncode == 0)
            return result.stdout

        def git(*args):
            return run("git", *args).decode().strip()

        git("init", "-q", "--template=", "--object-format=" + object_format, "-b", "main")
        files = request["files"]
        require(set(files) == set(expected) == {MANIFEST, LOCK})
        for name, body in files.items():
            (root / name).write_bytes(body.encode())
        git("add", "--", MANIFEST, LOCK)
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-qm", "Public snapshot")
        base = git("rev-parse", "HEAD")
        original = git("show-ref")
        index = (root / ".git/index").read_bytes()
        transaction = dict(request, revision=base)
        stale = dict(transaction, locked_only=dict(before=request["locked_only"]["before"],
                                                   after=request["locked_only"]["before"]))
        args = (binary, "branch-npm-update", request["group"]["name"], base)
        run(*args, data=stale, fail=True)
        require(git("show-ref") == original)
        first = json.loads(run(*args, data=transaction))
        retry = json.loads(run(*args, data=transaction))
        tip = first["commit"]
        tree = git("rev-parse", tip + "^{tree}")
        ref = "refs/heads/" + first["branch"]
        recovery = f"refs/renovo/recovery/{base}/{tree}"
        require(first["created"] and not retry["created"] and retry["commit"] == tip)
        require(git("rev-parse", ref) == tip and git("rev-parse", tip + "^") == base)
        require(set(git("diff", "--name-only", base, tip).splitlines()) == set(files))
        for name, body in expected.items():
            require(run("git", "show", tip + ":" + name) == body.encode())
        inspection = json.loads(run(binary, "stage-check", base, tree, tip))
        require(inspection == dict(files=2, tree=tree, revision=base, commit=tip))
        run(binary, "withdraw-local", base, tree, base, fail=True)
        require(git("rev-parse", ref) == tip)
        run(binary, "withdraw-local", base, tree, tip)
        require(git("rev-parse", recovery) == tip)
        run(binary, "stage-check", base, tree, tip, fail=True)
        run(binary, "withdraw-local", base, tree, tip, fail=True)
        run(binary, "restore-local", base, tree, tip)
        run(binary, "restore-local", base, tree, tip, fail=True)
        require(git("rev-parse", ref) == tip and recovery not in git("show-ref"))
        require(json.loads(run(binary, "stage-check", base, tree, tip)) == inspection)
        require(not git("remote") and git("rev-parse", "HEAD") == base)
        require(index == (root / ".git/index").read_bytes())
        require(all((root / name).read_bytes() == body.encode() for name, body in files.items()))


def check(binary, files, case, branches=False, *, peer_controls=False):
    def run(command, data, *args, held=False):
        with tempfile.TemporaryDirectory() as work:
            proc = subprocess.run([binary, command, *args], input=json.dumps(data).encode(),
                                  capture_output=True, env={}, cwd=work, timeout=30)
        if held:
            require(proc.returncode == 1 and not proc.stdout
                    and proc.stderr == b"renovo: invalid or unsupported npm graph\n")
            return None
        require(not proc.returncode and not proc.stderr)
        return json.loads(proc.stdout)

    manifest = json.loads(files[MANIFEST])
    lock = json.loads(files[LOCK])
    nodes = lock["packages"]
    held = case["graph"] is None
    require((manifest["name"] != nodes[""]["name"]) == held)
    declarations = {}
    for section in ("dependencies", "devDependencies"):
        require(manifest[section] == nodes[""][section])
        require(declarations.keys().isdisjoint(manifest[section]))
        declarations.update(manifest[section])
    require(len(declarations) == case["direct"])
    report = run("verify-npm-graph", dict(schema=1, manifest=files[MANIFEST], lock=files[LOCK]), held=held)
    require(report == case["graph"])
    if report:
        require(report["records"] == len(nodes) - 1)
        require(report["nested"] == sum(path.count("node_modules/") > 1 for path in nodes))
    if peer_controls:
        # Keep the matching manifest constant. Changing either project
        # identity or either peer constraint must independently veto it.
        require(report and report["peer_edges"] == 2)

        def reject(altered):
            run("verify-npm-graph", dict(schema=1, manifest=files[MANIFEST], lock=json.dumps(altered)), held=True)

        for key in ("header", "root"):
            altered = json.loads(files[LOCK])
            target = altered if key == "header" else altered["packages"][""]
            target["name"] = "@mkusaka/currdir-mcp-server"
            reject(altered)
        for package, peer in (("express-rate-limit", "express"), ("zod-to-json-schema", "zod")):
            altered = json.loads(files[LOCK])
            declaring = altered["packages"]["node_modules/" + package]
            require(set(declaring["peerDependencies"]) == {peer})
            declaring["peerDependencies"][peer] = "999.0.0"
            reject(altered)
            declaring["peerDependenciesMeta"] = {peer: {"optional": True}}
            reject(altered)
    releases = {}
    for name, requirement in declarations.items():
        floor = requirement.removeprefix("^")
        installed = nodes["node_modules/" + name]["version"]
        releases["npm:" + name] = [installed] if floor == installed else [floor, installed]
    snapshot = dict(files=files, config="{}", releases=releases)
    deps = run("extract", snapshot)
    require(len(deps) == len(declarations) and {d["name"]: d["current"] for d in deps} == declarations)
    require(all(d["manager"] == d["datasource"] == "npm" for d in deps))
    for mode, count in [("auto", 0), ("bump", case["bump_groups"])]:
        snapshot["config"] = json.dumps({"rangeStrategy": mode})
        plan = run("plan", snapshot)
        require(not plan["warnings"] and len(plan["groups"]) == count)
    if held:
        require("locked_only" not in case)
        return
    updates = [update for group in plan["groups"] for job in group["jobs"] for update in job["updates"]]
    require(len(updates) == case["bump_groups"])
    req = dict(revision=case["commit"], files=files, group=dict(name="locked", updates=updates),
               trusted=[], locked_only=dict(before=case["files"], after=case["locked_only"]))
    output = run("verify-npm-update", req, "locked", case["commit"])
    require({key: hashlib.sha256(text.encode()).hexdigest() for key, text in output.items()} == case["locked_only"])
    expected_lock = json.loads(files[LOCK])
    for update in updates:
        name = update["dep"]["name"]
        section, = [key for key in ("dependencies", "devDependencies") if name in manifest[key]]
        target = "^" + nodes["node_modules/" + name]["version"]
        require(update["next"] == target)
        manifest[section][name] = target
        expected_lock["packages"][""][section][name] = target
    require(json.loads(output[MANIFEST]) == manifest and json.loads(output[LOCK]) == expected_lock)
    snapshot["files"] = output
    plan = run("plan", snapshot)
    require(not plan["warnings"] and not plan["groups"])
    if branches:
        for fmt in ("sha1", "sha256"):
            trial(binary, req, output, fmt)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--branches", action="store_true", help="rehearse local SHA-1 and SHA-256 Git branches")
    parser.add_argument("--peer-history", action="store_true", help="also check the pre-rename manifest")
    parser.add_argument("--reference", type=Path, help="compare dev pins with the pinned Renovate tree")
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        inventory = Path(__file__).resolve().parents[1] / "fixtures/public-npm-graph.json"
        cases = json.loads(inventory.read_bytes())
        require(len(cases) == 4)
        pin_cases = []
        for name, case in cases.items():
            require(name.isascii() and name.replace("-", "").isalnum())
            require(set(case["files"]) == {MANIFEST, LOCK})
            files = read_files(args.root / name, case["files"])
            check(binary, files, case, args.branches)
            if args.reference:
                count = {"linear-mcp": 12, "node-fetch-retry-ts": 11}.get(name)
                require((count is None) == (case["graph"] is None))
                pin_cases.append((files[MANIFEST], files[LOCK], count))
            status = "verified" if case["graph"] else "held"
            if args.branches and case["graph"]:
                status = "verified with SHA-1 and SHA-256 recovery"
            print(name, case["commit"], case["direct"], status)
        if args.peer_history:
            name = "currdir-mcp-server"
            before = cases[name]["before_rename"]
            require(cases[name]["graph"] is None and set(before["files"]) == {MANIFEST, LOCK})
            require(before["files"][LOCK] == cases[name]["files"][LOCK])
            prior = read_files(args.root / (name + "-before-rename"), {MANIFEST: before["files"][MANIFEST]})
            prior.update(read_files(args.root / name, {LOCK: before["files"][LOCK]}))
            check(binary, prior, before, peer_controls=True)
            print(name, before["commit"], "verified before rename, 6 negative controls")
        if args.reference:
            from public_npm_pins import compare
            print("Verified npm development pins", compare(args.reference, binary, pin_cases))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        print("npm graph replay failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

