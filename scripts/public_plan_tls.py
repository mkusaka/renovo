#!/usr/bin/env python3
"""Opt-in replay: python3 -I scripts/public_plan_tls.py target/debug/renovo

Run a trusted Linux Renovo build with the same prerequisites as paired_tls.py,
plus /usr/bin/python3, an executable temporary directory and access to the
test child's own parent command line inside a private PID namespace.

The CLI uses a fixed public npm origin. A test adapter mounted over curl only
inside bubblewrap checks the public-channel verb, exact arguments, URL and
empty header stream. It replaces only the URL with the local HTTPS fixture
and execs the real system curl. A one-day test certificate is trusted only
inside that mount namespace. Its key remains private to the test server.

This verifies permit preflight, process wiring, anonymous requests, response
validation, version selection and consistency across two workspaces. The
network namespace is shared. These checks establish neither external egress
isolation nor public DNS, registry TLS identity or live npm compatibility.
They need no registry credentials, host trust changes or elevated privileges.
"""

import argparse
import http.server
import json
from pathlib import Path
import runpy
import ssl
import subprocess
import tempfile
import threading

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / "fixtures" / "public-plan.json"
APP = "project/pkgs/app"
APP_FILE = f"{APP}/package.json"
LIB_FILE = "project/pkgs/lib/package.json"
DENIED = {"invalid", "workspace_extra", "workspace_wrong_owner",
          "workspace_missing", "workspace_alias_permit", "policy_stale", "policy_empty"}
DUAL = {"dual", "inconsistent", "workspace_external_alias", "workspace_optin",
        "policy_reenabled", "policy_minimum"}
POLICIES = {
    "policy_ignored": {"ignoreDeps": ["paint"]},
    "policy_stale": {"ignoreDeps": ["paint"]},
    "policy_disabled": {"packageRules": [{"matchDepNames": ["paint"], "enabled": False}]},
    "policy_scheduled": {"packageRules": [{"matchDepNames": ["paint"], "schedule": "* 1 * * *"}]},
    "policy_reenabled": {"packageRules": [
        {"matchDepNames": ["paint"], "enabled": False},
        {"matchDepNames": ["paint"], "matchUpdateTypes": ["minor"], "enabled": True},
    ]},
    "policy_empty": {"enabled": False},
    "policy_missing_clock": {"schedule": "* 1 * * *"},
    "policy_minimum": {"minimumGroupSize": 3},
}
ERRORS = {
    **dict.fromkeys(sorted(DENIED), "public lookup not approved"),
    "policy_missing_clock": "invalid or unsupported config",
    "inconsistent": "inconsistent public registry reads",
    "incomplete": "public lookup failed",
    "mismatch": "public lookup failed",
}

# Keep the allowlist narrow. A deliberate curl argument change in production
# requires reviewing this test before it will forward another request.
ADAPTER = r'''#!/usr/bin/python3 -I
import os
import re
import sys

with open(f"/proc/{os.getppid()}/cmdline", "rb") as parent:
    if parent.read(128).split(b"\0")[1:] != [b"public-channel", b""]:
        raise SystemExit(1)

arguments = sys.argv[1:]
if len(arguments) != 24 or not re.fullmatch(r"[0-9]{1,2}\.[0-9]{3}", arguments[15]):
    raise SystemExit(1)
if arguments != [
    "--disable", "--silent", "--globoff", "--proto", "=https", "--proto-redir",
    "=https", "--max-redirs", "0", "--tlsv1.2", "--noproxy", "*",
    "--connect-timeout", "5", "--max-time", arguments[15],
    "--max-filesize", "16777216", "--header", "@-", "--write-out",
    "%{response_code}", "--url", "https://registry.npmjs.org/picocolors",
]:
    raise SystemExit(1)
if sys.stdin.buffer.read(1):
    raise SystemExit(1)
arguments[-1] = "https://127.0.0.1:PORT/picocolors"
os.execve("/fixture-curl", ["/fixture-curl", *arguments], {})
'''


