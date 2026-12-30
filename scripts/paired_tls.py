#!/usr/bin/env python3
"""Opt-in Linux replay: python3 -I scripts/paired_tls.py target/debug/renovo

Use a trusted Renovo build, a merged /usr, rootless bubblewrap with PID
namespaces, OpenSSL, and system curl using the Debian CA bundle location.
The temporary certificate is visible as a trust root only inside the test
mount namespace. The server key stays outside it. The network namespace
is shared with the host. Every requested URL uses numeric IPv4 loopback.
No production credentials, DNS changes or privileged setup are required.
"""

import argparse
import collections
import concurrent.futures
import http.server
import json
from pathlib import Path
import secrets
import socket
import ssl
import subprocess
import tempfile
import threading
import time

LARGE = 25_000
# Let the supervisor finish its own 30s deadline and reap children first.
PAIRED_TIMEOUT = 35
HELD_TTL = 2
CA_BUNDLE = "/etc/ssl/certs/ca-certificates.crt"


# Same package, workspace and repository. Only the manager and datasource differ.
ROUTES = {
    "npm": ("npm", "1.2.3", {"name": "demo", "versions": {"1.2.3": {}}}),
    "dockerfile": ("docker", "2.3.4", {"name": "demo", "tags": ["2.3.4"]}),
    "bundler": ("rubygems", "3.4.5", [{"number": "3.4.5"}]),
    "bun": ("npm", "4.5.6", {"name": "demo", "versions": {"4.5.6": {}}}),
    "nuget": ("nuget", "5.6.7", {"versions": ["5.6.7"]}),
    "pep621": ("pypi", "6.7.8", {"info": {"name": "demo"},
                                 "releases": {"6.7.8": [{"yanked": False}]}}),
}


DOCKER = {f"/v2/team/{case}/tags/list": case for case in (
    "complete", "linked", "partial", "range", "challenge", "denied",
    "identity", "duplicate", "truncated", "advertised",
)}


AUTH_DENIALS = {f"/auth/{manager}/{status}": (manager, status)
                for manager in ROUTES for status in (401, 403)}


class Registry(http.server.BaseHTTPRequestHandler):
    def docker_page(self, case):
        # Even on failure the payload would otherwise be a valid page.
        name = "team/other" if case == "identity" else "team/" + case
        body = json.dumps(dict(name=name, tags=["2.3.4"])).encode()
        self.send_response({"challenge": 401, "denied": 403, "partial": 206}.get(case, 200))
        if case == "linked":
            self.send_header("LiNk", '</forbidden>; rel="next"')
        if case == "range":
            self.send_header("Content-Range", f"bytes 0-{len(body)-1}/{len(body)+1}")
        if case in ("challenge", "advertised"):
            realm = f"https://127.0.0.1:{self.server.server_port}/forbidden"
            self.send_header("WWW-Authenticate", f'Bearer realm="{realm}"')
        if case == "duplicate":
            self.send_header("content-length", str(len(body)))
        self.send_header("Content-Length", str(len(body) + int(case == "truncated")))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        expected = None if self.path == "/public" else ["Bearer synthetic-" + self.path[1:]]
        if self.path in self.server.markers:
            expected = ["Bearer " + self.server.markers[self.path]]
        authorized = self.headers.get_all("Authorization") == expected
        with self.server.lock:
            self.server.seen[self.path if authorized else "wrong-authorization"] += 1
        if not authorized:
            self.send_error(403)
            return

        if self.path in DOCKER:
            self.docker_page(DOCKER[self.path])
            return
        if self.path in self.server.cancelled:
            admitted, disconnected = self.server.cancelled[self.path]
            self.connection.settimeout(15)
            admitted.set()
            try:
                if self.connection.recv(1) == b"":
                    disconnected.set()
            except (ConnectionResetError, BrokenPipeError):
                disconnected.set()
            return
        if self.path == "/held":
            time.sleep(HELD_TTL + 1)
        code = {"/denied": 403, "/redirect": 302}.get(self.path, 200)
        version = {"/reflect": "synthetic-reflect", "/parallel-b": "3.4.5"}.get(self.path, "1.2.3")
        versions = {version: {}}
        if self.path == "/large":
            versions = {f"1.0.{i}": {} for i in range(LARGE)}
        metadata = {
            "name": "incorrect" if self.path == "/identity" else "demo",
            "versions": versions,
            "note": "discard raw metadata",
        }
        if self.path.startswith("/private/"):
            # Hold the responses until every credential has been checked.
            self.server.overlap.wait(timeout=10)
            metadata = ROUTES[self.path.removeprefix("/private/")][2]
        if self.path in AUTH_DENIALS:
            manager, code = AUTH_DENIALS[self.path]
            metadata = ROUTES[manager][2]
        body = b'{"name":"demo","versions":{' if self.path == "/broken" else json.dumps(metadata).encode()
        try:
            self.send_response(code)
            if code == 302:
                self.send_header("Location", "/forbidden")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except OSError:
            if self.path != "/held":
                raise

    def log_message(self, *args):
        pass


