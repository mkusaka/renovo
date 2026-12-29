"""Compare the unpacked CLI with reviewed, architecture-independent observations."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from compare import require, unique

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
BASELINE = FIXTURES / "preview-behavior.json"


def cases():
    for name in ["mixed.json", "provider-matrix.json"]:
        yield "plan", FIXTURES / name
    for path in sorted((FIXTURES / "oracle").glob("*.snapshot.json")):
        yield "plan", path
    for path in sorted(FIXTURES.glob("*-replay.json")):
        yield "scm", path


def digest(data):
    return hashlib.sha256(data).hexdigest()


def observe(binary):
    results = {}
    for command, path in cases():
        key = path.relative_to(FIXTURES).as_posix()
        raw = path.read_bytes()
        proc = subprocess.run([binary, command], input=raw, env={}, capture_output=True,
                              timeout=30, check=True)
        require(not proc.stderr)
        output = json.loads(proc.stdout, object_pairs_hook=unique)
        if command == "scm":
            decision, = output
            require(decision["action"] == "unchanged" and decision["number"] > 0)
        else:
            require(output["dependencies"] > 0 and output["groups"] and not output["warnings"])
        # Ordering of arrays, including update groups and jobs, stays significant.
        normalized = json.dumps(output, sort_keys=True, separators=(",", ":"), allow_nan=False)
        results[key] = dict(command=command, input=digest(raw), output=digest(normalized.encode()))
    require(len(results) >= 21)
    return results


def verify(binary):
    expected = json.loads(BASELINE.read_bytes(), object_pairs_hook=unique)
    actual = observe(binary)
    if actual != expected:
        raise ValueError("candidate changed")
    return dict(cases=len(actual), baseline=digest(BASELINE.read_bytes()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.binary.resolve())))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Preview behavior check failed\n")
