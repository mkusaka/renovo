#!/usr/bin/env python3
"""Independent pinned extraction and optional offline pip hash/tag comparison.

Only inert synthetic metadata-only wheels are generated. No external index,
installer, build/import, package scripts, hashin or dependency resolution.
"""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from compare import REVISION, load, require
from groups_oracle import verify

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / "tests/support/pip_hash_set.json"
CAPTURE = HERE / "pip_hash_set_reference.json"
FILE = "requirements.txt"
NAME = "Renovo.Example__Leaf"
PACKAGE = "renovo-example-leaf"
UNCHANGED = "Unchanged.Sample"
OTHER = "unchanged-sample"
TAGS = ("cp312-cp312-manylinux_2_17_x86_64", "cp312-cp312-win_amd64", "py3-none-any")
BASE = "a" * 40
BAD = b"renovo: invalid or unsupported hashed requirements artifact set\n"
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/pip_requirements/extract.ts';
const rows = JSON.parse(readFileSync(0,'utf8')).map(source =>
  extractPackageFile(source).deps.map(dep => ({
    name:dep.depName, package:dep.packageName, datasource:dep.datasource,
    constraint:dep.currentValue, version:dep.currentVersion, skip:dep.skipReason
  })));
console.log(JSON.stringify({rows}));
"""


def sha(data):
    return hashlib.sha256(data).hexdigest()


def wheel(package, display, version, tag):
    stem = package.replace('-', '_') + '-' + version
    info = stem + '.dist-info/'
    files = {
        info + 'METADATA': f'Metadata-Version: 2.1\nName: {display}\nVersion: {version}\n'.encode(),
        info + 'WHEEL': (f'Wheel-Version: 1.0\nGenerator: inert-renovo-fixture\n'
                        f'Root-Is-Purelib: {str(tag == "py3-none-any").lower()}\nTag: {tag}\n').encode(),
    }
    records = []
    for path, body in sorted(files.items()):
        digest = base64.urlsafe_b64encode(hashlib.sha256(body).digest()).rstrip(b'=').decode()
        records.append(f'{path},sha256={digest},{len(body)}\n')
    files[info + 'RECORD'] = (''.join(records) + info + 'RECORD,,\n').encode()
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, 'w', compression=zipfile.ZIP_STORED) as archive:
        for path, body in sorted(files.items()):
            member = zipfile.ZipInfo(path, date_time=(1980, 1, 1, 0, 0, 0))
            member.create_system = 3
            member.external_attr = 0o100644 << 16
            archive.writestr(member, body)
    data = buffer.getvalue()
    return dict(filename=f'{stem}-{tag}.whl', sha256=sha(data), yanked=False,
                data_base64=base64.b64encode(data).decode())


def pin(display, version, rows):
    return display + '==' + version + ' \\\n' + ''.join(
        '    --hash=sha256:' + row['sha256'] + (' \\\n' if i + 1 < len(rows) else '\n')
        for i, row in enumerate(rows))


def fixture():
    old = [wheel(PACKAGE, NAME, '1.0.0', tag) for tag in TAGS]
    new = [wheel(PACKAGE, NAME, '1.1.0', tag) for tag in TAGS]
    unchanged = wheel(OTHER, UNCHANGED, '2.0.0', 'py3-none-any')
    prefix = '# Inert multi-platform fixture\n--require-hashes\n\n'
    suffix = '\n# Keep this pin and comment byte-identical.\n' + pin(UNCHANGED, '2.0.0', [unchanged])
    before = prefix + pin(NAME, '1.0.0', old) + suffix
    after = prefix + pin(NAME, '1.1.0', new) + suffix
    group = dict(name='weekly', updates=[dict(dep=dict(manager='pip_requirements', datasource='pypi',
                 name=PACKAGE, current='1.0.0', file=FILE), next='1.1.0')])
    request = dict(schema=1, revision=BASE, group=group, files={FILE: before},
                   source_sha256=sha(before.encode()), replacement_sha256=sha(after.encode()),
                   trusted=[dict(package=PACKAGE, old=old, new=new)])
    return dict(request=request, expected={FILE: after}, unchanged=unchanged)


def check_wheel(record, package, display, version, tag):
    data = base64.b64decode(record['data_base64'], validate=True)
    stem = package.replace('-', '_') + '-' + version
    info = stem + '.dist-info/'
    require(record['filename'] == f'{stem}-{tag}.whl' and record['yanked'] is False
            and sha(data) == record['sha256'])
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        require(set(archive.namelist()) == {info + x for x in ('METADATA', 'WHEEL', 'RECORD')})
        require(archive.read(info + 'METADATA') == f'Metadata-Version: 2.1\nName: {display}\nVersion: {version}\n'.encode())
        require(f'Tag: {tag}\n'.encode() in archive.read(info + 'WHEEL'))
        for row in archive.read(info + 'RECORD').decode().splitlines():
            path, digest, size = row.split(',')
            if path != info + 'RECORD':
                body = archive.read(path)
                require(size == str(len(body)))
                require(digest == 'sha256=' + base64.urlsafe_b64encode(hashlib.sha256(body).digest()).rstrip(b'=').decode())
            else:
                require(digest == size == '')
    return data


def static():
    sample = fixture()
    require(load(FIXTURE.read_bytes()) == sample)
    for side, version in (('old', '1.0.0'), ('new', '1.1.0')):
        for tag, row in zip(TAGS, sample['request']['trusted'][0][side], strict=True):
            check_wheel(row, PACKAGE, NAME, version, tag)
    check_wheel(sample['unchanged'], OTHER, UNCHANGED, '2.0.0', 'py3-none-any')
    return sample


def capture(root, sample):
    verify(root)
    texts = [sample['request']['files'][FILE], sample['expected'][FILE]]
    result = subprocess.run(
        ['node', '--permission', '--allow-fs-read=.', '--input-type=module', '-e', PROBE],
        input=json.dumps(texts).encode(), cwd=root, check=True, capture_output=True, timeout=90,
        env={'PATH': os.environ['PATH'], 'RENOVATE_X_IGNORE_RE2': 'true', 'LOG_LEVEL': 'fatal'})
    ref = load(result.stdout)
    ref.update(revision=REVISION, fixture_sha256=sha(FIXTURE.read_bytes()))
    return ref


def native(binary, sample, ref):
    req = sample['request']
    releases = {'pypi:' + PACKAGE: ['1.1.0'], 'pypi:' + OTHER: ['2.0.0']}
    with tempfile.TemporaryDirectory() as scratch:
        def run(args, data, *, rejected=False):
            result = subprocess.run([binary, *args], env={}, cwd=scratch, input=json.dumps(data).encode(),
                                    capture_output=True, check=False, timeout=20)
            if rejected:
                require(result.returncode == 1 and result.stderr == BAD and not result.stdout)
                return None
            require(result.returncode == 0 and not result.stderr)
            return load(result.stdout)
        for i, files in enumerate((req['files'], sample['expected'])):
            inspect = run(['inspect-pip-hash-set'], dict(schema=1, files=files,
                          config='{"groupName":"weekly"}', releases=releases))
            require(inspect['hashes'] == 4 and inspect['source_sha256'] == sha(files[FILE].encode()))
            require(inspect['groups'] == ([req['group']] if i == 0 else []))
            require(len(inspect['declarations']) == len(ref['rows'][i]) == 2)
            for n, (dep, decl, upstream) in enumerate(zip(inspect['dependencies'], inspect['declarations'], ref['rows'][i], strict=True)):
                require(decl == dict(name=upstream['name'], package=upstream['package'],
                                     version=upstream['version'], hashes=3 if n == 0 else 1))
                require(dep == dict(manager='pip_requirements', datasource=upstream['datasource'],
                                    file=FILE, name=upstream['package'], current=upstream['version']))
                require(upstream['constraint'] == '==' + upstream['version'])
        require(run(['verify-pip-hash-set', 'weekly', BASE], req) == sample['expected'])
        bad = json.loads(json.dumps(req))
        bad['trusted'][0]['new'][0]['sha256'] = 'f' * 64
        run(['verify-pip-hash-set', 'weekly', BASE], bad, rejected=True)
        require(not list(Path(scratch).iterdir()))
    return dict(native_declarations=4, native_exact=1, native_stale_hold=1, native_empty_replan=1)


def python_executable(path):
    # A venv commonly symlinks its interpreter to the base installation.
    # Preserve the lexical executable path so Python still finds pyvenv.cfg.
    absolute = path.absolute()
    require(absolute.is_file())
    return absolute


def pip_reference(python, sample):
    # Disposable wheel metadata only. No wheel contains executable files.
    executable = str(python_executable(python))
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        home = root / 'home'
        home.mkdir()
        env = {'HOME': str(home), 'PATH': os.environ['PATH'], 'PIP_CONFIG_FILE': os.devnull,
               'PYTHONNOUSERSITE': '1', 'PYTHONDONTWRITEBYTECODE': '1'}
        pip = [executable, '-I', '-m', 'pip', '--isolated', '--disable-pip-version-check', '--no-cache-dir']
        version = subprocess.run([*pip, '--version'], env=env, cwd=root, check=True,
                                 capture_output=True, timeout=10).stdout.decode().split()[1]
        require(version == '26.3')
        req = sample['request']
        count = 0
        for side, version_dir, files in (('old', 'old', req['files']), ('new', 'new', sample['expected'])):
            area = root / version_dir
            area.mkdir()
            mirror = area / 'mirror'
            mirror.mkdir()
            records = req['trusted'][0][side]
            for row in [*records, sample['unchanged']]:
                (mirror / row['filename']).write_bytes(base64.b64decode(row['data_base64'], validate=True))
            requirements = area / FILE
            requirements.write_text(files[FILE])
            for index, platform in enumerate(('manylinux_2_17_x86_64', 'win_amd64', 'macosx_14_0_arm64')):
                dest = area / ('download-' + str(index))
                args = [*pip, 'download', '--no-index', '--find-links', str(mirror), '--no-deps',
                        '--require-hashes', '--only-binary=:all:', '--implementation', 'cp',
                        '--python-version', '3.12', '--abi', 'cp312', '--platform', platform,
                        '--dest', str(dest), '-r', str(requirements)]
                result = subprocess.run(args, env=env, cwd=area, capture_output=True, check=False, timeout=30)
                require(result.returncode == 0)
                expected = {row['filename']: row['sha256'] for row in (records[index], sample['unchanged'])}
                require({file.name: sha(file.read_bytes()) for file in dest.iterdir()} == expected)
                count += 1
            # Restrict negative to one compatible local target, so pip cannot
            # choose another platform or universal artifact as fallback.
            deny = area / 'deny'
            deny.mkdir()
            selected = records[0]
            for row in (selected, sample['unchanged']):
                (deny / row['filename']).write_bytes(base64.b64decode(row['data_base64'], validate=True))
            requirements.write_text(files[FILE].replace(selected['sha256'], 'f' * 64))
            failed = subprocess.run([*pip, 'download', '--no-index', '--find-links', str(deny), '--no-deps',
                        '--require-hashes', '--only-binary=:all:', '--implementation', 'cp',
                        '--python-version', '3.12', '--abi', 'cp312', '--platform', 'manylinux_2_17_x86_64',
                        '--dest', str(area / 'bad'), '-r', str(requirements)], env=env, cwd=area,
                        capture_output=True, check=False, timeout=30)
            require(failed.returncode != 0 and b'hashes' in failed.stderr.lower())
        return dict(pip_version=version, pip_offline_downloads=count, pip_hash_rejections=2,
                    install_invocations=0, worker_invocations=0, external_index_requests=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path)
    parser.add_argument('--root', type=Path, help='prepared pinned Renovate source checkout')
    parser.add_argument('--pip-python', type=Path, help='trusted Python executable with pip 26.3')
    args = parser.parse_args()
    try:
        sample = static()
        ref = load(CAPTURE.read_bytes())
        require(ref['revision'] == REVISION and ref['fixture_sha256'] == sha(FIXTURE.read_bytes()))
        if args.root:
            require(capture(args.root, sample) == ref)
        report = dict(inert_wheels=7, pinned_source_checked=bool(args.root))
        if args.binary:
            report.update(native(args.binary.resolve(strict=True), sample, ref))
        if args.pip_python:
            report.update(pip_reference(args.pip_python, sample))
        print(json.dumps(report))
    except (OSError, ValueError, TypeError, KeyError, zipfile.BadZipFile, subprocess.SubprocessError):
        sys.exit('hashed requirements artifact-set comparison failed')


if __name__ == '__main__':
    main()