def namespace(binary):
    return [
        "/usr/bin/bwrap", "--die-with-parent", "--unshare-pid",
        "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
        "--dev", "/dev", "--proc", "/proc",
        "--ro-bind", str(binary), "/renovo",
    ]


def invoke(server, command, data):
    with server.lock:
        server.invocations += 1
    return subprocess.run(command, input=data, capture_output=True, env={}, timeout=PAIRED_TIMEOUT)


def private_jobs(binary, cert, server):
    cmd = namespace(binary) + ["--ro-bind", str(cert), CA_BUNDLE, "/renovo"]

    def scope(manager):
        return dict(repository="org/project", workspace="app", package="demo",
                    manager=manager, datasource=ROUTES[manager][0])

    def envelope(path, owner, caller):
        grant = dict(scope=scope(owner), ttl_seconds=30, mode="bearer",
                     endpoint=f"https://127.0.0.1:{server.server_port}{path}")
        return json.dumps(dict(job=scope(caller), grant=grant, bearer=server.markers[path])).encode()

    def paired(owner, caller):
        data = envelope("/private/" + owner, owner, caller)
        result = invoke(server, cmd + ["lookup-paired"], data)
        if owner == caller:
            if result.returncode or result.stderr or json.loads(result.stdout) != [ROUTES[owner][1]]:
                raise RuntimeError("private registry result mismatch")
        elif (not result.returncode or result.stdout
              or result.stderr != b"renovo: paired metadata lookup failed\n"):
            raise RuntimeError("cross-manager request did not fail closed")

    def cancel(manager):
        path = "/cancel/" + manager
        admitted, disconnected = server.cancelled[path]
        data = envelope(path, manager, manager)
        owner, private = socket.socketpair()
        worker, broker = socket.socketpair()
        with owner, private, worker, broker:
            owner.settimeout(5)
            worker.settimeout(5)
            with subprocess.Popen(cmd + ["lookup-channel"], stdin=private, stdout=broker,
                                  stderr=subprocess.PIPE, env={}, close_fds=True) as child:
                with server.lock:
                    server.invocations += 1
                private.close()
                broker.close()
                try:
                    owner.sendall(bytes(1) + len(data).to_bytes(4, "big") + data)
                    worker.sendall(b"RENOVO/1 RELEASES\n")
                    worker.shutdown(socket.SHUT_WR)
                    if not admitted.wait(10):
                        raise RuntimeError("authenticated request was not received")
                    server.cancelling.wait(timeout=10)
                    # Reject an early transport failure masquerading as a
                    # successful cancellation after the barrier releases.
                    if disconnected.is_set() or child.poll() is not None:
                        raise RuntimeError("authenticated request ended before cancellation")
                    owner.close()
                    if not disconnected.wait(3) or not child.wait(timeout=3):
                        raise RuntimeError("authenticated request survived supervisor disconnect")
                    if worker.recv(1) or child.stderr.read() != b"renovo: metadata gateway failed\n":
                        raise RuntimeError("unexpected cancelled lookup output")
                finally:
                    if child.poll() is None:
                        child.kill()

    with concurrent.futures.ThreadPoolExecutor(len(ROUTES)) as pool:
        # Each approval must work in its own job, then fail for every other job.
        approved = [pool.submit(paired, manager, manager) for manager in ROUTES]
        for result in approved:
            result.result()
        denied = [pool.submit(paired, owner, caller)
                  for owner in ROUTES for caller in ROUTES if caller != owner]
        for result in denied:
            result.result()
        cancelled = [pool.submit(cancel, manager) for manager in ROUTES]
        for result in cancelled:
            result.result()

    def refuse(data):
        result = invoke(server, cmd + ["lookup-paired"], data)
        if (result.returncode != 1 or result.stdout
                or result.stderr != b"renovo: paired metadata lookup failed\n"):
            raise RuntimeError("credential denial exposed a result")

    # Return valid release data behind both HTTP failures. A successful
    # response decoder alone cannot establish permission to read it.
    for path, (manager, _) in AUTH_DENIALS.items():
        refuse(envelope(path, manager, manager))
    with server.lock:
        before = server.seen.copy()
    for manager in ROUTES:
        original = envelope(f"/auth/{manager}/401", manager, manager)
        changed = json.loads(original)
        changed["job"]["package"] = "other"
        refuse(json.dumps(changed).encode())
        changed = json.loads(original)
        changed["bearer"] = ""
        refuse(json.dumps(changed).encode())
    with server.lock:
        if before != server.seen:
            raise RuntimeError("invalid package or empty bearer reached the registry")
    print(f"PASS {len(ROUTES)} managers, {len(AUTH_DENIALS)} HTTP denials, "
          f"{2 * len(ROUTES)} denials before transport", flush=True)


