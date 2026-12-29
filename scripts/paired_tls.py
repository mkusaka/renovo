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
import ssl
import subprocess
import tempfile
import threading
import time

LARGE = 25_000
CA_BUNDLE = "/etc/ssl/certs/ca-certificates.crt"


class Registry(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        expected = None if self.path == "/public" else ["Bearer synthetic-" + self.path[1:]]
        authorized = self.headers.get_all("Authorization") == expected
        with self.server.lock:
            self.server.seen[self.path if authorized else "wrong-authorization"] += 1
        if not authorized:
            self.send_error(403)
            return

        if self.path == "/held":
            time.sleep(2)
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


def exercise(binary, cert, server):
    def run(name, expected=None):
        scope = {
            "repository": "org/project", "workspace": "web",
            "manager": "npm", "datasource": "npm", "package": "demo",
        }
        grant = {
            "scope": scope.copy(),
            "mode": "public" if name == "public" else "bearer",
            "ttl_seconds": 1 if name == "held" else 10,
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
        result = subprocess.run(cmd, input=envelope, capture_output=True, env={}, timeout=25)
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
    expected_reads = (
        "/metadata", "/public", "/denied", "/redirect", "/identity", "/reflect",
        "/parallel-a", "/parallel-b", "/held", "/large", "/broken",
    )
    with server.lock:
        if server.seen != collections.Counter(expected_reads):
            raise RuntimeError("unexpected read count, endpoint or authorization")
    print("PASS 13 invocations, 11 authorized HTTP requests, no redirects followed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="trusted Renovo executable")
    binary = parser.parse_args().binary.resolve(strict=True)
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
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(cert, key)
            server.socket = context.wrap_socket(server.socket, server_side=True)
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                exercise(binary, cert, server)
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    main()
