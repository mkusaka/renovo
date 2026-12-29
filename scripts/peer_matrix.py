"""Compare independently built trusted CLI peers in both directions."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
SPECIAL = {
    "aws-machine-image": "ami-00000000000000001",
    "azure-bicep-resource": "2024-01-01",
    "github-digest": "abcdef0123456789abcdef0123456789abcdef01",
    "kubernetes-api": "apps/v1",
    "github-runners": "24.04",
}


def release(reply, source, index):
    body = reply["result"]["Ok"]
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
            def run(*args, data):
                result = subprocess.run(args, input=data, env={}, cwd=scratch, timeout=90,
                                        capture_output=True, check=True)
                require(not result.stderr)
                return load(result.stdout)
            for fixture, count in (("mixed", 2), ("provider-matrix", 123)):
                raw = (FIXTURES / (fixture + ".json")).read_bytes()
                observed = run(client, "check-provider", peer, data=raw)
                require(observed == dict(schema=1, manifests=count, groups=1, dependencies=count,
                                         custom_dependencies=0, edits=count))
            versions = {}
            for i, (source, page) in enumerate(sorted(pages.items()), 1):
                request = dict(op="releases", datasource=source,
                               body=page if isinstance(page, str) else json.dumps(page))
                raw = json.dumps(dict(min_schema=1, max_schema=2, id=i, request=request)).encode()
                versions[source] = release(run(peer, "provider", data=raw), source, i)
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
