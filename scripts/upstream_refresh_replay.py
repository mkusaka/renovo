"""Offline checkpoint of actual public upstream inventory, routing and pin revert.

No upstream source or commands are executed; the candidate is not accepted.
The disposable Git repository contains only the inventory generator and report.
"""
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

import upstream
from compare import require
from conformance_routes import ROOT

CANDIDATE = '7415feefa29e4967ae73567ed702203db69d6aaf'
FIXTURES = ROOT / 'fixtures/upstream-refresh'
PROJECTIONS = (
    ('pinned-tree.json.gz', upstream.REVISION, 4865, 507547, '2f3f3172de47b0581c15ae46f5e79d31af14dbcf81fb01cae5991cb733f90ab5'),
    ('candidate-tree.json.gz', CANDIDATE, 4869, 507945, '1581fc3c96501d54d135e24d7d4061afb41b2f985481c0bc1f250dd223c01053'),
)
EXPECTED_CHANGES = (
    'modified datasource/helm', 'modified datasource/python-version',
    'modified datasource/terraform-provider', 'modified lib/config',
    'modified lib/modules', 'modified manager/nuget',
    'modified platform/bitbucket', 'modified platform/bitbucket-server',
    'modified platform/gerrit', 'modified platform/gitlab',
    'modified package.json', 'modified pnpm-lock.yaml', 'modified pnpm-workspace.yaml',
)


def materialize(directory, fixtures=FIXTURES):
    paths = []
    for name, revision, count, length, digest in PROJECTIONS:
        with gzip.open(fixtures / name, 'rb') as source:
            raw = source.read(length + 1)
        require(len(raw) == length and hashlib.sha256(raw).hexdigest() == digest)
        path = directory / name.removesuffix('.gz')
        path.write_bytes(raw)
        require(len(upstream.tree(revision, path)) == count)
        paths.append(path)
    return paths


def run_python(script, *args, cwd=ROOT, status=0):
    result = subprocess.run([sys.executable, '-B', str(script), *map(str, args)], cwd=cwd, env={}, capture_output=True, timeout=30)
    require(result.returncode == status and not result.stderr)
    return result.stdout


def git_revert(directory, reviewed, candidate):
    git = shutil.which('git')
    require(git is not None)
    path = directory / 'disposable'
    path.mkdir()
    (path / 'scripts').mkdir()
    (path / 'docs').mkdir()
    script = path / 'scripts/upstream.py'
    report = path / 'docs/upstream.md'
    original_script = (ROOT / 'scripts/upstream.py').read_bytes()
    original_report = (ROOT / 'docs/upstream.md').read_bytes()
    script.write_bytes(original_script)
    report.write_bytes(original_report)
    env = dict(PATH='/usr/bin:/bin', HOME=str(directory), GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL='/dev/null', GIT_TERMINAL_PROMPT='0', TZ='UTC')
    def call(*args):
        result = subprocess.run([git, '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', '-c', 'commit.gpgSign=false', '-c', 'core.hooksPath=/dev/null', *args], cwd=path, env=env, capture_output=True, timeout=30)
        require(result.returncode == 0)
        return result.stdout.strip()
    call('init', '-q', '--template=', '-b', 'main', '--object-format=sha1')
    call('add', '--', 'scripts/upstream.py', 'docs/upstream.md')
    call('commit', '-qm', 'Pinned inventory fixture')
    base = call('rev-parse', 'HEAD^{tree}')
    run_python(script, '--tree', reviewed, cwd=path)
    old = f'REVISION = "{upstream.REVISION}"'.encode()
    new = f'REVISION = "{CANDIDATE}"'.encode()
    require(original_script.count(old) == 1)
    script.write_bytes(original_script.replace(old, new))
    run_python(script, '--write', '--tree', candidate, cwd=path)
    run_python(script, '--tree', candidate, cwd=path)
    call('add', '--', 'scripts/upstream.py', 'docs/upstream.md')
    call('commit', '-qm', 'Synthetic candidate inventory only')
    changed = call('diff', '--name-only', 'HEAD^', 'HEAD').splitlines()
    require(changed == [b'docs/upstream.md', b'scripts/upstream.py'])
    require(call('rev-parse', 'HEAD^{tree}') != base)
    call('revert', '--no-edit', 'HEAD')
    require(call('rev-parse', 'HEAD^{tree}') == base and not call('status', '--porcelain') and not call('remote'))
    require(script.read_bytes() == original_script and report.read_bytes() == original_report)
    run_python(script, '--tree', reviewed, cwd=path)
    return True


def replay():
    with TemporaryDirectory(prefix='renovo-upstream-replay-') as tmp:
        directory = Path(tmp)
        reviewed, candidate = materialize(directory)
        script = ROOT / 'scripts/upstream.py'
        routes = ROOT / 'scripts/conformance_routes.py'
        require(not run_python(script, '--tree', reviewed))
        require(not run_python(script, '--tree', reviewed, '--compare', upstream.REVISION, '--compare-tree', reviewed))
        differences = run_python(script, '--tree', reviewed, '--compare', CANDIDATE, '--compare-tree', candidate, status=1)
        require(differences.decode().splitlines() == list(EXPECTED_CHANGES))
        report = run_python(routes, '--tree', reviewed, '--compare', CANDIDATE, '--compare-tree', candidate)
        require(report == (FIXTURES / 'affected-routes.reference.json').read_bytes())
        actual = json.loads(report)
        require(len(actual['reviewed_modules']) == 8 and len(actual['required_routes']) == 12 and actual['shared'] == ['lib/config'] and not actual['added_unreviewed'])
        require(len(actual['reference_inputs']) == 3)
        require(git_revert(directory, reviewed, candidate))
        return dict(schema=1, baseline=upstream.REVISION, candidate=CANDIDATE, baseline_paths=4865, candidate_paths=4869, changed_module_or_shared_roots=10, reference_inputs=3, changed_reviewed_modules=8, affected_routes=12, disposable_pin_inventory_revert=True, actual_pin_changed=False, executed_upstream=False)


if __name__ == '__main__':
    try:
        print(json.dumps(replay(), sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        sys.exit('Pinned upstream refresh/revert replay failed')