class PublicRegistry(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        mode = self.server.mode
        self.server.reads.append((self.path, "Authorization" not in self.headers))
        changed = mode == "inconsistent" and len(self.server.reads) == 2
        version = "1.1.0" if changed else "1.1.1"
        package = "other" if mode == "mismatch" else "picocolors"
        versions = {
            v: {"name": package, "version": v}
            for v in ("1.0.0", version, "1.2.0")
        }
        versions["1.2.0"]["deprecated"] = "withdrawn"
        if mode == "incomplete":
            del versions[version]["version"]
        if mode == "all_deprecated":
            for entry in versions.values():
                entry["deprecated"] = "withdrawn"
        body = json.dumps({"name": package, "versions": versions}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def request_for(mode):
    if mode in POLICIES:
        # Start from two external lookups for the same registry package.
        request = request_for("workspace_external_alias")
        snapshot = request["snapshot"]
        snapshot["config"] = json.dumps(dict(POLICIES[mode], groupName="weekly"))
        if mode == "policy_scheduled":
            snapshot["time"] = {"now": 0}
        if mode in ("policy_ignored", "policy_disabled", "policy_scheduled"):
            request["permits"] = request["permits"][:1]
        if mode == "policy_empty":
            request["permits"] = []
        return request
    request = json.loads(FIXTURE.read_text(encoding="utf-8"))
    if mode in ("dual", "inconsistent", "invalid"):
        request["permits"].append({
            "file": "api/package.json",
            "manager": "npm",
            "package": "other" if mode == "invalid" else "picocolors",
        })
        files = request["snapshot"]["files"]
        files["api/package.json"] = files["web/package.json"]

    if mode.startswith("workspace_"):
        snapshot = request["snapshot"]
        # The same registry target appears outside the owner. Suppression
        # follows the declaration key and owner, never the global registry key.
        direct = mode == "workspace_direct"
        member = "picocolors" if direct or mode == "workspace_external_alias" else "paint"
        deps = {"picocolors": "1.0.0"} if direct else {"paint": "npm:picocolors@1.0.0"}
        snapshot["files"].update({
            "project/package.json": '{"private":true,"workspaces":["pkgs/*"]}',
            APP_FILE: json.dumps({"name": "app", "version": "1.0.0", "dependencies": deps}),
            LIB_FILE: json.dumps({"name": member, "version": "3.0.0"}),
        })
        if mode in ("workspace_optin", "workspace_missing"):
            snapshot["config"] = "{groupName:'weekly',npm:{updateInternalDeps:true}}"
        permit = {"file": APP_FILE, "manager": "npm", "package": "picocolors"}
        if mode == "workspace_wrong_owner":
            request["permits"] = [permit]
        elif mode == "workspace_alias_permit":
            request["permits"].append({**permit, "package": "paint"})
            snapshot["config"] = "{groupName:'weekly',updateInternalDeps:true}"
        elif mode in ("workspace_external_alias", "workspace_optin", "workspace_extra"):
            request["permits"].append(permit)
    return request


def check_inventory(report, mode, expected):
    if report["dependencies"] != 2 or report["warnings"] or len(report["workspaces"]) != 1:
        raise RuntimeError(f"{mode}: incomplete inventory")
    owner = report["workspaces"][0]
    if (owner["root"], owner["manager"], owner["members"]) != (
        "project", "npm", [APP_FILE, LIB_FILE],
    ):
        raise RuntimeError(f"{mode}: incorrect workspace owner")
    affected = owner.get("shared_lock", {}).get("affected_groups", {})
    if affected != ({"weekly": [APP_FILE]} if APP in expected else {}):
        raise RuntimeError(f"{mode}: incorrect shared lock impact")
    if len(report["groups"]) != 1 or report["groups"][0]["checked_files"] != sorted(
        f"{workspace}/package.json" for workspace in expected
    ):
        raise RuntimeError(f"{mode}: wrong checked files")


def trial(command, server, mode):
    server.mode = mode
    server.reads = []
    request = request_for(mode)
    response = subprocess.run(
        command, input=json.dumps(request).encode(), env={}, capture_output=True, timeout=30,
    )
    count = 0 if mode in DENIED or mode == "policy_missing_clock" else 2 if mode in DUAL else 1
    if server.reads != [("/picocolors", True)] * count:
        raise RuntimeError(f"{mode}: unexpected route, authorization or read count")
    if mode in ERRORS:
        message = f"renovo: {ERRORS[mode]}\n".encode()
        if response.returncode == 0 or response.stdout or response.stderr != message:
            raise RuntimeError(f"{mode}: expected a specific redacted failure")
    else:
        if response.returncode != 0 or response.stderr:
            raise RuntimeError(f"{mode}: planning failed")
        report = json.loads(response.stdout)
        groups = report["groups"]
        if mode in POLICIES and (report["dependencies"] != 2 or report["warnings"]):
            raise RuntimeError(f"{mode}: incomplete inventory")
        if mode in ("all_deprecated", "policy_minimum"):
            if groups:
                raise RuntimeError(f"{mode}: unexpected candidate after filtering")
        else:
            jobs = [job for group in groups for job in group["jobs"]]
            expected = {"web", "api"} if mode == "dual" else {"web"}
            if mode.startswith("workspace_") or mode in POLICIES:
                if mode in DUAL:
                    expected.add(APP)
                check_inventory(report, mode, expected)
            if len(jobs) != count or {job["workspace"] for job in jobs} != expected:
                raise RuntimeError(f"{mode}: incorrect workspace partition")
            for job in jobs:
                if [update["next"] for update in job["updates"]] != ["1.1.1"]:
                    raise RuntimeError(f"{mode}: incorrect release selection")
                dep = job["updates"][0]["dep"]
                if job["manager"] != "npm" or dep != {
                    "name": "picocolors", "current": "1.0.0", "manager": "npm",
                    "datasource": "npm", "file": f'{job["workspace"]}/package.json',
                }:
                    raise RuntimeError(f"{mode}: incorrect registry identity or owner")
    print(f"PASS {mode} (anonymous reads = {count})", flush=True)


def runner_trial(command, server):
    """Model one extra runner descriptor inside the disposable namespace."""
    setup = """
import os, sys
fd = os.open('/dev/null', os.O_RDONLY)
os.set_inheritable(fd, True)
os.execv(sys.argv[1], sys.argv[1:])
"""
    runner = command[:-2] + [
        "--ro-bind", str(HERE / "public_plan_probe.py"), "/probe.py",
        "/usr/bin/python3", "-IB", "-c", setup,
    ]
    data = FIXTURE.read_bytes()
    server.mode = "normal"
    results = []
    for args, attempts in [(command, 1), (runner + command[-2:], 0),
                           (runner + ["/usr/bin/python3", "-IB", "/probe.py", "/renovo"], 1)]:
        server.reads = []
        result = subprocess.run(args, input=data, env={}, capture_output=True, timeout=45)
        if server.reads != [("/picocolors", True)] * attempts:
            raise RuntimeError("unexpected registry activity at the runner boundary")
        if attempts:
            if result.returncode or result.stderr or not result.stdout:
                raise RuntimeError("clean runner failed")
            results.append(result.stdout)
        elif (result.returncode != 1 or result.stdout
              or result.stderr != b"renovo: public lookup failed\n"):
            raise RuntimeError("inherited descriptor did not fail closed")
    if results[0] != results[1]:
        raise RuntimeError("runner changed public plan bytes")
    print("PASS runner boundary (anonymous reads = 1, 0, 1)", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="trusted Renovo executable")
    parser.add_argument("--runner-only", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    tls = runpy.run_path(str(HERE / "paired_tls.py"))
    with tempfile.TemporaryDirectory() as directory:
        cert = Path(directory) / "cert.pem"
        key = Path(directory) / "key.pem"
        adapter = Path(directory) / "adapter"
        subprocess.run([
            "/usr/bin/openssl", "req", "-newkey", "ec", "-pkeyopt",
            "ec_paramgen_curve:prime256v1", "-x509", "-nodes",
            "-keyout", str(key), "-out", str(cert), "-days", "1",
            "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
        ], env={}, check=True, capture_output=True, timeout=10)
        with http.server.HTTPServer(("127.0.0.1", 0), PublicRegistry) as server:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(cert, key)
            server.socket = context.wrap_socket(server.socket, server_side=True)
            adapter.write_text(ADAPTER.replace(":PORT/", f":{server.server_port}/"), encoding="utf-8")
            adapter.chmod(0o700)
            command = tls["namespace"](binary) + [
                "--ro-bind", str(cert), tls["CA_BUNDLE"],
                "--ro-bind", "/usr/bin/curl", "/fixture-curl",
                "--ro-bind", str(adapter), "/usr/bin/curl",
                "/renovo", "plan-public",
            ]
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                runner_trial(command, server)
                if args.runner_only:
                    return
                for mode in (
                    "normal", "dual", *ERRORS, "all_deprecated",
                    "workspace_direct", "workspace_alias", "workspace_external_alias",
                    "workspace_optin", *(name for name in POLICIES if name not in ERRORS),
                ):
                    trial(command, server, mode)
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    main()
