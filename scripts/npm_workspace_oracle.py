"""Check npm membership and conflicts using only synthetic package directories."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from compare import load, require

PROBE = """
const mapWorkspaces = require(process.argv[1]);
const {version} = require(process.argv[1] + '/package.json');
const path = require('node:path');
const pkg = require('./package.json');
(async () => {
  try {
    const map = await mapWorkspaces({cwd:process.cwd(), pkg});
    const members = Array.from(map.values(), dir => path.relative(process.cwd(), dir)).sort();
    console.log(JSON.stringify({version,members}));
  } catch (error) {
    if (error.code !== 'EDUPLICATEWORKSPACE') throw error;
    console.log(JSON.stringify({version,members:null}));
  }
})();
"""

LOCK_PROBE = """
const Arborist = require(process.argv[1]);
const path = require('node:path');
const arb = new Arborist({path: process.cwd(), offline: true, ignoreScripts: true});
arb.loadVirtual().then(tree => {
  const members = Array.from(tree.workspaces.values(), dir => path.relative(process.cwd(), dir)).sort();
  console.log(JSON.stringify({lock: path.basename(tree.meta.filename), members}));
});
"""

SHRINKWRAP = "npm-shrinkwrap.json"
LOCK_CASES = [[], ["package-lock.json"], ["package-lock.json", "yarn.lock"]]


def linked_workspace(receipt, archives, revision, *, sibling=False, development=False):
    """Keep a local api edge while both members update one registry leaf."""
    root = Path(__file__).resolve().parents[1] / "fixtures/npm-workspace"
    members = ["api/package.json", "web/package.json"]
    lock = "package-lock.json"
    files = {name: (root / "before" / name).read_text() for name in ["package.json", lock, *members]}
    candidates = {lock: (root / "after" / lock).read_text()}
    edge = {"api": "0.1.0"}
    section = "devDependencies" if development else "dependencies"
    root_package = load(files["package.json"])
    root_package[section] = edge
    files["package.json"] = json.dumps(root_package)
    if sibling:
        api = load(files["api/package.json"])
        api.setdefault(section, {})["web"] = "0.1.0"
        files["api/package.json"] = json.dumps(api)
    for snapshot in (files, candidates):
        doc = load(snapshot[lock])
        doc["packages"][""][section] = edge
        if sibling:
            doc["packages"]["api"].setdefault(section, {})["web"] = "0.1.0"
        snapshot[lock] = json.dumps(doc)
    updates = [dict(dep=dict(file=path, manager="npm", datasource="npm", name="picocolors", current="1.1.0"),
                    next="1.1.1") for path in members]
    return dict(revision=revision, group=dict(name="weekly", updates=updates), members=members,
                files=files, candidates=candidates, trusted=[dict(receipt, file=path) for path in members],
                archives=archives)


def chained_workspace(receipt, archives, revision, *, packages_object=False, caret=False):
    """The unchanged ui member connects api to web without a registry grant."""
    request = linked_workspace(receipt, archives, revision)
    request["members"].insert(1, "ui/package.json")
    files = request["files"]
    root = load(files["package.json"])
    local = "^0.1.0" if caret else "0.1.0"
    root["dependencies"]["api"] = local
    root["workspaces"].append("ui")
    if packages_object:
        root["workspaces"] = {"packages": root["workspaces"]}
    files["package.json"] = json.dumps(root)
    api = load(files["api/package.json"])
    api["devDependencies"] = {"ui": local}
    files["api/package.json"] = json.dumps(api)
    ui = dict(version="0.1.0", dependencies={"web": local})
    files["ui/package.json"] = json.dumps(dict(ui, name="ui", private=True))
    for snapshot in (files, request["candidates"]):
        doc = load(snapshot["package-lock.json"])
        packages = doc["packages"]
        packages[""]["workspaces"] = root["workspaces"]
        packages[""]["dependencies"] = root["dependencies"]
        packages["api"]["devDependencies"] = api["devDependencies"]
        packages["ui"] = ui
        packages["node_modules/ui"] = dict(link=True, resolved="ui")
        snapshot["package-lock.json"] = json.dumps(doc)
    return request


def check_member_chain():
    """Generate only the new local links, with each registry version frozen."""
    npm = shutil.which("npm")
    require(npm)
    for packages_object in (False, True):
        generate_chain(npm, chained_workspace({}, [], "a" * 40, packages_object=packages_object))
    generate_chain(npm, chained_workspace({}, [], "a" * 40, caret=True))
    return dict(generated_locks=12, members=3, local_edges=3)


def generate_chain(npm, request):
    fixtures = Path(__file__).resolve().parents[1] / "fixtures/npm-workspace"
    lock = "package-lock.json"
    for side, version in (("before", "1.1.0"), ("after", "1.1.1")):
        expected = request["files" if side == "before" else "candidates"][lock]
        for flags in ([], ["--omit=dev"]):
            with tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                project = root / "project"
                for path, text in request["files"].items():
                    target = project / path
                    target.parent.mkdir(parents=True, exist_ok=True)
                    if path == lock:
                        text = (fixtures / side / lock).read_text()
                    elif path in ("api/package.json", "web/package.json"):
                        text = text.replace("1.1.0", version)
                    target.write_text(text)
                env = dict(HOME=scratch, PATH=os.environ["PATH"], npm_config_cache=str(root / "cache"),
                           npm_config_update_notifier="false")
                subprocess.run([npm, "install", "--offline", "--ignore-scripts", "--package-lock-only",
                                "--no-audit", "--no-fund", *flags],
                               cwd=project, stdin=subprocess.DEVNULL, env=env, capture_output=True,
                               timeout=45, check=True)
                require(load((project / lock).read_bytes()) == load(expected))


# Directory, explicit package name (None uses the folder), expected members.
TOOLING = {"packages/api": "api", "packages/web": "web", "packages/core": "core"}
NESTED = {"packages": "root", "packages/api": "api", "packages/api/lib": "lib", "packages/web": "web"}
HIDDEN = {"packages/.hidden": "hidden", "packages/.hidden/b": "nested",
          "packages/api": "api", "packages/ui/.tools": "tools"}
CASES = [
    (["packages/*"], HIDDEN, ["packages/api"]),
    (["packages/**"], HIDDEN, ["packages/api"]),
    (["packages/.*"], HIDDEN, ["packages/.hidden"]),
    (["packages/.hidden/**"], HIDDEN, ["packages/.hidden", "packages/.hidden/b"]),
    (["packages/*/.*"], HIDDEN, ["packages/ui/.tools"]),
    (["packages/*", "packages/.*", "!packages/.hidden"], HIDDEN, ["packages/api"]),
    (["packages/api", "packages/.hidden/b", "!packages/*/*"],
     HIDDEN, ["packages/api"]),
    (["packages/**"], NESTED, sorted(NESTED)),
    (["packages/**", "!packages/api/**"], NESTED, ["packages", "packages/web"]),
    (["packages/**", "!packages/api/**", "packages/api"],
     NESTED, ["packages", "packages/web"]),
    (["packages/**", "!packages/api/**", "packages/api/"], NESTED, sorted(NESTED)),
    (["packages/*", "!packages/api/", "packages/api"],
     TOOLING, ["packages/core", "packages/web"]),
    (["packages/*", "!packages/api/", "packages/api/"], TOOLING, sorted(TOOLING)),
    (["packages/{web,api}"], TOOLING, ["packages/api", "packages/web"]),
    (["packages/{web,api}", "!packages/api"], TOOLING, ["packages/web"]),
    ({"packages": ["packages/{web,api}", "!packages/api", "packages/api"]},
     TOOLING, ["packages/api", "packages/web"]),
    (["packages/*", "!packages/*", "packages/api"], TOOLING, sorted(TOOLING)),
    (["packages/*", "!packages/api", "packages/*"], TOOLING, ["packages/core", "packages/web"]),
    (["packages/*", "!packages/*", "!packages/api", "packages/api"],
     TOOLING, ["packages/core", "packages/web"]),
    (["packages/*", "!packages/*", "!packages/*", "packages/api", "packages/api"],
     TOOLING, sorted(TOOLING)),
    (["./packages/**", "!packages/a/**", "packages/a/once/"],
     {"packages/a/once": "once", "packages/a/twice": "twice"},
     ["packages/a/once", "packages/a/twice"]),
    (["packages/*"], {"packages/a": "shared", "packages/b": "shared"}, None),
    (["packages/*", "!packages/b"], {"packages/a": "shared", "packages/b": "shared"}, ["packages/a"]),
    (["*/cli"], {"a/cli": None, "b/cli": None}, None),
    (["*/cli"], {"@team/cli": None, "b/cli": None}, ["@team/cli", "b/cli"]),
    (["*/cli"], {"@team/cli": None, "b/cli": "@team/cli"}, None),
]


def fixture(declaration, names):
    files = {"package.json": json.dumps(dict(private=True, workspaces=declaration))}
    for directory, name in names.items():
        package = dict(version="1.0.0", dependencies={"demo": "1.0.0"})
        if name:
            package["name"] = name
        files[directory + "/package.json"] = json.dumps(package)
    return files


def cases():
    for declaration, names, expected in CASES:
        yield fixture(declaration, names), expected
    for other in LOCK_CASES:
        files = fixture(["packages/*"], TOOLING)
        packages = {"": load(files["package.json"])}
        for directory, name in TOOLING.items():
            packages[directory] = load(files[directory + "/package.json"])
            packages["node_modules/" + name] = dict(link=True, resolved=directory)
        files[SHRINKWRAP] = json.dumps(dict(lockfileVersion=3, packages=packages))
        for path in other:
            files[path] = files[SHRINKWRAP] if path == "package-lock.json" else "# yarn lockfile v1\n"
        yield files, sorted(TOOLING)


def compare_plan(binary, files, expected, cwd):
    snapshot = dict(files=files, config='{"groupName":"tools"}', releases={"npm:demo": ["1.1.0"]})
    proc = subprocess.run([binary, "plan"], cwd=cwd, input=json.dumps(snapshot).encode(),
                          capture_output=True, timeout=30, env={})
    if expected is None:
        require(proc.returncode == 1 and not proc.stdout
                and proc.stderr == b"renovo: invalid workspace graph\n")
        return
    require(not proc.returncode and not proc.stderr)
    result = load(proc.stdout)
    require(not result["warnings"] and len(result["workspaces"]) == 1)
    owner = result["workspaces"][0]
    # Directory order is not manifest order when one member contains another.
    paths = sorted(directory + "/package.json" for directory in expected)
    require(owner["members"] == paths and owner["manager"] == "npm")
    require(owner["shared_lock"]["affected_groups"] == {"tools": paths})
    require(len(result["groups"]) == 1 and result["groups"][0]["name"] == "tools")
    blockers = ["shared_resolution_disabled"]
    if SHRINKWRAP in files:
        other = sorted(files.keys() & {"package-lock.json", "yarn.lock"})
        require(owner["lockfile"] == SHRINKWRAP and owner["shared_lock"]["conflicts"] == other)
        if other:
            blockers.append("conflicting_locks")
    else:
        blockers.append("missing_base_lock")
    require(owner["shared_lock"]["blockers"] == blockers)
    jobs = result["groups"][0]["jobs"]
    # Excluded members still receive independent jobs, never a shared writable directory.
    manifests = {path for path in files if path.endswith("/package.json")}
    require(len(jobs) == len(manifests))
    for job in jobs:
        require(job["manager"] == "npm" and len(job["updates"]) == 1)
        path = job["workspace"] + "/package.json"
        require(path in manifests and job["updates"][0]["dep"]["file"] == path)
        manifests.remove(path)
    require(not manifests)


def diagnostic_snapshot():
    files = {"app/Cargo.toml": "[workspace]"}
    expected = {"app": ("cargo", [], None)}
    roots = ["app/u-extra", "app/u", "app/ui", "app/other", "external"]
    dirs = ["app", "app/u-extra", "app/u/apps", "app/u/apps/b",
            "app/ui/apps/a", "app/ui/app", "app/other/apps/bc"]
    markers = sorted(f"{d}/pnpm-workspace.{ext}" for d in dirs for ext in ("yaml", "yml"))
    catalog = "catalog:\n  widget: 1.0.0\n"
    files.update(dict.fromkeys(markers, catalog))
    for root in roots:
        manifest = root + "/package.json"
        files[manifest] = '{"workspaces":["apps/*"]}'
        members = [f"{root}/apps/{child}/package.json" for child in ("a", "b", "bc")]
        files.update(dict.fromkeys(members, "{}"))
        # A direct all-pairs comparison is independent of the planner's ancestor walk.
        paths = [m for m in markers if any(
            f.startswith(m.rsplit("/", 1)[0] + "/") for f in [manifest, *members])]
        shared = None
        if paths:
            shared = dict(affected_groups={"tools": paths}, conflicts=paths,
                          blockers=["shared_resolution_disabled", "missing_base_lock", "conflicting_locks"])
        expected[root] = ("npm", members, shared)

    tool = ("---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n"
            "    packageManagerDependencies:\n      pnpm:\n        specifier: 12.30.1\n"
            "        version: 12.30.1\n\npackages:\n\n  pnpm@12.30.1:\n    hasBin: true\n\n"
            "snapshots:\n\n  pnpm@12.30.1: {}\n\n---\n")
    project = "lockfileVersion: '9.0'\n\nimporters:\n\n  .: {}\n"
    for case, lock in [
        ("current", tool + project),
        ("missing", tool + project.replace("  .:", "  extra:")),
        ("duplicate", tool + project + "  '.': {}\n"),
        ("mismatched", tool.replace("12.30.1", "12.30.2") + project),
    ]:
        root = "inventory/" + case
        marker = root + "/pnpm-workspace.yaml"
        files[root + "/package.json"] = '{"packageManager":"pnpm@12.30.1"}'
        files[marker] = "packages: ['.']\n" + catalog
        files[root + "/pnpm-lock.yaml"] = lock
        blockers = ["shared_resolution_disabled"]
        if case != "current":
            blockers.append("unverified_pnpm_importers")
        shared = dict(affected_groups={"tools": [marker]}, conflicts=[], blockers=blockers)
        expected[root] = ("pnpm", [], shared)
    snapshot = dict(files=files, config="{groupName:'tools'}",
                    releases={"npm:widget": ["1.0.1"], "npm:pnpm": ["12.30.1"]})
    return snapshot, expected


def compare_diagnostics(binary, cwd):
    snapshot, expected = diagnostic_snapshot()
    proc = subprocess.run([binary, "plan"], cwd=cwd, input=json.dumps(snapshot).encode(),
                          capture_output=True, timeout=30, env={})
    require(not proc.returncode and not proc.stderr)
    result = load(proc.stdout)
    require(not result["warnings"] and len(result["workspaces"]) == len(expected))
    for owner in result["workspaces"]:
        manager, members, shared = expected.pop(owner["root"])
        require(owner["manager"] == manager and owner["members"] == members)
        require(owner.get("shared_lock") == shared)
    require(not expected)
    group, = result["groups"]
    require(group["name"] == "tools")
    markers = {path for path in snapshot["files"] if path.endswith((".yaml", ".yml"))
               and path.rsplit("/", 1)[1].startswith("pnpm-workspace.")}
    directories = {marker.rsplit("/", 1)[0] for marker in markers}
    for job in group["jobs"]:
        root = job["workspace"]
        require(job["manager"] == "npm" and root in directories and job["updates"])
        directories.remove(root)
        for update in job["updates"]:
            path = update["dep"]["file"]
            require(path in markers and path.rsplit("/", 1)[0] == root and update["next"] == "1.0.1")
            markers.remove(path)
    require(not directories and not markers)
    compare_alias_conflicts(binary, cwd, snapshot, result)
    return len(result["workspaces"])


def compare_alias_conflicts(binary, cwd, snapshot, baseline):
    # A second pass may only add conflicts. In particular, a mixed-case
    # marker with a parseable catalog cannot dispatch an extra update.
    outer = "app/PNPM-WORKSPACE.YML"
    member = "app/u/apps/b/YARN.LOCK"
    shrinkwrap = "app/ui/NPM-shrinkwrap.json"
    marker = "inventory/current/PNPM-WORKSPACE.YAML"
    lock = "inventory/current/PNPM-LOCK.YAML"
    files = dict(snapshot["files"])
    files.update({outer: "catalog:\n  widget: 1.0.0\n", member: "", shrinkwrap: "",
                  marker: "packages: ['.']\n", lock: "", "App/u/YARN.LOCK": ""})
    proc = subprocess.run([binary, "plan"], cwd=cwd, input=json.dumps(dict(snapshot, files=files)).encode(),
                          capture_output=True, timeout=30, env={})
    require(not proc.returncode and not proc.stderr)
    expected = {
        "app/u": [outer, member],
        "app/ui": [outer, shrinkwrap],
        "app/u-extra": [outer],
        "app/other": [outer],
        "inventory/current": [marker, lock],
    }
    for owner in baseline["workspaces"]:
        if owner["root"] in expected:
            shared = owner["shared_lock"]
            shared["conflicts"] = sorted(shared["conflicts"] + expected.pop(owner["root"]))
            if "conflicting_locks" not in shared["blockers"]:
                shared["blockers"].append("conflicting_locks")
    require(not expected and load(proc.stdout) == baseline)


def compare_chain_plan(binary, cwd):
    """A named workspace link must never need a synthetic registry release."""
    request = chained_workspace({}, [], "a" * 40)
    snapshot = dict(files=request["files"], config='{"groupName":"weekly"}',
                    releases={"npm:picocolors": ["1.1.1"]})

    def run(*args):
        proc = subprocess.run([binary, *args], cwd=cwd, input=json.dumps(snapshot).encode(),
                              capture_output=True, timeout=30, env={}, check=True)
        require(not proc.stderr)
        return load(proc.stdout)

    owner = dict(manager="npm", root=".", manifest="package.json",
                 lockfile="package-lock.json", members=request["members"])
    paths = ["api/package.json", "web/package.json"]
    shared = dict(affected_groups={"weekly": paths}, conflicts=[], blockers=["shared_resolution_disabled"])
    plan = run("plan")
    require(plan["dependencies"] == 5 and not plan["warnings"])
    require(plan["workspaces"] == [dict(owner, shared_lock=shared)])
    group, = plan["groups"]
    require(group["name"] == "weekly" and group["checked_files"] == paths)
    require(group["jobs"] == [dict(manager="npm", workspace=path.split("/")[0], updates=[update])
                              for path, update in zip(paths, request["group"]["updates"], strict=True)])
    patch = {path: request["files"][path].replace("1.1.0", "1.1.1") for path in paths}
    require(run("patch", "weekly") == patch)
    snapshot["files"] = {**request["files"], **patch, **request["candidates"]}
    again = run("plan")
    require(again["dependencies"] == 5 and not again["warnings"] and not again["groups"])
    require(again["workspaces"] == [owner])


class ReplayMismatch(ValueError):
    """Names only a synthetic check, never process output."""


def replay(binary):
    """Check a built CLI against the reviewed outcomes without running npm or Node."""
    binary = Path(binary).resolve(strict=True)
    with tempfile.TemporaryDirectory() as scratch:
        for index, (files, expected) in enumerate(cases(), 1):
            try:
                compare_plan(binary, files, expected, scratch)
            except (ValueError, TypeError, KeyError, IndexError, OSError, subprocess.SubprocessError):
                raise ReplayMismatch(f"npm workspace replay failed at case {index}") from None
        try:
            owners = compare_diagnostics(binary, scratch)
        except (ValueError, TypeError, KeyError, IndexError, OSError, subprocess.SubprocessError):
            raise ReplayMismatch("mixed workspace diagnostics failed") from None
        try:
            compare_chain_plan(binary, scratch)
        except (ValueError, TypeError, KeyError, IndexError, OSError, subprocess.SubprocessError):
            raise ReplayMismatch("workspace chain planning failed") from None
    return dict(replayed=len(CASES) + len(LOCK_CASES), duplicate_names=sum(case[2] is None for case in CASES),
                diagnostic_owners=owners)


def run(binary=None):
    npm = shutil.which("npm")
    node = shutil.which("node")
    require(npm and node)
    modules = Path(npm).resolve(strict=True).parents[1] / "node_modules"
    resolver = modules / "@npmcli/map-workspaces"
    require(resolver.is_dir())
    for files, expected in cases():
        with tempfile.TemporaryDirectory() as scratch:
            for file, content in files.items():
                path = Path(scratch) / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
            proc = subprocess.run(
                [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={modules}",
                 "-e", PROBE, resolver], cwd=scratch, stdin=subprocess.DEVNULL,
                capture_output=True, check=True, timeout=30, env={})
            reference = load(proc.stdout)
            require(reference == dict(version="5.0.3", members=expected))
            if SHRINKWRAP in files:
                lock = subprocess.run(
                    [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={modules}",
                     "-e", LOCK_PROBE, modules / "@npmcli/arborist"], cwd=scratch,
                    stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=30, env={})
                require(load(lock.stdout) == dict(lock=SHRINKWRAP, members=expected))
            if binary is not None:
                compare_plan(binary, files, reference["members"], scratch)
    total = len(CASES) + len(LOCK_CASES)
    return dict(map_workspaces="5.0.3", reference_cases=total,
                duplicate_names=sum(case[2] is None for case in CASES),
                compared_with_renovo=total if binary else 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--capture", action="store_true", help="Check the reference outcomes alone")
    mode.add_argument("--check-links", action="store_true", help="Regenerate local workspace links offline")
    mode.add_argument("--binary", type=Path)
    mode.add_argument("--replay", type=Path, help="Check only the CLI against frozen outcomes")
    args = parser.parse_args()
    try:
        if args.check_links:
            print(json.dumps(check_member_chain()))
        elif args.replay:
            print(json.dumps(replay(args.replay)))
        else:
            print(json.dumps(run(args.binary.resolve(strict=True) if args.binary else None)))
    except ReplayMismatch as error:
        parser.exit(1, f"{error}\n")
    except (ValueError, TypeError, KeyError, IndexError, OSError, subprocess.SubprocessError):
        parser.exit(1, "npm workspace comparison failed or reference unavailable\n")
