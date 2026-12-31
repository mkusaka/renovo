#!/usr/bin/env python3
"""Offline pnpm v9-lock replay with generated tarballs and a disposable store."""

import argparse
import base64
import gzip
import hashlib
import http.server
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
from urllib.parse import unquote

from compare import require

PIN = "11.29.1"
PACKAGE = "renovo-fixture-a"
# Importers sort by bare name, records sort by the full name@version.
OTHER = PACKAGE + "-extra"
DEV = "@renovo-fixture/dev"
OLD = "1.0.0"
NEW = "1.1.0"
ALT = "1.0.2"


def archive(package, version):
    body = json.dumps({"name": package, "version": version}).encode()
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        member = tarfile.TarInfo("package/package.json")
        member.size = len(body)
        tar.addfile(member, io.BytesIO(body))
    return gzip.compress(packed.getvalue(), mtime=0)


def integrity(blob):
    return "sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode()


def path(package, version):
    leaf = package.rsplit("/", 1)[-1]
    return f"/{package}/-/{leaf}-{version}.tgz"


def metadata(registry, package, releases):
    versions = {}
    time = {}
    for version, blob in releases.items():
        versions[version] = dict(name=package, version=version,
                                 dist=dict(integrity=integrity(blob), tarball=registry + path(package, version)))
        time[version] = "2020-01-01T00:00:00.000Z"
    return json.dumps({
        "name": package, "dist-tags": {"latest": max(releases)}, "versions": versions, "time": time,
    }).encode()


