"""Compare independently built trusted CLI peers in both directions."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from wire import check_provider, exchange

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
SPECIAL = {
    "aws-machine-image": "ami-00000000000000001",
    "azure-bicep-resource": "2024-01-01",
    "github-digest": "abcdef0123456789abcdef0123456789abcdef01",
    "kubernetes-api": "apps/v1",
    "github-runners": "24.04",
}


def envelope(reply, identifier):
    require(set(reply) == {"schema", "id", "result"})
    require(type(reply["schema"]) is int and reply["schema"] == 1)
    require(type(reply["id"]) is int and reply["id"] == identifier)
    return reply["result"]


def handshake(reply, identifier):
    result = envelope(reply, identifier)
    require(set(result) == {"Ok"})
    body = result["Ok"]
    require(set(body) == {"op", "max_bytes", "operations"} and body["op"] == "describe")
    require(type(body["max_bytes"]) is int and body["max_bytes"] == 16 << 20)
    operations = body["operations"]
    require(isinstance(operations, list) and len(operations) == 4)
    require(set(operations) == {"describe", "extract", "edit", "releases"})


def release(reply, source, index):
    body = envelope(reply, index)["Ok"]
    require(isinstance(body["versions"], list))
    version, = body["versions"]
    require(isinstance(version, str) and version.removeprefix("v") == SPECIAL.get(source, "1.4.5"))
    require(reply == {"schema": 1, "id": index, "result": {"Ok": {
        "op": "releases", "versions": [version]}}})
    return version


def verify(left, right):
    def digest(binary):
        with binary.open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest()

    binaries = [left, right]
    before = list(map(digest, binaries))
    pages = load((FIXTURES / "registry-matrix.json").read_bytes())
    require(len(pages) >= 88)
    expected = None
    for client, peer in ((left, right), (right, left)):
        with tempfile.TemporaryDirectory() as scratch:
            def output(result):
                require(result.returncode == 0 and not result.stderr)
                return load(result.stdout)

            def request(identifier, lower, upper, payload):
                raw = json.dumps(dict(min_schema=lower, max_schema=upper,
                                      id=identifier, request=payload)).encode()
                return output(exchange(peer, scratch, raw))

            last = (1 << 64) - 1
            handshake(request(last, 0, 65535, {"op": "describe"}), last)
            unsupported = request(last - 1, 2, 65535, {"op": "describe"})
            require(envelope(unsupported, last - 1) == {"Err": "unsupported_schema"})
            for fixture, count in (("mixed", 2), ("provider-matrix", 123)):
                raw = (FIXTURES / (fixture + ".json")).read_bytes()
                observed = output(check_provider(client, peer, scratch, raw))
                require(all(type(value) is int for value in observed.values()))
                require(observed == dict(schema=1, manifests=count, groups=1, dependencies=count,
                                         custom_dependencies=0, edits=count))
            versions = {}
            for i, (source, page) in enumerate(sorted(pages.items()), 2):
                payload = dict(op="releases", datasource=source,
                               body=page if isinstance(page, str) else json.dumps(page))
                identifier = last - i
                reply = request(identifier, 1, 2, payload)
                versions[source] = release(reply, source, identifier)
            if expected is None:
                expected = versions
            else:
                require(versions == expected)
            require(not any(Path(scratch).iterdir()))
    require(before == list(map(digest, binaries)))
    return dict(schema=1, binary_sha256=before, directions=2, edits_per_direction=125,
                registry_pages_per_direction=len(pages))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("left", type=Path)
    parser.add_argument("right", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.left.resolve(strict=True), args.right.resolve(strict=True))))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Provider exchange failed\n")
