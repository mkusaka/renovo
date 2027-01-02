"""Normal install, upgrade and rollback of two verified local Linux previews.

Uses a private, disposable executable path only. Both previews are matched
against their exact reviewed source blobs, native build and prior package
receipt, then the documented fixed positive onboarding walkthrough runs at
each ordinary state. No actual installation, environment PATH, activation,
provider, network, worker, permissions, signing or publication operation.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import tomllib

from compare import require
from distribution_onboarding import (
    ROOT, MIXED_SHA, NAMES, DEPS, TARGETS, PATCH, digest, file_digest, readback,
)
from verify_preview import MACHINES, build_prefixes, verify_stream


def git_bytes(revision, name):
    result = subprocess.run(
        ['git', 'show', f'{revision}:{name}'],
        cwd=ROOT, env={'PATH': os.environ['PATH']}, capture_output=True, timeout=30,
    )
    require(result.returncode == 0 and not result.stderr)
    return result.stdout


def exact_revision(revision):
    require(re.fullmatch(r'[0-9a-f]{64}', revision))
    result = subprocess.run(['git', 'rev-parse', f'{revision}^{{commit}}'],
                            cwd=ROOT, env={'PATH': os.environ['PATH']},
                            capture_output=True, timeout=30)
    require(result.returncode == 0 and not result.stderr
            and result.stdout == revision.encode() + b'\n')


def prepare(revision, binary, dist, receipt_path, approved_archive, approved_binary,
            expected_arch, unpacked):
    exact_revision(revision)
    docs = tuple(git_bytes(revision, name) for name in ('LICENSE', 'README.md', 'Cargo.lock'))
    snapshot_raw = git_bytes(revision, 'fixtures/mixed.json')
    require(digest(snapshot_raw) == MIXED_SHA)
    require(re.fullmatch(r"[0-9a-f]{64}", approved_archive))
    require(re.fullmatch(r"[0-9a-f]{64}", approved_binary))
    help_raw = git_bytes(revision, 'src/help.txt')
    version = tomllib.loads(git_bytes(revision, 'Cargo.toml').decode())['package']['version']
    receipt_raw = receipt_path.read_bytes()
    expected = json.loads(receipt_raw)
    manifest = dist / 'SHA256SUMS'
    manifest_raw = manifest.read_bytes()
    archive_path = dist / 'renovo.tar.gz'
    unpacked.mkdir()
    with binary.open('rb') as original, archive_path.open('rb') as archive:
        actual = verify_stream(archive, manifest_raw, original, build_prefixes(),
                               expected_arch, source_documents=docs)
        require(actual == expected)
        require(actual["archive_sha256"] == approved_archive
                and actual["binary_sha256"] == approved_binary)
        archive.seek(0)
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
    require(file_digest(unpacked / 'renovo') == actual['binary_sha256'])
    require(file_digest(unpacked / 'bom.cdx.json') == actual['sbom_sha256'])
    require((unpacked / 'LICENSE').read_bytes() == docs[0])
    require((unpacked / 'README.md').read_bytes() == docs[1])
    return dict(revision=revision, binary=binary, candidate=unpacked / 'renovo',
                receipt=actual, receipt_path=receipt_path, receipt_raw=receipt_raw,
                manifest=manifest, manifest_raw=manifest_raw, archive=archive_path,
                version=version, help=help_raw, snapshot_raw=snapshot_raw)


def check_immutable(source):
    receipt = source['receipt']
    require(file_digest(source['binary']) == receipt['binary_sha256'])
    require(file_digest(source['candidate']) == receipt['binary_sha256'])
    require(file_digest(source['archive']) == receipt['archive_sha256'])
    require(source['manifest'].read_bytes() == source['manifest_raw'])
    require(source['receipt_path'].read_bytes() == source['receipt_raw'])


def walkthrough(source, installed, cwd):
    expected_plan = dict(schema=1, dependencies=2, warnings=[], groups=[
        dict(name='weekly', checked_files=sorted(PATCH), jobs=[
            dict(manager=dep['manager'], workspace=dep['file'].split('/')[0],
                 updates=[dict(dep=dep, next=target)])
            for dep, target in zip(DEPS, TARGETS, strict=True)])])
    snapshot_raw = source['snapshot_raw']
    fresh_raw = json.dumps(dict(json.loads(snapshot_raw), files=PATCH)).encode()
    steps = [
        ('version', ['--version'], b'', f"renovo {source['version']}\n".encode()),
        ('help', ['--help'], b'', source['help']),
        ('extract', ['extract'], snapshot_raw, DEPS),
        ('plan', ['plan'], snapshot_raw, expected_plan),
        ('patch', ['patch', 'weekly'], snapshot_raw, PATCH),
        ('fresh_extract', ['extract'], fresh_raw,
         [dict(dep, current=target) for dep, target in zip(DEPS, TARGETS, strict=True)]),
        ('fresh_plan', ['plan'], fresh_raw, dict(schema=1, dependencies=2, groups=[], warnings=[])),
    ]
    out = {}
    for name, args, data, expected in steps:
        raw = readback(installed, cwd, args, data)
        require(raw == readback(source['binary'], cwd, args, data))
        require(raw == expected if isinstance(expected, bytes) else json.loads(raw) == expected)
        require(not tuple(cwd.iterdir()))
        out[name] = dict(bytes=len(raw), sha256=digest(raw))
    return out


def install(source, installed):
    # Only a private temporary regular file and its same-directory destination.
    pending = installed.with_name('renovo.next')
    with source['candidate'].open('rb') as original, pending.open('xb') as target:
        shutil.copyfileobj(original, target, length=65536)
    pending.chmod(0o700)
    expected = source['receipt']['binary_sha256']
    require(file_digest(pending) == expected)
    os.replace(pending, installed)
    require(file_digest(installed) == expected)
    require(tuple(installed.parent.iterdir()) == (installed,))


def check(old_args, new_args, arch, scratch):
    require(Path.cwd().resolve() == ROOT)
    require(scratch.is_dir() and not scratch.is_relative_to(ROOT))
    with TemporaryDirectory(prefix='renovo-distribution-switch-', dir=scratch) as temp:
        base = Path(temp)
        old = prepare(*old_args, arch, base / 'old-package')
        new = prepare(*new_args, arch, base / 'new-package')
        require(old['revision'] != new['revision'])
        require(old['receipt']['binary_sha256'] != new['receipt']['binary_sha256'])
        require(old['receipt']['archive_sha256'] != new['receipt']['archive_sha256'])
        executable_dir = base / 'bin'
        cwd = base / 'empty'
        executable_dir.mkdir()
        cwd.mkdir()
        installed = executable_dir / 'renovo'
        states = {}
        for label, source in [('install', old), ('upgrade', new), ('rollback', old)]:
            install(source, installed)
            states[label] = dict(revision=source['revision'],
                                 binary_sha256=file_digest(installed),
                                 walkthrough=walkthrough(source, installed, cwd))
            check_immutable(old)
            check_immutable(new)
        require(states['install'] == states['rollback'])
        with old['binary'].open('rb') as a, installed.open('rb') as b:
            while chunk := a.read(65536):
                require(chunk == b.read(len(chunk)))
            require(not b.read(1))
    return dict(schema=1, old=old['receipt'], new=new['receipt'], states=states,
                fixture_sha256=MIXED_SHA, normal_steps=21,
                rollback_exact=True, archives_unchanged=True,
                outside_checkout=True, external_operations=0)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for prefix in ('old', 'new'):
        p.add_argument(f'--{prefix}-revision', required=True)
        p.add_argument(f'--{prefix}-approved-archive', required=True)
        p.add_argument(f'--{prefix}-approved-binary', required=True)
        for name in ('binary', 'dist', 'receipt'):
            p.add_argument(f'--{prefix}-{name}', type=Path, required=True)
    p.add_argument('--arch', choices=MACHINES, required=True)
    p.add_argument('--scratch', type=Path, required=True)
    args = p.parse_args()
    def selected(prefix):
        return (getattr(args, prefix + '_revision'),
                *(getattr(args, prefix + '_' + name).resolve()
                  for name in ('binary', 'dist', 'receipt')),
                getattr(args, prefix + '_approved_archive'),
                getattr(args, prefix + '_approved_binary'))
    result = check(selected('old'), selected('new'), args.arch, args.scratch.resolve())
    print(json.dumps(result, sort_keys=True))


if __name__ == '__main__':
    main()
