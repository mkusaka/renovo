"""Replay a pinned four-platform formula change offline without invoking Ruby.

This checks only historical manifest bytes. Archive provenance is outside
this replay. The regular CLI must not offer an unverified formula edit.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

from compare import require
from public_corpus import read_files

# mkusaka/homebrew-tap, parent followed by the single-formula revision.
SNAPSHOTS = (
    ("gtok-before", "0c34dc5a4eb2df359cc3edb147612edffe74cd8f",
     "c18de4ac1abc020224e6cbc53c3455b449b6b227db933ed977a4a4b12cd5ada8", "0.0.4"),
    ("gtok-after", "ee9ebaa4a5c180edf2201ddbce1a3f421bcdeffb",
     "7d49fd893b503cc064fbe3d8da9b9820ddd5e0d286ea0150977bf14d525eaa22", "0.0.5"),
)
FORMULA = "Formula/gtok.rb"
TARGETS = ("darwin_arm64", "darwin_amd64", "linux_arm64", "linux_amd64")
VERSION = re.compile(r'^  version "([0-9]+\.[0-9]+\.[0-9]+)"$', re.M)
PAIR = re.compile(r'^      url "([^"\n]+)"\n      sha256 "([a-f0-9]{64})"$', re.M)


def spans(source, expected):
    version, = VERSION.finditer(source)
    require(version[1] == expected)
    result = [version.span(1)]
    pairs = list(PAIR.finditer(source))
    require(len(re.findall(r"^ *(?:url|sha256|version) ", source, re.M)) == 9)
    require(len({match[2] for match in pairs}) == len(TARGETS))
    for target, match in zip(TARGETS, pairs, strict=True):
        require(match[1] == f"https://github.com/mkusaka/gtok/releases/download/v{expected}/"
                            f"gtok_{expected}_{target}.tar.gz")
        result.extend((match.span(1), match.span(2)))
    return result


def compare(before, after):
    old = spans(before, SNAPSHOTS[0][3])
    new = spans(after, SNAPSHOTS[1][3])
    edited = before
    for (a, b), (x, y) in zip(reversed(old), reversed(new), strict=True):
        require(before[a:b] != after[x:y])
        edited = edited[:a] + after[x:y] + edited[b:]
    require(edited == after)
    return len(old)


def check_cli(binary, source):
    payload = json.dumps(dict(files={FORMULA: source}, config="{}",
                              releases={"github-releases:mkusaka/gtok": ["0.0.5", "0.0.6"]})).encode()

    def run(command):
        proc = subprocess.run([binary, command], input=payload, capture_output=True, check=True,
                              env={}, timeout=15)
        return json.loads(proc.stdout)

    require(run("extract") == [])
    plan = run("plan")
    require(plan["dependencies"] == 0 and plan["groups"] == [] and plan["warnings"] == [])


def replay(root, binary):
    texts = []
    for folder, _, digest, _ in SNAPSHOTS:
        project = root / folder
        path = project / FORMULA
        require(not any(p.is_symlink() for p in (project, path.parent, path)) and path.is_file())
        texts.append(read_files(project, {FORMULA: digest})[FORMULA])
    count = compare(*texts)
    for source in texts:
        check_cli(binary, source)
    return dict(revisions=len(texts), platforms=len(TARGETS), changed_fields=count,
                automatic_updates=0, archives_verified=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError):
        sys.exit("Historical formula verification failed")
