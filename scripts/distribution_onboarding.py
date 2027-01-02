"""Positive offline onboarding walkthrough using an already reviewed local preview.

The existing preview verifier checks the actual archive, build and manifest
first. This comparator exercises only the documented normal CLI walkthrough
in an empty working directory outside the checkout. No installation, signing,
provider, worker, Git, credential, network or publication operation.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import tomllib

from compare import require
from verify_preview import MACHINES, build_prefixes, verify_stream

ROOT = Path(__file__).resolve().parents[1]
MIXED_SHA = '425a310b0cc3e5d9c941d63aea719250d6bb373cd6d65d6fe8c7f7a46ebab078'
NAMES = ('renovo', 'LICENSE', 'README.md', 'bom.cdx.json')
DEPS = [
    dict(current='2.0.0', datasource='rubygems', file='api/Gemfile', manager='bundler', name='sample'),
    dict(current='1.0.0', datasource='npm', file='web/package.json', manager='npm', name='example'),
]
TARGETS = ('2.1.0', '1.1.0')
PATCH = {'api/Gemfile': "gem 'sample', '2.1.0'\n",
         'web/package.json': '{"dependencies":{"example":"1.1.0"}}'}


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def file_digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def readback(binary, cwd, args, data=b''):
    result = subprocess.run([str(binary), *args], cwd=cwd, env={}, input=data,
                            capture_output=True, timeout=30)
    require(result.returncode == 0 and not result.stderr)
    return result.stdout


def check(binary, dist, approved, arch, scratch):
    require(Path.cwd().resolve() == ROOT)
    require(scratch.is_dir() and not scratch.is_relative_to(ROOT))
    snapshot_raw = (ROOT / 'fixtures/mixed.json').read_bytes()
    require(digest(snapshot_raw) == MIXED_SHA)
    snapshot = json.loads(snapshot_raw)
    version = tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']['version']
    expected_plan = dict(schema=1, dependencies=2, warnings=[], groups=[
        dict(name='weekly', checked_files=sorted(PATCH), jobs=[
            dict(manager=dep['manager'], workspace=dep['file'].split('/')[0],
                 updates=[dict(dep=dep, next=target)])
            for dep, target in zip(DEPS, TARGETS, strict=True)])])
    manifest = (dist / 'SHA256SUMS').read_bytes()
    archive_path = dist / 'renovo.tar.gz'
    with archive_path.open('rb') as archive, binary.open('rb') as original:
        receipt = verify_stream(archive, manifest, original, build_prefixes(), arch)
        require(receipt['archive_sha256'] == approved)
        archive.seek(0)
        with TemporaryDirectory(prefix='renovo-distribution-onboarding-', dir=scratch) as temp:
            import tarfile
            root = Path(temp)
            unpacked = root / 'unpacked'
            cwd = root / 'empty'
            unpacked.mkdir()
            cwd.mkdir()
            # Input bytes are already verified against the reviewed build and
            # all four expected documents. Copy only fixed ordinary names.
            with tarfile.open(fileobj=archive, mode='r:gz') as tar:
                for name in NAMES:
                    member = tar.next()
                    require(member is not None and member.name == name and member.isfile())
                    source = tar.extractfile(member)
                    require(source is not None)
                    with source, (unpacked / name).open('xb') as target:
                        shutil.copyfileobj(source, target, length=65536)
                    require((unpacked / name).stat().st_size == member.size)
                require(tar.next() is None)
            candidate = unpacked / 'renovo'
            candidate.chmod(0o700)
            require(file_digest(candidate) == receipt['binary_sha256'])
            require(file_digest(unpacked / 'bom.cdx.json') == receipt['sbom_sha256'])
            require((unpacked / 'README.md').read_bytes() == (ROOT / 'README.md').read_bytes())
            require((unpacked / 'LICENSE').read_bytes() == (ROOT / 'LICENSE').read_bytes())
            results = {}
            steps = [
                ('version', ['--version'], b'', f'renovo {version}\n'.encode()),
                ('help', ['--help'], b'', (ROOT / 'src/help.txt').read_bytes()),
                ('extract', ['extract'], snapshot_raw, DEPS),
                ('plan', ['plan'], snapshot_raw, expected_plan),
                ('patch', ['patch', 'weekly'], snapshot_raw, PATCH),
            ]
            fresh = dict(snapshot, files=PATCH)
            fresh_raw = json.dumps(fresh).encode()
            steps.extend([
                ('fresh_extract', ['extract'], fresh_raw,
                 [dict(dep, current=target) for dep, target in zip(DEPS, TARGETS, strict=True)]),
                ('fresh_plan', ['plan'], fresh_raw,
                 dict(schema=1, dependencies=2, warnings=[], groups=[])),
            ])
            for name, args, data, expected in steps:
                built = readback(binary, cwd, args, data)
                replay = readback(candidate, cwd, args, data)
                require(built == replay)
                require(replay == expected if isinstance(expected, bytes) else json.loads(replay) == expected)
                require(not tuple(cwd.iterdir()))
                results[name] = dict(bytes=len(replay), sha256=digest(replay))
    require(file_digest(archive_path) == approved and (dist / 'SHA256SUMS').read_bytes() == manifest)
    require(file_digest(binary) == receipt['binary_sha256'])
    return dict(schema=1, preview_receipt=receipt, fixture_sha256=MIXED_SHA,
                entries=list(NAMES), walkthrough=results, source_unchanged=True,
                outside_checkout=True, external_operations=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--dist', type=Path, required=True)
    parser.add_argument('--arch', choices=MACHINES, required=True)
    parser.add_argument('--approved-archive', required=True)
    parser.add_argument('--scratch', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(check(args.binary.resolve(), args.dist.resolve(), args.approved_archive,
                           args.arch, args.scratch.resolve()), sort_keys=True))


if __name__ == '__main__':
    main()