class Registry(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        # pnpm URL-encodes the slash of a scoped packument.
        route = unquote(self.path)
        data = self.server.routes.get(route)
        if data is None or self.headers.get("Authorization") is not None:
            self.server.invalid.set()
            self.send_error(403)
            return
        with self.server.lock:
            self.server.reads.add(route)
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream" if self.path.endswith(".tgz") else "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def manifest(version):
    return json.dumps({"name": "trial", "version": "1.0.0", "private": True,
                       "dependencies": {PACKAGE: version}, "devDependencies": {DEV: version, OTHER: OLD}}, indent=2) + "\n"


def transaction(files, blobs):
    updates, trusted, archives = [], [], []
    for package in (PACKAGE, DEV):
        dep = dict(manager="npm", datasource="npm", file="package.json", name=package, current=OLD)
        updates.append(dict(dep=dep, next=NEW))
        blob = blobs[package][NEW]
        trusted.append(dict(manager="npm", file="package.json", package=package, version=NEW,
                            resolved="https://registry.npmjs.org" + path(package, NEW), integrity=integrity(blob)))
        archives.append(dict(package=package, tgz_base64=base64.b64encode(blob).decode()))
    return {
        "files": files, "revision": "a" * 40,
        "group": {"name": "trial", "updates": updates},
        "trusted": trusted, "archives": archives,
    }


def workspace_members(run, binary, root):
    catalog = "catalog:\n  react: '^18.0.0'\n  '@scope/name': 1.0.0 # pin\n"
    policy = ("minimumReleaseAge: 10080\nminimumReleaseAgeStrict: true\n"
              "strictDepBuilds: true\ntrustPolicy: no-downgrade\nblockExoticSubdeps: true\n")
    cases = [
        ('packages:\n- "."\n' + policy, True, []),
        ("packages: ['apps/*']\n" + policy, True, ["apps/a", "apps/docs"]),
        ("packages: # members\n  - 'apps/*' # all\n  - '!apps/docs'\n" + catalog, True, ["apps/a"]),
        (catalog + "packages: ['apps/*', '!apps/docs',] # selected\n", False, ["apps/a"]),
        ("packages:\n  - 'apps/*'\n  - '!apps/docs'\n", True, ["apps/a"]),
        ("packages: ['apps/*', '!apps/docs']\n", True, ["apps/a"]),
        ("packages: ['apps/**']\n", True, ["apps", "apps/a", "apps/a/sub", "apps/docs"]),
        ("packages:\n- 'apps/*'\n", False, ["apps/a", "apps/docs"]),
    ]
    for number, (yaml, with_root, expected) in enumerate(cases):
        directory = root / f"membership-{number}"
        directory.mkdir()
        files = {"pnpm-workspace.yaml": yaml}
        for i, folder in enumerate([".", "apps", "apps/a", "apps/a/sub", "apps/docs", "apps/.hidden"]):
            if folder == "." and not with_root:
                continue
            path = (Path(folder) / "package.json").as_posix()
            body = dict(name=f"child-{i}", version=OLD, private=True, dependencies={PACKAGE: OLD})
            files[path] = json.dumps(body)
        for path, content in files.items():
            file = directory / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(content)
        rows = json.loads(run(directory, "-r", "list", "--depth=-1", "--json"))
        paths = sorted(Path(row["path"]).relative_to(directory).as_posix() for row in rows)
        require(paths == ([".", *expected] if with_root else expected))
        if binary is None:
            continue
        releases = {"npm:" + PACKAGE: [NEW]}
        if catalog in yaml:
            releases.update({"npm:react": ["18.0.0"], "npm:@scope/name": [NEW]})
        snapshot = dict(files=files, config="{groupName:'tools'}", releases=releases)
        proc = subprocess.run([binary, "plan"], cwd=directory, env={}, check=True, timeout=30,
                              input=json.dumps(snapshot).encode(), capture_output=True)
        report = json.loads(proc.stdout)
        require(not proc.stderr and not report["warnings"])
        owner, = report["workspaces"]
        members = sorted(path + "/package.json" for path in paths if path != ".")
        require(owner["manager"] == "pnpm" and owner["members"] == members)
        require(owner["lockfile"] == "pnpm-lock.yaml")
        lock = owner["shared_lock"]
        require(owner["manifest"] == ("package.json" if with_root else "pnpm-workspace.yaml"))
        affected = sorted((Path(path) / "package.json").as_posix() for path in paths)
        if catalog in yaml:
            affected.append("pnpm-workspace.yaml")
        require(lock["affected_groups"] == {"tools": affected})
        require(lock["blockers"] == ["shared_resolution_disabled", "missing_base_lock"])
    return len(cases)


def workspace_importers(run, binary, root):
    """Generate local workspace links after the temporary registry has stopped."""
    marker = "pnpm-workspace.yaml"
    lockfile = "pnpm-lock.yaml"
    cases = 0
    for with_root in (False, True):
        directory = root / ("package-root" if with_root else "virtual-root")
        directory.mkdir()
        # The unused catalog entry gives the planner one proposed update.
        # pnpm resolves only the local link. No remote packages are needed.
        files = {
            marker: f"packages: ['apps/*']\ncatalog:\n  {PACKAGE}: {OLD}\n",
            "apps/cli/package.json": json.dumps(dict(
                name="cli", private=True, version=OLD, dependencies={"lib": "workspace:*"})),
            "apps/lib/package.json": json.dumps(dict(name="lib", private=True, version=OLD)),
        }
        if with_root:
            files["package.json"] = json.dumps(dict(name="root", private=True, version=OLD))
        for path, source in files.items():
            target = directory / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(source)
        run(directory, "install", "--offline", "--lockfile-only", "--ignore-scripts", "--ignore-pnpmfile")
        original = (directory / lockfile).read_bytes()
        lock = original.decode()
        dot = "  .: {}\n"
        leaf = "  apps/lib: {}\n"
        require(lock.count(dot) == int(with_root) and lock.count(leaf) == 1)
        require(lock.count("  apps/cli:\n") == 1 and "version: link:../lib\n" in lock)
        variants = [
            lock,
            lock.replace(leaf, ""),
            lock.replace(leaf, "  extra: {}\n"),
            lock.replace(leaf, leaf + "  'apps/lib': {}\n"),
            lock.replace(dot, "") if with_root else lock.replace(leaf, dot + leaf),
        ]
        require(len(set(variants)) == len(variants))
        for index, variant in enumerate(variants):
            files[lockfile] = variant
            config = "{packageRules:[{matchDepNames:['" + PACKAGE + "'],groupName:'tools'}]}"
            snapshot = dict(files=files, config=config, releases={"npm:" + PACKAGE: [NEW]})
            proc = subprocess.run([binary, "plan"], cwd=directory, env={}, check=True, timeout=30,
                                  input=json.dumps(snapshot).encode(), capture_output=True)
            require(not proc.stderr)
            report = json.loads(proc.stdout)
            owner, = report["workspaces"]
            require(owner["manager"] == "pnpm" and owner["lockfile"] == lockfile)
            require(owner["manifest"] == ("package.json" if with_root else marker))
            require(owner["members"] == ["apps/cli/package.json", "apps/lib/package.json"])
            blockers = ["shared_resolution_disabled"]
            if index:
                blockers.append("unverified_pnpm_importers")
            require(owner["shared_lock"] == dict(
                affected_groups={"tools": [marker]}, conflicts=[], blockers=blockers))
            cases += 1
        require((directory / lockfile).read_bytes() == original)
    return cases


def peer_importers(run, binary, root, registry, original):
    """Ask pnpm's offline frozen checker about root peers before any edit."""
    token = f"      {OTHER}:\n        specifier: "
    require(original.count(token + OLD + "\n") == 1)
    lock = original.replace(token + OLD + "\n", token + "^" + OLD + "\n")
    count = 0
    for name in (OTHER, "unbound-fixture-peer"):
        bound = name == OTHER
        for spec in ("*", "catalog:", "workspace:*"):
            directory = root / f"peer-{count}"
            directory.mkdir()
            package = json.loads(manifest(OLD))
            package["devDependencies"][OTHER] = "^" + OLD
            package["peerDependencies"] = {name: spec}
            source = json.dumps(package)
            (directory / "package.json").write_bytes(source.encode())
            (directory / "pnpm-lock.yaml").write_bytes(lock.encode())
            try:
                run(directory, "install", "--registry=" + registry, "--offline", "--lockfile-only",
                    "--frozen-lockfile", "--ignore-scripts", "--ignore-pnpmfile")
            except subprocess.CalledProcessError as error:
                require(not bound and error.returncode == 1)
                require(b"ERR_PNPM_OUTDATED_LOCKFILE" in (error.stdout or b"") + (error.stderr or b""))
            else:
                require(bound)
            require(not (directory / "node_modules").exists())
            require((directory / "pnpm-lock.yaml").read_bytes() == lock.encode())
            require((directory / "package.json").read_bytes() == source.encode())
            payload = json.dumps(dict(schema=1, manifest=source, lock=lock)).encode()
            proc = subprocess.run([binary, "preview-pnpm-dev-pins"], env={}, cwd=directory,
                                  input=payload, capture_output=True, timeout=30)
            if bound:
                require(not proc.returncode and not proc.stderr)
                package["devDependencies"][OTHER] = OLD
                require(json.loads(proc.stdout) == dict(schema=1, pins=1, manifest=json.dumps(package),
                                                       lock=original))
            else:
                require(proc.returncode == 1 and not proc.stdout
                        and proc.stderr == b"renovo: invalid or unsupported pnpm development pin preview\n")
            count += 1
    return count


def wildcard_peers(run, binary, root, registry, blobs, locks):
    """A common wildcard peer shares the selected direct pin's lock entry."""
    pairs = {}
    for version in (OLD, NEW):
        directory = root / ("bound-" + version)
        directory.mkdir()
        package = json.loads(manifest(version))
        package["peerDependencies"] = {PACKAGE: "*", DEV: "*"}
        package["peerDependenciesMeta"] = {PACKAGE: {"optional": True}, DEV: {"optional": False}}
        package["optionalDependencies"] = {}
        source = json.dumps(package, indent=2) + "\n"
        pairs[version] = {"package.json": source, "pnpm-lock.yaml": locks[version]}
        for name, text in pairs[version].items():
            (directory / name).write_bytes(text.encode())
        run(directory, "install", "--registry=" + registry, "--offline", "--lockfile-only",
            "--frozen-lockfile", "--ignore-scripts", "--ignore-pnpmfile")
        require(not (directory / "node_modules").exists())
        for name, text in pairs[version].items():
            require((directory / name).read_bytes() == text.encode())
    request = transaction(pairs[OLD], blobs)
    result = subprocess.run([binary, "verify-pnpm", "trial", request["revision"]], cwd=root, env={},
                            input=json.dumps(request).encode(), capture_output=True, timeout=20, check=True)
    require(not result.stderr and json.loads(result.stdout) == pairs[NEW])
    # There is still only a single backed pin per package. A retained
    # range must cover both the approved input and the proposed target.
    def ranged(version, spec):
        package = json.loads(pairs[version]["package.json"])
        package["peerDependencies"] = {PACKAGE: spec, DEV: "^" + OLD, OTHER: "~" + OLD}
        return dict(pairs[version], **{"package.json": json.dumps(package, indent=2) + "\n"})

    alternatives = "~" + OLD + " || ~" + NEW
    for spec in ("^" + OLD, "^" + NEW, "~" + OLD, alternatives, "~" + OLD + " || ~1.2.0"):
        request["files"] = ranged(OLD, spec)
        result = subprocess.run([binary, "verify-pnpm", "trial", request["revision"]], cwd=root, env={},
                                input=json.dumps(request).encode(), capture_output=True, timeout=20)
        if spec in ("^" + OLD, alternatives):
            require(not result.returncode and not result.stderr and json.loads(result.stdout) == ranged(NEW, spec))
        else:
            require(result.returncode == 1 and not result.stdout
                    and result.stderr == b"renovo: invalid pnpm transaction\n")
    return dict(peers=2, frozen=2, updates=2, range_checks=5)


def optional_leaves(run, binary, root, registry, blobs, pairs):
    """Compare fresh optional resolutions, then verify installation after shutdown."""
    data = transaction(pairs[OLD], blobs)
    result = subprocess.run([binary, "verify-pnpm", "trial", data["revision"]], cwd=root, env={},
                            input=json.dumps(data).encode(), capture_output=True, timeout=20, check=True)
    require(not result.stderr and json.loads(result.stdout) == pairs[NEW])
    frozen = root / "optional-frozen"
    frozen.mkdir()
    for name, text in pairs[NEW].items():
        (frozen / name).write_bytes(text.encode())
    run(frozen, "install", "--registry=" + registry, "--offline", "--frozen-lockfile",
        "--ignore-scripts", "--ignore-pnpmfile")
    for package, version in [(PACKAGE, NEW), (DEV, NEW), (OTHER, OLD)]:
        installed = frozen / "node_modules" / package / "package.json"
        require(json.loads(installed.read_bytes()) == dict(name=package, version=version))
    for name, text in pairs[NEW].items():
        require((frozen / name).read_bytes() == text.encode())
    # A development pin must not absorb the optional production range.
    source = json.loads(pairs[NEW]["package.json"])
    source["optionalDependencies"][PACKAGE] = "^" + NEW
    source["devDependencies"][OTHER] = "~" + OLD
    lock = pairs[NEW]["pnpm-lock.yaml"]
    for name, version, operator in [(PACKAGE, NEW, "^"), (OTHER, OLD, "~")]:
        marker = f"      {name}:\n        specifier: "
        require(lock.count(marker + version + "\n") == 1)
        lock = lock.replace(marker + version + "\n", marker + operator + version + "\n")
    request = dict(schema=1, manifest=json.dumps(source), lock=lock)
    source["devDependencies"][OTHER] = OLD
    expected = dict(schema=1, pins=1, manifest=json.dumps(source),
                    lock=lock.replace("specifier: ~" + OLD, "specifier: " + OLD))
    proc = subprocess.run([binary, "preview-pnpm-dev-pins"], cwd=root, env={},
                          input=json.dumps(request).encode(), capture_output=True, timeout=20, check=True)
    require(not proc.stderr and json.loads(proc.stdout) == expected)
    return dict(updated=2, optional=1, frozen_offline=1, development_pins=1)


def shared_files(version, *, mixed=False, virtual=False):
    def member(name, **deps):
        return json.dumps(dict(name=name, private=True, version=OLD, **deps), indent=2) + "\n"

    peer = {"peerDependencies": {PACKAGE: "*"}} if mixed else {}
    dependencies = {PACKAGE: version}
    if mixed and not virtual:
        dependencies["root"] = "workspace:1.0.0"
    if virtual:
        dependencies["idle"] = "workspace:*"
    dev = {OTHER: OLD} if mixed else {PACKAGE: version, OTHER: OLD}
    if virtual:
        dev["idle"] = "workspace:^"
    optional = {"optionalDependencies": {PACKAGE: version}} if mixed else {}
    worker = {"optionalDependencies": {"idle": "workspace:~"}} if virtual else {}
    if mixed and not virtual:
        worker = {"dependencies": {"idle": "workspace:^1.0.0"}}
        optional["optionalDependencies"]["root"] = "workspace:~1.0.0"
    files = {
        "pnpm-workspace.yaml": "packages:\n  - 'apps/web'\n  - \"apps/idle\"\n  - apps/api\n",
        "package.json": member("root", devDependencies={DEV: version}, **worker),
        "apps/api/package.json": member("api", dependencies=dependencies, **peer),
        "apps/web/package.json": member("web", devDependencies=dev, **optional),
        "apps/idle/package.json": member("idle"),
    }
    if virtual:
        files["pnpm-workspace.yaml"] = "packages:\n- apps/web\n- apps/idle\n- apps/api\n- apps/worker\n"
        files["apps/worker/package.json"] = files.pop("package.json")
    elif mixed:
        files["pnpm-workspace.yaml"] = "packages: [apps/web, 'apps/idle', apps/api,]\n"
    return files


def generate_workspace_lock(run, root, registry, label, files, *, frozen=False):
    directory = root / label
    directory.mkdir()
    for path, source in files.items():
        target = directory / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(source.encode())
    flags = ["--frozen-lockfile"] if frozen else []
    run(directory, "install", "--registry=" + registry, "--offline", "--lockfile-only",
        "--ignore-scripts", "--ignore-pnpmfile", *flags)
    for path, source in files.items():
        require((directory / path).read_bytes() == source.encode())
    require(not any(directory.rglob("node_modules")))
    return dict(files, **{"pnpm-lock.yaml": (directory / "pnpm-lock.yaml").read_bytes().decode()})


def shared_update(run, binary, root, registry, blobs, *, mixed=False, virtual=False, reviewed_workspace=False):
    """Use the warmed store only. The reference and proposal use distinct directories."""
    def generate(label, files, *, frozen=False):
        prefix = "virtual-" if virtual else "mixed-" if mixed else ""
        return generate_workspace_lock(run, root, registry, prefix + label, files, frozen=frozen)

    before = generate("shared-base", shared_files(OLD, mixed=mixed, virtual=virtual))
    after = generate("shared-reference", shared_files(NEW, mixed=mixed, virtual=virtual))
    releases = {"npm:" + name: [NEW] for name in [PACKAGE, DEV]}
    releases["npm:" + OTHER] = [OLD]
    plan = dict(files=before, config="{groupName:'trial'}", releases=releases)
    proc = subprocess.run([binary, "plan"], input=json.dumps(plan).encode(), env={}, cwd=root,
                          capture_output=True, timeout=30, check=True)
    report = json.loads(proc.stdout)
    require(not proc.stderr and not report["warnings"])
    # Two declarations of the shared leaf, one scoped leaf and one
    # unchanged development dependency. Local links never request a release.
    require(report["dependencies"] == 4)
    owner, = report["workspaces"]
    group, = report["groups"]
    third = "apps/worker/package.json" if virtual else "package.json"
    paths = ["apps/api/package.json", "apps/web/package.json", third]
    members = ["apps/api/package.json", "apps/idle/package.json", "apps/web/package.json"]
    if virtual:
        members.append(third)
    require(owner["manifest"] == ("pnpm-workspace.yaml" if virtual else "package.json"))
    require(owner["lockfile"] == "pnpm-lock.yaml" and group["checked_files"] == paths)
    require(owner["manager"] == "pnpm" and owner["members"] == members)
    require(owner["shared_lock"] == dict(affected_groups={"trial": paths}, conflicts=[],
                                         blockers=["shared_resolution_disabled"]))
    require(group["name"] == "trial" and len(group["jobs"]) == 3)
    updates = []
    for job in group["jobs"]:
        update, = job["updates"]
        require(job["manager"] == "npm")
        require(job["workspace"] == Path(update["dep"]["file"]).parent.as_posix())
        updates.append(update)
    data = transaction(before, blobs)
    leaf, scoped = data["trusted"]
    data["trusted"] = [dict(leaf, file=path) for path in paths[:2]] + [dict(scoped, file=paths[2])]
    expected = [dict(dep=dict(manager="npm", datasource="npm", file=t["file"], name=t["package"],
                              current=OLD), next=NEW) for t in data["trusted"]]
    require(sorted(updates, key=lambda u: u["dep"]["file"]) == expected)
    data["group"]["updates"] = updates

    def verify(payload, valid):
        out = subprocess.run([binary, "verify-pnpm-workspace", "trial", data["revision"]],
                             input=json.dumps(payload).encode(), cwd=root, env={},
                             capture_output=True, timeout=30)
        if not valid:
            require(out.returncode == 1 and not out.stdout
                    and out.stderr == b"renovo: invalid pnpm workspace transaction\n")
            return None
        require(not out.returncode and not out.stderr)
        return json.loads(out.stdout)

    patch = verify(data, True)
    require(sorted(patch) == paths + ["pnpm-lock.yaml"] and before | patch == after)
    require(generate("shared-frozen", before | patch, frozen=True) == after)
    partial = dict(data, group=dict(name="trial", updates=expected[1:]), trusted=data["trusted"][1:])
    verify(partial, False)
    verify(dict(data, files=after), False)
    # Keep the complete valid values. Only the record shape is ambiguous.
    positional = [[row["package"], row["tgz_base64"]] for row in data["archives"]]
    verify(dict(data, archives=positional), False)
    extended = [dict(updates[0], dep=dict(updates[0]["dep"], unexpected=True)), *updates[1:]]
    verify(dict(data, group=dict(name="trial", updates=extended)), False)
    metrics=dict(importers=4, updates=3, archives=2, changed_files=4, negative_cases=4)
    if reviewed_workspace:
        tag="virtual-" if virtual else "mixed-" if mixed else ""
        candidate=local_workspace_branch(binary,root,tag+"shared-reviewed-branch",before,patch,data,
                                         "sha256" if virtual or mixed else "sha1",reviewed_local=True)
        require(generate("shared-reviewed-frozen",candidate,frozen=True)==after)
        metrics.update(reviewed_local_branches=1,reviewed_stage_checks=1,
                       withdrawn_reviewed_stage_holds=1,reviewed_local_restores=1,
                       restored_reviewed_stage_checks=1,restored_generic_stage_holds=1,
                       generic_stage_holds=1,generic_restore_holds=1,
                       restored_commit_retries=1,committed_candidate_frozen=1)
    return metrics


def local_workspace_branch(binary, root, label, before, patch, request, object_format, *, reviewed_local=False):
    """Bind an independently generated proposal to one disposable Git tree."""
    repository = root / label
    repository.mkdir()
    env = {"HOME": str(root / "home"), "PATH": os.environ["PATH"],
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
           "GIT_NO_REPLACE_OBJECTS": "1", "GIT_TERMINAL_PROMPT": "0"}

    def git(*args):
        command = ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                   "-c", "commit.gpgSign=false", "-c", "core.hooksPath=/dev/null",
                   "-c", "core.fsmonitor=false", *args]
        return subprocess.run(command, cwd=repository, env=env, capture_output=True,
                              check=True, timeout=30).stdout

    git("init", "-q", "-b", "main", "--object-format=" + object_format)
    for path, source in before.items():
        target = repository / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(source.encode())
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD").decode().strip()
    require(len(base) == {"sha1": 40, "sha256": 64}[object_format])
    payload = dict(request, revision=base)

    def branch():
        result = subprocess.run([binary, "branch-pnpm-workspace", "trial", base],
                                cwd=repository, env=env, capture_output=True, check=True,
                                input=json.dumps(payload).encode(), timeout=30)
        require(not result.stderr)
        return json.loads(result.stdout)

    result = branch()
    commit = result["commit"]
    require(result["created"] is True)
    require(git("rev-parse", commit + "^").decode().strip() == base)
    tree = git("rev-parse", commit + "^{tree}").decode().strip()
    require(result["branch"] == f"renovo/{base}/{tree}")
    require(git("rev-parse", "refs/heads/" + result["branch"]).decode().strip() == commit)
    require(set(git("diff", "--name-only", "-z", base, commit).split(b"\0")[:-1])
            == {path.encode() for path in patch})
    candidate={}
    for path, source in (before | patch).items():
        observed=git("show", commit + ":" + path)
        require(observed == source.encode())
        candidate[path]=observed.decode()
    repeated = branch()
    require(repeated == dict(result, created=False))
    stage = subprocess.run([binary, "stage-check", base, tree, commit], cwd=repository,
                           env=env, capture_output=True, timeout=30)
    require(stage.returncode == 1 and not stage.stdout)
    if reviewed_local:
        def native(args, body=None, hold=None):
            result=subprocess.run([binary,*args],cwd=repository,env=env,capture_output=True,
                                  input=json.dumps(body).encode() if body is not None else b"", timeout=30)
            if hold:
                require(result.returncode==1 and not result.stdout and result.stderr==hold)
                return None
            require(not result.returncode and not result.stderr)
            return json.loads(result.stdout)
        reviewed=["stage-check-pnpm-workspace","trial",base,tree,commit]
        restore=["restore-pnpm-workspace","trial",base,tree,commit]
        observation=dict(files=len(patch),tree=tree,commit=commit,revision=base,reviewed_only=True,remote_stage=False)
        refs=git("show-ref")
        require(native(reviewed,payload)==observation and git("show-ref")==refs)
        native(restore,payload,hold=b"renovo: pnpm workspace restoration failed\n")
        require(native(["withdraw-local",base,tree,commit])==dict(restored=False,commit=commit))
        native(["restore-local",base,tree,commit],hold=b"renovo: unsupported project layout\n")
        native(reviewed,payload,hold=b"renovo: pnpm workspace reviewed local stage check failed\n")
        native(["branch-pnpm-workspace","trial",base],payload,hold=b"renovo: pnpm workspace publication failed\n")
        require(native(restore,payload)==dict(restored=True,commit=commit))
        require(native(reviewed,payload)==observation)
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        require(branch()==dict(result,created=False))
        native(restore,payload,hold=b"renovo: pnpm workspace restoration failed\n")
    require(git("rev-parse", "HEAD").decode().strip() == base and not git("status", "--porcelain"))
    return candidate