def docker_jobs(binary, cert, server):
    cmd = namespace(binary) + ["--ro-bind", str(cert), CA_BUNDLE, "/renovo", "lookup-paired"]
    origin = f"127.0.0.1:{server.server_port}"

    def check(path, image, *, caller=None, success=False):
        scope = dict(repository="org/project", workspace="app", package=image,
                     manager="dockerfile", datasource="docker")
        grant = dict(scope=scope, endpoint=f"https://{origin}{path}", mode="bearer", ttl_seconds=30)
        job = dict(scope, package=caller or image)
        data = json.dumps(dict(job=job, grant=grant, bearer=server.markers[path])).encode()
        result = invoke(server, cmd, data)
        if success:
            if result.returncode or result.stderr or json.loads(result.stdout) != ["2.3.4"]:
                raise RuntimeError("complete Distribution page rejected")
        elif (result.returncode != 1 or result.stdout
              or result.stderr != b"renovo: paired metadata lookup failed\n"):
            raise RuntimeError("unexpected Docker response")

    for path, case in DOCKER.items():
        check(path, f"{origin}/team/{case}", success=case == "complete")

    # Only the declared package or caller changes. The actual endpoint
    # remains the local fixture, including for every denied origin.
    path = "/v2/team/complete/tags/list"
    with server.lock:
        before = server.seen.copy()
    check(path, f"127.0.0.2:{server.server_port}/team/complete")
    check(path, "127.0.0.1/team/complete")
    check(path, f"{origin}/other/complete")
    check(path, f"{origin}/team/complete", caller=f"{origin}/team/other")
    with server.lock:
        if before != server.seen:
            raise RuntimeError("Docker scope mismatch reached the registry")
    print("PASS Docker Distribution, 10 authenticated pages, 4 denials before transport", flush=True)


