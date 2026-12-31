#!/usr/bin/env python3
"""Actual Cargo stale-lock and reviewed local branch comparison, entirely offline.

Only synthetic leaf crates with empty source files are written to a disposable
vendor directory. Cargo is used for lock generation/metadata, never building or
executing a package. The native optional replay has no remote repository.
"""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib

from compare import load, require

PACKAGE = 'fixture-leaf'
HOLD = b'renovo: Cargo or Bundler lock requires paired verification\n'
STAGE = b'renovo: remote state differs from approval\n'


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def leaf(vendor, version):
    stem = PACKAGE + '-' + version
    files = {'Cargo.toml': f'[package]\nname = "{PACKAGE}"\nversion = "{version}"\nedition = "2021"\n'.encode(),
             'src/lib.rs': b''}
    tar = io.BytesIO()
    with tarfile.open(fileobj=tar, mode='w', format=tarfile.USTAR_FORMAT) as archive:
        for path, raw in files.items():
            item = tarfile.TarInfo(stem + '/' + path)
            item.size = len(raw)
            archive.addfile(item, io.BytesIO(raw))
            dest = vendor / item.name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(raw)
    packed = io.BytesIO()
    with gzip.GzipFile(fileobj=packed, mode='wb', filename='', mtime=0) as compressor:
        compressor.write(tar.getvalue())
    digest = sha(packed.getvalue())
    (vendor / stem / '.cargo-checksum.json').write_text(json.dumps(dict(
        files={key: sha(raw) for key, raw in files.items()}, package=digest)))
    return digest


