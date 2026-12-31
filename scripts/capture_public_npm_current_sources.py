"""Explicit read-only capture of twenty reviewed public npm exact versions.

This is a manual evidence capture, not a CI step. Never install, execute or
download package archives. Only the literal public registry version endpoints
below are eligible. Raw responses remain in the caller's private scratch
directory; the fixed source projection carries their exact digest.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.parse import quote, urlsplit

from compare import load, require

REGISTRY = "https://registry.npmjs.org/"
PAIRS = (
    ("@earendil-works/pi-coding-agent", "1.11.0"),
    ("@types/eslint", "7.2.11"),
    ("@types/estree", "0.0.47"),
    ("@types/node", "26.6.12"),
    ("@typescript-eslint/eslint-plugin", "4.25.0"),
    ("@typescript-eslint/experimental-utils", "4.25.0"),
    ("@typescript-eslint/parser", "4.25.0"),
    ("compare-versions", "3.6.0"),
    ("eslint", "7.27.0"),
    ("eslint-config-prettier", "8.3.0"),
    ("eslint-plugin-prettier", "3.4.0"),
    ("husky", "6.0.0"),
    ("lint-staged", "11.0.0"),
    ("oxfmt", "0.81.0"),
    ("oxlint", "1.96.0"),
    ("pnpm", "12.26.0"),
    ("prettier", "2.3.0"),
    ("tslib", "2.2.0"),
    ("typescript", "4.2.4"),
    ("typescript", "7.1.2"),
)
MAX_BODY = 2_000_000


def safe_text(value):
    if len(value) > 2048 or any(ord(c) < 32 or 127 <= ord(c) < 160 for c in value):
        return False
    # The original repository field can contain ordinary git@ SSH syntax
    # but never retain HTTP(S) userinfo, query credentials or fragments.
    normalized = value.removeprefix("git+")
    if "://" in normalized:
        try:
            parsed = urlsplit(normalized)
        except ValueError:
            return False
        if parsed.query or (parsed.fragment and not re.fullmatch(r'[A-Za-z0-9._-]{1,80}', parsed.fragment)):
            return False
        if parsed.username is not None and not (
                parsed.scheme == "ssh" and parsed.username == "git" and parsed.password is None):
            return False
    elif "@" in normalized and not normalized.startswith("git@"):
        return False
    return True


def safe_field(value):
    if isinstance(value, str):
        return safe_text(value)
    if value is None:
        return True
    if isinstance(value, list):
        return len(value) <= 8 and all(safe_field(row) for row in value)
    if isinstance(value, dict):
        return (set(value) <= {"url", "type", "directory"} and
                all(safe_field(row) for row in value.values()))
    return False


def collect(pair, output):
    name, version = pair
    require(re.fullmatch(r"(?:@[a-z0-9_.-]+/)?[a-z0-9_.-]+", name) is not None)
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) is not None)
    endpoint = REGISTRY + quote(name, safe="@") + "/" + version
    temporary = output / (hashlib.sha256(endpoint.encode()).hexdigest() + ".part")
    # The environment-supplied approved HTTPS proxy and public CA are
    # the only transport settings retained; no registry/user credentials,
    # curlrc, cookies, redirects or ambient authentication.
    env = {"PATH": "/usr/bin:/bin", "HOME": str(output), "NO_PROXY": ""}
    for key in ("HTTPS_PROXY", "SSL_CERT_FILE"):
        if key in os.environ:
            env[key] = os.environ[key]
    proc = subprocess.run(
        ["/usr/bin/curl", "-q", "--proto", "=https", "--proto-redir", "=https",
         "--max-redirs", "0", "--connect-timeout", "8", "--max-time", "25",
         "--max-filesize", str(MAX_BODY), "--silent", "--show-error",
         "--header", "Accept: application/json", "--output", str(temporary),
         "--write-out", "%{http_code}", endpoint],
        capture_output=True, env=env, timeout=30)
    observed_at = datetime.now(timezone.utc).isoformat(timespec="seconds")
    row = dict(name=name, version=version, endpoint=endpoint, observed_at=observed_at,
               http_status=int(proc.stdout) if proc.stdout.isdigit() else None)
    if proc.returncode or not temporary.is_file():
        temporary.unlink(missing_ok=True)
        return dict(row, status="transport_unavailable", curl_exit_code=proc.returncode)
    body = temporary.read_bytes()
    require(len(body) <= MAX_BODY)
    digest = hashlib.sha256(body).hexdigest()
    final = output / (digest + ".raw")
    temporary.replace(final)
    row.update(raw_sha256=digest, byte_count=len(body))
    if row["http_status"] == 404:
        return dict(row, status="not_found")
    if row["http_status"] != 200:
        return dict(row, status="http_unavailable")
    document = load(body)
    require(document.get("name") == name and document.get("version") == version)
    projection = {key: document[key] for key in ("repository", "homepage")
                  if key in document}
    if not all(safe_field(value) for value in projection.values()):
        return dict(row, status="source_fields_unusable", repository_present="repository" in document,
                    homepage_present="homepage" in document)
    return dict(row, status="observed", source_fields=projection)



def verify_projection(raw_directory, fixture):
    data = load(fixture.read_bytes())
    require(data["schema"] == 1 and [(r["name"], r["version"]) for r in data["rows"]] == list(PAIRS))
    for row in data["rows"]:
        if row["status"] == "transport_unavailable":
            continue
        digest = row["raw_sha256"]
        require(re.fullmatch(r"[a-f0-9]{64}", digest) is not None)
        raw = (raw_directory / (digest + ".raw")).read_bytes()
        require(len(raw) == row["byte_count"] <= MAX_BODY and hashlib.sha256(raw).hexdigest() == digest)
        if row["status"] == "observed":
            document = load(raw)
            require(document.get("name") == row["name"] and document.get("version") == row["version"])
            require({key: document[key] for key in ("repository", "homepage") if key in document}
                    == row["source_fields"])
    return len(data["rows"])

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw_directory", type=Path)
    parser.add_argument("projection", type=Path)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    if args.verify_only:
        print(json.dumps(dict(verified=verify_projection(args.raw_directory, args.projection))))
        return
    output = args.raw_directory.resolve()
    output.mkdir(parents=True, mode=0o700, exist_ok=True)
    require(not args.projection.exists())
    with ThreadPoolExecutor(max_workers=4) as pool:
        rows = list(pool.map(lambda pair: collect(pair, output), PAIRS))
    args.projection.write_text(json.dumps(dict(schema=1, rows=rows), indent=2, sort_keys=True) + "\n")
    print(json.dumps(dict(observed=sum(r["status"] == "observed" for r in rows),
                          total=len(rows), unavailable=sum(r["status"] != "observed" for r in rows))))


if __name__ == "__main__":
    main()
