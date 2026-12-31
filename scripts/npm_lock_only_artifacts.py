"""Compare graph-preserving lock-only artifacts against a fixed npm CLI.

Only generated packages and an ephemeral loopback registry are used. The
registry origin in both npm lock outputs is normalized to the verifier's
canonical npmjs locator and back for independent local frozen installation.
No real package, credential, network registry or package script is used.
"""
import argparse
import base64
import gzip
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import urlsplit

from compare import load, require

REVISION = "a" * 40
MANIFEST, LOCK = "package.json", "package-lock.json"
NAMES = ("renovo-lock-only-caret", "renovo-lock-only-tilde", "renovo-lock-only-retained")
RELEASES = {NAMES[0]: ("1.0.1", "1.1.0"), NAMES[1]: ("1.0.1", "1.0.2"),
            NAMES[2]: ("2.0.0",)}
CANONICAL = "https://registry.npmjs.org/"


def archive(name, version):
    metadata = json.dumps(dict(name=name, version=version, license="MIT",
                               description="Synthetic inert test package")).encode()
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w") as contents:
            entry = tarfile.TarInfo("package/package.json")
            entry.size = len(metadata)
            entry.mode = 0o644
            contents.addfile(entry, io.BytesIO(metadata))
    return out.getvalue()


def integrity(raw):
    return "sha512-" + base64.b64encode(hashlib.sha512(raw).digest()).decode()


def generated():
    return {(name, version): archive(name, version)
            for name, versions in RELEASES.items() for version in versions}


def run_npm(npm, root, registry, action, cache):
    home = root / "home"
    home.mkdir(exist_ok=True)
    user_config = home / "empty-user.npmrc"
    global_config = home / "empty-global.npmrc"
    user_config.touch()
    global_config.touch()
    env = {"HOME": str(home), "PATH": str(npm.parent) + ":/usr/bin:/bin",
           "CI": "true", "NPM_CONFIG_USERCONFIG": str(user_config),
           "NPM_CONFIG_GLOBALCONFIG": str(global_config), "NPM_CONFIG_UPDATE_NOTIFIER": "false"}
    args = [str(npm), action, "--ignore-scripts", "--no-audit", "--no-fund",
            f"--registry={registry}", f"--cache={home / cache}", "--prefer-online",
            "--fetch-retries=0", "--fetch-timeout=10000"]
    if action != "ci":
        args.append("--package-lock-only")
    subprocess.run(args, cwd=root, env=env, check=True, capture_output=True, timeout=45)


def serve(packages):
    state = {"advanced": False, "unexpected": [], "requests": []}

    class Registry(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            path = urlsplit(self.path).path.removeprefix("/")
            state["requests"].append(path)
            raw = None
            kind = "application/json"
            if path in RELEASES:
                versions = RELEASES[path] if state["advanced"] else RELEASES[path][:1]
                releases = {}
                for version in versions:
                    package = packages[path, version]
                    tarball = f"{self.server.registry}{path}/-/{path}-{version}.tgz"
                    releases[version] = dict(name=path, version=version, license="MIT",
                                              dist=dict(tarball=tarball,
                                                        integrity=integrity(package),
                                                        shasum=hashlib.sha1(package).hexdigest()))
                raw = json.dumps(dict(name=path, versions=releases,
                                      **{"dist-tags": {"latest": versions[-1]}})).encode()
            else:
                for (name, version), package in packages.items():
                    if path == f"{name}/-/{name}-{version}.tgz" and (
                            state["advanced"] or version == RELEASES[name][0]):
                        raw, kind = package, "application/octet-stream"
                        break
            if raw is None:
                state["unexpected"].append(path)
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Registry)
    server.registry = f"http://127.0.0.1:{server.server_port}/"
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, thread, state


def reference(npm, root, registry, state):
    declarations = dict(zip(NAMES, ("^1.0.0", "~1.0.0", "2.0.0"), strict=True))
    manifest = json.dumps(dict(name="renovo-lock-only-fixture", version="0.1.0",
                               dependencies=declarations), indent=2) + "\n"
    (root / MANIFEST).write_text(manifest)
    run_npm(npm, root, registry, "install", "initial-cache")
    before = (root / LOCK).read_text()
    state["advanced"] = True
    run_npm(npm, root, registry, "update", "advanced-cache")
    after = (root / LOCK).read_text()
    require((root / MANIFEST).read_text() == manifest and before != after)
    old, new = load(before.encode()), load(after.encode())
    require(old["packages"][""] == new["packages"][""])
    for name, versions in RELEASES.items():
        key = f"node_modules/{name}"
        require(old["packages"][key]["version"] == versions[0]
                and new["packages"][key]["version"] == versions[-1])
        for graph in (old, new):
            node = graph["packages"][key]
            require(node["resolved"] == f"{registry}{name}/-/{name}-{node['version']}.tgz")
    require(old["packages"][f"node_modules/{NAMES[-1]}"] ==
            new["packages"][f"node_modules/{NAMES[-1]}"])
    require(before.count(registry) == after.count(registry) == len(NAMES))
    return manifest, before.replace(registry, CANONICAL), after.replace(registry, CANONICAL)