def divergent_shared_update(run, binary, root, registry, blobs, *, reviewed_workspace=False):
    """The same package may retain another version or merge into an existing target."""
    api = "apps/api/package.json"
    web = "apps/web/package.json"
    lock = "pnpm-lock.yaml"

    def replace(files, file, current, target):
        old = files[file]
        needle = json.dumps(PACKAGE) + ": " + json.dumps(current)
        require(old.count(needle) == 1)
        files[file] = old.replace(needle, json.dumps(PACKAGE) + ": " + json.dumps(target))

    for alternate in (ALT, NEW):
        initial = shared_files(OLD)
        replace(initial, web, OLD, alternate)
        final = dict(initial)
        replace(final, api, OLD, NEW)
        prefix = "divergent-" + alternate
        before = generate_workspace_lock(run, root, registry, prefix + "-base", initial)
        after = generate_workspace_lock(run, root, registry, prefix + "-reference", final)
        plan = dict(
            files=before,
            config="{groupName:'trial',packageRules:[{matchFileNames:['apps/web/package.json'],enabled:false}]}",
            releases={"npm:" + PACKAGE: [NEW], "npm:" + DEV: [OLD], "npm:" + OTHER: [OLD]},
        )

        def native_plan(files):
            out = subprocess.run([binary, "plan"], cwd=root, env={}, check=True, timeout=30,
                                 capture_output=True, input=json.dumps(dict(plan, files=files)).encode())
            require(not out.stderr)
            return json.loads(out.stdout)

        report = native_plan(before)
        owner, = report["workspaces"]
        group, = report["groups"]
        job, = group["jobs"]
        update, = job["updates"]
        require(not report["warnings"] and group["checked_files"] == [api])
        require(owner["shared_lock"]["blockers"] == ["shared_resolution_disabled"])
        require(update == dict(dep=dict(manager="npm", datasource="npm", file=api,
                                        name=PACKAGE, current=OLD), next=NEW))
        data = transaction(before, blobs)
        data["group"]["updates"] = [update]
        data["trusted"] = [dict(data["trusted"][0], file=api)]
        data["archives"] = data["archives"][:1]
        result = subprocess.run([binary, "verify-pnpm-workspace", "trial", data["revision"]],
                                cwd=root, env={}, check=True, timeout=30,
                                capture_output=True, input=json.dumps(data).encode())
        require(not result.stderr)
        patch = json.loads(result.stdout)
        require(set(patch) == {api, lock})
        require(before | patch == after and before[web] == after[web])
        require(not native_plan(before | patch)["groups"])
        require(generate_workspace_lock(run, root, registry, prefix + "-frozen",
                                        before | patch, frozen=True) == after)
        candidate=local_workspace_branch(binary, root, prefix + "-branch", before, patch, data,
                                          "sha1" if alternate == ALT else "sha256",
                                          reviewed_local=reviewed_workspace)
        if reviewed_workspace:
            require(generate_workspace_lock(run,root,registry,prefix+"-reviewed-frozen",
                                            candidate,frozen=True)==after)
    metrics=dict(cases=2, frozen_offline=2, unchanged_importers=2,
                 local_branches=2, remote_stage_holds=2)
    if reviewed_workspace:
        metrics.update(reviewed_stage_checks=2,withdrawn_reviewed_stage_holds=2,
                       reviewed_local_restores=2,restored_reviewed_stage_checks=2,
                       restored_generic_stage_holds=2,generic_restore_holds=2,
                       restored_commit_retries=2,committed_candidate_frozen=2)
    return metrics