def replay(cargo, binary=None):
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        paths = ('project', 'home', 'cargo-home', 'target', 'vendor')
        for path in paths:
            (root / path).mkdir()
        project, home, vendor = root / 'project', root / 'home', root / 'vendor'
        (project / 'src').mkdir()
        (project / 'src/lib.rs').write_bytes(b'')
        (project / '.cargo').mkdir()
        (project / '.cargo/config.toml').write_text('[source.crates-io]\nreplace-with = "fixture"\n[source.fixture]\ndirectory = ' + json.dumps(str(vendor)) + '\n')
        env = {'HOME': str(home), 'PATH': os.environ['PATH'], 'CARGO_HOME': str(root / 'cargo-home'),
               'CARGO_TARGET_DIR': str(root / 'target'), 'CARGO_NET_OFFLINE': 'true',
               'GIT_CONFIG_GLOBAL': os.devnull, 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_TERMINAL_PROMPT': '0'}
        for name in ('RUSTUP_HOME', 'RUSTUP_TOOLCHAIN'):
            if name in os.environ:
                env[name] = os.environ[name]
        version = subprocess.run([cargo,'--version'], cwd=project, env=env, check=True,
                                 capture_output=True, timeout=10).stdout.decode().split()[1]
        manifest, lock = project / 'Cargo.toml', project / 'Cargo.lock'

        def write(value):
            source = ('[package]\nname = "fixture-root"\nversion = "0.1.0"\nedition = "2021"\n'
                      f'[dependencies]\n{PACKAGE} = "{value}"\n')
            manifest.write_text(source)
            return source

        def run(*args):
            return subprocess.run([cargo, *args, '--offline'], cwd=project, env=env,
                                   capture_output=True, check=False, timeout=30)

        def locked(value, digest):
            raw = lock.read_bytes()
            doc = tomllib.loads(raw.decode())
            require(doc['version'] == 4 and len(doc['package']) == 2)
            package, = [row for row in doc['package'] if row['name'] == PACKAGE]
            require(package['version'] == value and package['checksum'] == digest)
            meta = run('metadata', '--format-version', '1', '--locked')
            require(meta.returncode == 0 and lock.read_bytes() == raw)
            metadata = load(meta.stdout)
            require(len(metadata['packages']) == 2 and any(row['name'] == PACKAGE and row['version'] == value for row in metadata['packages']))
            return raw

        def git_bytes(*args):
            result = subprocess.run(['git','-c','user.name=Fixture','-c','user.email=fixture@example.invalid',
                               '-c','commit.gpgSign=false', *args], cwd=project, env=env,
                               capture_output=True, check=True, timeout=10)
            return result.stdout

        def git(*args):
            return git_bytes(*args).decode().strip()

        def cli(args, data=None, *, expected=None):
            result = subprocess.run([binary,*args], cwd=project, env={'PATH': env['PATH']},
                           input=json.dumps(data).encode() if data is not None else b'',capture_output=True,
                           check=False,timeout=30)
            if expected:
                require(result.returncode == 1 and result.stderr == expected and not result.stdout)
                return None
            require(result.returncode == 0 and not result.stderr)
            return load(result.stdout)

        old_digest = leaf(vendor, '1.0.0')
        source = write('1.0.0')
        require(run('generate-lockfile').returncode == 0)
        before = locked('1.0.0', old_digest)
        if binary:
            git('init','-q','-b','main'); git('add','Cargo.toml','Cargo.lock'); git('commit','-qm','fixed old lock')
            base = git('rev-parse','HEAD')
            request = dict(files={'Cargo.toml':source,'Cargo.lock':before.decode()},config='{groupName:"weekly"}',
                           releases={'crate:' + PACKAGE: ['1.1.0']})
            require(len(cli(['plan'],request)['groups']) == 1)
            cli(['patch','weekly'],request,expected=HOLD)
            cli(['branch','weekly',base],dict(request,files={'Cargo.toml':source}),expected=HOLD)
        new_digest = leaf(vendor,'1.1.0')
        edited = write('1.1.0')
        stale = run('metadata','--format-version','1','--locked')
        require(stale.returncode != 0 and b'lock file' in stale.stderr.lower() and lock.read_bytes() == before)
        require(run('generate-lockfile').returncode == 0)
        after = locked('1.1.0', new_digest)
        require(after != before and run('generate-lockfile').returncode == 0 and lock.read_bytes() == after)
        report = dict(cargo_version=version, stale_locked_hold=1, old_new_metadata=2,
                      regenerated_byte_repeat=1, build_invocations=0, registry_requests=0)
        if binary:
            # The candidate is actual Cargo output, not a handcrafted lock.
            # Return the disposable working tree to its committed old bytes.
            manifest.write_text(source); lock.write_bytes(before)
            reviewed = dict(snapshot=dict(request,revision=base),candidates={'Cargo.lock':after.decode()},
                            trusted=[dict(manager='cargo',file='Cargo.toml',package=PACKAGE,version='1.1.0',checksum=new_digest)])
            candidate = cli(['branch-locked','weekly',base],reviewed)
            commit = candidate['commit']; tree = git('rev-parse',f'{commit}^{{tree}}')
            require(git_bytes('show',f'{commit}:Cargo.toml') == edited.encode())
            require(git_bytes('show',f'{commit}:Cargo.lock') == after)
            cli(['stage-check',base,tree,commit]); cli(['withdraw-local',base,tree,commit]); cli(['restore-local',base,tree,commit])
            require(git('rev-parse','HEAD') == base)
            # An exact manifest-only stale candidate has no corresponding
            # owner lock edit and therefore cannot stage/restore.
            manifest.write_text(edited);git('add','Cargo.toml');stale_tree = git('write-tree')
            stale_commit = git('commit-tree',stale_tree,'-p',base,'-m','stale manifest fixture')
            git('update-ref',f'refs/heads/renovo/{base}/{stale_tree}',stale_commit)
            cli(['stage-check',base,stale_tree,stale_commit],expected=STAGE)
            cli(['withdraw-local',base,stale_tree,stale_commit]);cli(['restore-local',base,stale_tree,stale_commit],expected=HOLD)
            report.update(native_plan=1,native_patch_hold=1,native_hidden_branch_hold=1,native_exact_paired_branch=1,
                          native_paired_stage_restore=1,native_stale_stage_restore_hold=1)
        return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--cargo',type=Path,required=True)
    p.add_argument('--binary',type=Path)
    args = p.parse_args()
    try:
        print(json.dumps(replay(args.cargo.absolute(),args.binary.resolve(strict=True) if args.binary else None)))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):
        sys.exit('offline Cargo lock boundary comparison failed')


if __name__ == '__main__':
    main()