def request(manifest, before, after, packages):
    old, new = load(before.encode()), load(after.encode())
    declarations = load(manifest.encode())["dependencies"]
    receipts, updates = [], []
    for name in NAMES[:2]:
        key = f"node_modules/{name}"
        def approved(node):
            raw = packages[name, node["version"]]
            require(node["integrity"] == integrity(raw))
            return dict(node=node, script_free=True, tgz_base64=base64.b64encode(raw).decode())
        receipts.append(dict(package=name, old=approved(old["packages"][key]),
                             new=approved(new["packages"][key])))
        updates.append(dict(dep=dict(file=MANIFEST, manager="npm", datasource="npm",
                                    name=name, current=declarations[name]),
                            next=new["packages"][key]["version"]))
    return dict(files={MANIFEST: manifest, LOCK: before}, revision=REVISION,
                group=dict(name="lock-only", updates=updates), trusted=receipts)


def replay(npm, binary):
    version = subprocess.run([str(npm), "--version"], env={"PATH": str(npm.parent) + ":/usr/bin:/bin"},
                            check=True, capture_output=True, timeout=10)
    require(version.stdout == b"11.21.3\n" and not version.stderr)
    packages = generated()
    server, thread, state = serve(packages)
    try:
        with TemporaryDirectory() as work:
            root = Path(work)
            manifest, before, after = reference(npm, root, server.registry, state)
            req = request(manifest, before, after, packages)
            if binary:
                command = [binary, "verify-npm-lock-only", "lock-only", REVISION]
                original = {name: (root / name).read_bytes() for name in (MANIFEST, LOCK)}
                def observation(name, lock, installed, candidate):
                    query = dict(schema=1, package=name, manifest=manifest, lock=lock,
                                 releases=list(RELEASES[name]))
                    result = subprocess.run([binary, "inspect-npm-lock"], env={},
                                            input=json.dumps(query).encode(), cwd=root,
                                            capture_output=True, check=True, timeout=20)
                    require(not result.stderr and load(result.stdout) == dict(
                        schema=1, locked=installed, lock_only=candidate is not None,
                        candidate=candidate))
                for name in NAMES[:2]:
                    observation(name, before, *RELEASES[name])
                result = subprocess.run(command, env={}, input=json.dumps(req).encode(),
                                        cwd=root, capture_output=True, check=True, timeout=20)
                require(not result.stderr and load(result.stdout) == {LOCK: after})
                require(all((root / name).read_bytes() == original[name] for name in original))
                req["files"][LOCK] = after
                stale = subprocess.run(command, env={}, input=json.dumps(req).encode(),
                                       cwd=root, capture_output=True, timeout=20)
                require(stale.returncode == 1 and not stale.stdout)
                normalized = load(result.stdout)[LOCK]
                for name in NAMES[:2]:
                    observation(name, normalized, RELEASES[name][-1], None)
                require(normalized.count(CANONICAL) == len(NAMES))
                (root / LOCK).write_text(normalized.replace(CANONICAL, server.registry))
            frozen = (root / LOCK).read_bytes()
            run_npm(npm, root, server.registry, "ci", "frozen-cache")
            require((root / LOCK).read_bytes() == frozen and (root / MANIFEST).read_text() == manifest)
            for name, versions in RELEASES.items():
                installed = load((root / "node_modules" / name / MANIFEST).read_bytes())
                require(installed["version"] == versions[-1])
            require(not state["unexpected"] and state["requests"])
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    return dict(reference_npm="11.21.3", selected_updates=2, unchanged_records=1,
                canonical_locator_normalization=True, frozen_installs=1,
                native_byte_matches=int(binary is not None), stale_holds=int(binary is not None),
                advisory_candidates=2 * int(binary is not None),
                unchanged_advisory_replans=2 * int(binary is not None))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--npm", type=Path, default=Path(shutil.which("npm") or "npm"))
    parser.add_argument("--binary", type=Path)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True) if args.binary else None
        print(json.dumps(replay(args.npm.absolute(), binary), sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Synthetic npm lock-only replay failed\n")


if __name__ == "__main__":
    main()