def replay(binary, pnpm, root, *, reviewed_workspace=False):
    home = root / "home"
    home.mkdir()
    env = dict(PATH=os.environ["PATH"], HOME=str(home), CI="true", PNPM_DISABLE_SELF_UPDATE_CHECK="true")

    def run(cwd, *args):
        result = subprocess.run([pnpm, *args], cwd=cwd, env=env, capture_output=True, timeout=45, check=True)
        return result.stdout.decode()

    require(run(root, "--version").strip() == PIN)
    blobs = {p: {v: archive(p, v) for v in (OLD, NEW)} for p in (PACKAGE, DEV)}
    blobs[OTHER] = {OLD: archive(OTHER, OLD)}
    blobs[PACKAGE][ALT] = archive(PACKAGE, ALT)
    locks = {}
    optional = {}
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Registry) as server:
        registry = f"http://127.0.0.1:{server.server_port}"
        server.routes = {}
        server.lock = threading.Lock()
        server.reads = set()
        server.invalid = threading.Event()
        for package, releases in blobs.items():
            server.routes["/" + package] = metadata(registry, package, releases)
            for version, blob in releases.items():
                server.routes[path(package, version)] = blob
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for version in [OLD, NEW]:
                warm = root / ("prime-" + version)
                warm.mkdir()
                (warm / "package.json").write_text(manifest(version))
                run(warm, "install", "--registry=" + registry, "--ignore-scripts", "--ignore-pnpmfile")
                locks[version] = (warm / "pnpm-lock.yaml").read_bytes().decode()
                # An offline lockfile-only run can omit optional packages even
                # with a warm cache. Resolve both controls against the loopback
                # registry and require the expected optional snapshot.
                directory = root / ("optional-" + version)
                directory.mkdir()
                package = json.loads(manifest(version))
                package["optionalDependencies"] = package.pop("dependencies")
                source = json.dumps(package, indent=2) + "\n"
                (directory / "package.json").write_text(source)
                run(directory, "install", "--registry=" + registry, "--ignore-scripts", "--ignore-pnpmfile")
                lock = (directory / "pnpm-lock.yaml").read_bytes().decode()
                require(lock.count("    optional: true\n") == 1)
                optional[version] = {"package.json": source, "pnpm-lock.yaml": lock}
                require(not server.invalid.is_set())
            warm = root / ("prime-" + ALT)
            warm.mkdir()
            source = json.loads(manifest(OLD))
            source["dependencies"][PACKAGE] = ALT
            (warm / "package.json").write_text(json.dumps(source))
            run(warm, "install", "--registry=" + registry, "--ignore-scripts", "--ignore-pnpmfile")
            require(not server.invalid.is_set())
            with server.lock:
                require(server.reads == server.routes.keys())
        finally:
            server.shutdown()
            thread.join()
    files = {"package.json": manifest(OLD), "pnpm-lock.yaml": locks[OLD]}
    data = transaction(files, blobs)
    out = subprocess.run([binary, "verify-pnpm", "trial", data["revision"]], cwd=root, env={},
                         input=json.dumps(data).encode(), capture_output=True, timeout=20, check=True)
    require(not out.stderr)
    proposed = json.loads(out.stdout)
    require(proposed == {"package.json": manifest(NEW), "pnpm-lock.yaml": locks[NEW]})
    # The disposable loopback server has shut down. Use two new checkouts
    # to rule out success from an existing node_modules directory.
    for version, pair in [(OLD, files), (NEW, proposed)]:
        work = root / ("verify-" + version)
        work.mkdir()
        for name, content in pair.items():
            (work / name).write_bytes(content.encode())
        rows = json.loads(run(work, "list", "--lockfile-only", "--depth=0", "--json"))
        row, = rows
        require(row["dependencies"][PACKAGE]["version"] == version)
        require(row["devDependencies"][DEV]["version"] == version)
        require(row["devDependencies"][OTHER]["version"] == OLD)
        run(work, "install", "--registry=" + registry, "--frozen-lockfile", "--offline",
            "--ignore-scripts", "--ignore-pnpmfile")
        for package, expected in [(PACKAGE, version), (DEV, version), (OTHER, OLD)]:
            installed = work / "node_modules" / package / "package.json"
            require(json.loads(installed.read_bytes()) == dict(name=package, version=expected))
        for name, content in pair.items():
            require((work / name).read_bytes() == content.encode())
    return dict(pnpm=PIN, grouped_updates=2, lists=2, frozen_offline=2, byte_matches=2,
                membership_cases=workspace_members(run, binary, root),
                importer_cases=workspace_importers(run, binary, root),
                peer_cases=peer_importers(run, binary, root, registry, locks[OLD]),
                bound=wildcard_peers(run, binary, root, registry, blobs, locks),
                optional=optional_leaves(run, binary, root, registry, blobs, optional),
                shared=shared_update(run,binary,root,registry,blobs,reviewed_workspace=reviewed_workspace),
                mixed=shared_update(run,binary,root,registry,blobs,mixed=True,reviewed_workspace=reviewed_workspace),
                virtual=shared_update(run,binary,root,registry,blobs,virtual=True,reviewed_workspace=reviewed_workspace),
                divergent=divergent_shared_update(run,binary,root,registry,blobs,reviewed_workspace=reviewed_workspace))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--pnpm", type=Path, default=shutil.which("pnpm"))
    parser.add_argument("--workspace-review",action="store_true",help="also compare typed local shared-workspace stage/recovery and committed frozen locks")
    args = parser.parse_args()
    try:
        require(args.pnpm)
        with tempfile.TemporaryDirectory() as d:
            print(json.dumps(replay(args.binary.resolve(strict=True), args.pnpm.resolve(strict=True), Path(d), reviewed_workspace=args.workspace_review)))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        sys.exit("pnpm replay failed")


if __name__ == "__main__":
    main()