def exercise(binary, cert, server):
    def run(name, expected=None):
        scope = {
            "repository": "org/project", "workspace": "web",
            "manager": "npm", "datasource": "npm", "package": "demo",
        }
        grant = {
            "scope": scope.copy(),
            "mode": "public" if name == "public" else "bearer",
            "ttl_seconds": HELD_TTL if name == "held" else 10,
            "endpoint": f"https://127.0.0.1:{server.server_port}/{name}",
        }
        request = {"job": scope, "grant": grant}
        if name != "public":
            request["bearer"] = "synthetic-" + name
        if name == "crossed":
            scope["workspace"] = "other"
        envelope = json.dumps(request).encode()
        if name == "large":
            envelope = envelope.ljust(64 * 1024, b" ")
        cmd = namespace(binary)
        if name != "untrusted":
            cmd.extend(["--ro-bind", str(cert), CA_BUNDLE])
        cmd.extend(["/renovo", "lookup-paired"])
        result = invoke(server, cmd, envelope)
        if expected is None:
            valid = (result.returncode != 0 and not result.stdout
                     and result.stderr == b"renovo: paired metadata lookup failed\n")
        else:
            valid = (result.returncode == 0 and not result.stderr
                     and json.loads(result.stdout) == expected)
        if not valid:
            raise RuntimeError(f"{name} failed with exit status {result.returncode}")
        print("PASS", name, flush=True)

    run("metadata", ["1.2.3"])
    run("public", ["1.2.3"])
    for name in ("denied", "redirect", "identity", "reflect", "untrusted", "crossed"):
        run(name)
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        first = pool.submit(run, "parallel-a", ["1.2.3"])
        second = pool.submit(run, "parallel-b", ["3.4.5"])
        first.result()
        second.result()
    run("held")
    run("large", sorted(f"1.0.{i}" for i in range(LARGE)))
    run("broken")
    private_jobs(binary, cert, server)
    docker_jobs(binary, cert, server)
    expected_reads = (
        "/metadata", "/public", "/denied", "/redirect", "/identity", "/reflect",
        "/parallel-a", "/parallel-b", "/held", "/large", "/broken",
    )
    verify_counts(server, expected_reads)


def verify_counts(server, expected_reads):
    with server.lock:
        if server.seen != collections.Counter((*expected_reads, *server.markers)):
            raise RuntimeError("unexpected read count, endpoint or authorization")
        requests = sum(server.seen.values())
    print(f"PASS {server.invocations} invocations, {requests} authenticated or public requests, "
          f"{len(ROUTES)*(len(ROUTES)-1)} cross-manager denials, {len(server.cancelled)} in-flight cancellations")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="trusted Renovo executable")
    parser.add_argument("--private-only", action="store_true",
                        help="run only the concurrent private registry matrix")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory() as directory:
        cert = Path(directory) / "cert.pem"
        key = Path(directory) / "key.pem"
        subprocess.run([
            "/usr/bin/openssl", "req", "-newkey", "ec", "-pkeyopt",
            "ec_paramgen_curve:prime256v1", "-x509", "-nodes",
            "-keyout", str(key), "-out", str(cert), "-days", "1",
            "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
        ], env={}, check=True, capture_output=True, timeout=10)
        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Registry) as server:
            server.lock = threading.Lock()
            server.seen = collections.Counter()
            server.invocations = 0
            server.overlap = threading.Barrier(len(ROUTES))
            server.cancelling = threading.Barrier(len(ROUTES))
            server.cancelled = {"/cancel/" + manager: (threading.Event(), threading.Event())
                                for manager in ROUTES}
            server.markers = {prefix + manager: "synthetic-" + secrets.token_hex(16)
                              for prefix in ("/private/", "/cancel/") for manager in ROUTES}
            endpoints = AUTH_DENIALS if args.private_only else (*DOCKER, *AUTH_DENIALS)
            server.markers.update({path: "synthetic-" + secrets.token_hex(16)
                                   for path in endpoints})
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(cert, key)
            server.socket = context.wrap_socket(server.socket, server_side=True)
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                if args.private_only:
                    private_jobs(binary, cert, server)
                    verify_counts(server, ())
                else:
                    exercise(binary, cert, server)
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    main()
