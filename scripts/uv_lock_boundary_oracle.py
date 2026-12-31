#!/usr/bin/env python3
"""Check an actual stale uv lock and Renovo's ordinary-write boundary offline.

Use only a fixed inert metadata-only wheel fixture. No installation, source
build, registry/network access, project code import or worker invocation.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

from compare import load, require

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / 'tests/support/pip_hash_set.json'
FIXTURE_SHA = '050d946816a31a8d9d5122d05c052a2acae8bb9df5e52834a1d3ec8fa07f597a'
PACKAGE = 'renovo-example-leaf'
HOLD = b'renovo: solver companion artifact requires paired verification\n'
LAYOUT = b'renovo: unsupported project layout\n'
STAGE = b'renovo: remote state differs from approval\n'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def replay(uv, python, fixture, binary=None):
    raw = fixture.read_bytes()
    require(sha(raw) == FIXTURE_SHA)
    sample = load(raw)['request']['trusted'][0]
    require(sample['package'] == PACKAGE and len(sample['old']) == len(sample['new']) == 3)
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        home, mirror, project = (root / x for x in ('home', 'mirror', 'project'))
        for path in (home, mirror, project):
            path.mkdir()
        for record in [*sample['old'], *sample['new']]:
            data = base64.b64decode(record['data_base64'], validate=True)
            name = record['filename']
            require(name == Path(name).name and sha(data) == record['sha256'] and record['yanked'] is False)
            (mirror / name).write_bytes(data)
        env = {'HOME': str(home), 'PATH': os.environ['PATH'], 'UV_NO_PYTHON_DOWNLOADS': '1', 'UV_OFFLINE': '1',
               'UV_NO_CONFIG': '1', 'UV_CACHE_DIR': str(root / 'cache'), 'GIT_CONFIG_NOSYSTEM': '1',
               'GIT_CONFIG_GLOBAL': os.devnull, 'GIT_TERMINAL_PROMPT': '0'}
        version = subprocess.run([uv, '--version'], cwd=project, env=env, capture_output=True, check=True,
                                 timeout=10).stdout.decode().split()[1]
        require(version == '0.13.15')
        manifest, lock = project / 'pyproject.toml', project / 'uv.lock'

        def write(value):
            source = ('[project]\nname = "fixture-root"\nversion = "0.1.0"\nrequires-python = ">=3.12,<3.13"\n'
                      f'dependencies = ["{PACKAGE}=={value}"]\n[tool.uv]\npackage = false\n')
            manifest.write_text(source)
            return source

        def run(*args):
            return subprocess.run([uv, 'lock', '--offline', '--no-index', '--find-links', str(mirror),
                      '--no-build', '--no-managed-python', '--no-python-downloads', '--python', python,
                      '--no-cache', *args], cwd=project, env=env, capture_output=True, check=False, timeout=30)

        def locked(value):
            raw_lock = lock.read_bytes()
            packages = tomllib.loads(raw_lock.decode())['package']
            require(len(packages) == 2)
            selected, = [row for row in packages if row['name'] == PACKAGE]
            require(selected['version'] == value and len(selected['wheels']) == 3)
            return raw_lock, sum('hash' in wheel for wheel in selected['wheels'])

        def git(*args):
            result = subprocess.run(['git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                          '-c', 'commit.gpgSign=false', *args], cwd=project, env=env,
                          capture_output=True, check=True, timeout=10)
            return result.stdout.decode().strip()

        def cli(args, request=None, *, expected=None):
            result = subprocess.run([binary, *args], cwd=project, env={'PATH': env['PATH']},
                            input=json.dumps(request).encode() if request is not None else b'',
                            capture_output=True, check=False, timeout=30)
            if expected:
                require(result.returncode == 1 and result.stderr == expected and not result.stdout)
                return None
            require(result.returncode == 0 and not result.stderr)
            return load(result.stdout)

        source = write('1.0.0')
        require(run().returncode == 0)
        before, old_hashes = locked('1.0.0')
        require(run('--locked').returncode == 0 and lock.read_bytes() == before)
        metrics = dict(uv_version=version, old_wheels=3, new_wheels=3, locked_repeats=2,
                       stale_locked_hold=1, install_invocations=0, build_invocations=0,
                       external_registry_requests=0)
        if binary:
            git('init', '-q', '-b', 'main')
            git('add', 'pyproject.toml', 'uv.lock')
            git('commit', '-qm', 'fixed old lock')
            base = git('rev-parse', 'HEAD')
            request = dict(files={'pyproject.toml': source, 'uv.lock': before.decode()},
                           config='{groupName:"weekly"}', releases={'pypi:' + PACKAGE: ['1.1.0']})
            plan = cli(['plan'], request)
            require(len(plan['groups']) == 1)
            cli(['patch', 'weekly'], request, expected=HOLD)
            cli(['branch', 'weekly', base], dict(request, files={'pyproject.toml': source}), expected=LAYOUT)
            metrics.update(native_plan=1, native_patch_hold=1, native_hidden_branch_hold=1)
        write('1.1.0')
        stale = run('--locked')
        require(stale.returncode != 0 and b'Requirements' in stale.stderr and lock.read_bytes() == before)
        if binary:
            git('add', 'pyproject.toml')
            tree = git('write-tree')
            candidate = git('commit-tree', tree, '-p', base, '-m', 'stale manifest fixture')
            git('update-ref', f'refs/heads/renovo/{base}/{tree}', candidate)
            cli(['stage-check', base, tree, candidate], expected=STAGE)
            cli(['withdraw-local', base, tree, candidate])
            cli(['restore-local', base, tree, candidate], expected=LAYOUT)
            require(git('rev-parse', f'refs/renovo/recovery/{base}/{tree}') == candidate)
            require(git('rev-parse', 'HEAD') == base)
            metrics.update(native_stage_hold=1, native_withdraw=1, native_restore_hold=1)
        require(run().returncode == 0)
        after, new_hashes = locked('1.1.0')
        require(after != before and run('--locked').returncode == 0 and lock.read_bytes() == after)
        require(not (project / '.venv').exists())
        # The local find-links lock may omit file hashes. This is explicitly
        # not evidence of public registries, hash identity or full uv solving.
        metrics['local_wheel_hash_fields'] = old_hashes + new_hashes
        return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--uv', required=True, type=Path)
    parser.add_argument('--python', required=True, type=Path)
    parser.add_argument('--wheel-fixture', type=Path, default=FIXTURE)
    parser.add_argument('--binary', type=Path)
    args = parser.parse_args()
    try:
        python = args.python.absolute()
        require(python.is_file())
        # Keep an explicitly supplied venv interpreter path, rather than
        # resolving away its symlink to the environment's base Python.
        print(json.dumps(replay(args.uv.resolve(strict=True), python, args.wheel_fixture,
                                args.binary.resolve(strict=True) if args.binary else None)))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        sys.exit('offline uv lock boundary comparison failed')


if __name__ == '__main__':
    main()
