"""Recreate the two exact pinned public Git trees as inert disposable objects.

The source commit and local synthetic commit are distinct. Git objects are
written only to a temporary repository, with no checkout, hooks, runtime,
remote, package installation, or provider submission.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from best_practices_oracle import equal
from compare import load, require
from original_complete_tree_source_oracle import ROOT, TREE_SHA, blob_id, inputs

REMAINING_SHA = 'c16b7bbbc7d8758a89bf929b015411d4d66429cd7fe0235435e993dd09d52c0c'
REMAINING = ROOT / 'fixtures/original-complete-tree-source/remaining-blobs.reference.json'


def checked(tree, public, remaining=REMAINING):
    raw = remaining.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), REMAINING_SHA)
    witness = load(raw)
    equal(witness['schema'], 1)
    equal(witness['tree_metadata_sha256'], TREE_SHA)
    complete = inputs(tree, public)
    require(set(complete) == set(witness['repositories']))
    for project, (source, rows, files) in complete.items():
        extra = witness['repositories'][project]
        equal([extra['repository'], extra['commit'], extra['tree'], extra['total_blobs']],
              [source['repository'], source['commit'], source['tree'], len(rows)])
        for entry in extra['remaining_files']:
            path = entry['path']
            require(path in rows and path not in files)
            content = entry['content']
            equal([blob_id(content, rows[path]['sha']), len(content.encode()),
                   hashlib.sha256(content.encode()).hexdigest()],
                  [entry['blob_sha'], entry['size'], entry['sha256']])
            files[path] = content
        require(set(files) == set(rows))
        for path, content in files.items():
            require(all(part not in ('', '.', '..', '.git') for part in path.split('/')))
            equal([blob_id(content, rows[path]['sha']), len(content.encode()), rows[path]['mode']],
                  [rows[path]['sha'], rows[path]['size'], '100644'])
    return complete


def git(directory, *args, data=b'', env=None):
    # Do not inherit caller Git configuration, environment overrides, pager,
    # filter, external command, or source repository hooks.
    local = dict(PATH=os.environ['PATH'], HOME=str(directory), GIT_CONFIG_NOSYSTEM='1',
                 GIT_CONFIG_GLOBAL='/dev/null', GIT_CONFIG_SYSTEM='/dev/null',
                 GIT_TERMINAL_PROMPT='0', LC_ALL='C',
                 GIT_AUTHOR_NAME='Renovo fixture', GIT_AUTHOR_EMAIL='fixture@example.invalid',
                 GIT_COMMITTER_NAME='Renovo fixture', GIT_COMMITTER_EMAIL='fixture@example.invalid',
                 GIT_AUTHOR_DATE='2000-01-01T00:00:00+00:00',
                 GIT_COMMITTER_DATE='2000-01-01T00:00:00+00:00')
    if env:
        local.update(env)
    result = subprocess.run(['git', '-c', 'core.hooksPath=/dev/null', *args],
                            input=data, cwd=directory, env=local, timeout=30,
                            check=True, capture_output=True)
    return result.stdout


def object_id(kind, payload, algorithm):
    header = kind.encode() + b' ' + str(len(payload)).encode() + b'\0'
    return hashlib.new(algorithm, header + payload).hexdigest()


def materialize(directory, source, rows, files):
    require(directory.is_dir() and not list(directory.iterdir()))
    algorithm = 'sha1' if len(source['tree']) == 40 else 'sha256'
    root = {}
    for path, contents in files.items():
        parts = path.split('/')
        parent = root
        for part in parts[:-1]:
            parent = parent.setdefault(part, {})
            require(isinstance(parent, dict))
        require(parts[-1] not in parent)
        expected = rows[path]['sha']
        payload = contents.encode()
        equal(object_id('blob', payload, algorithm), expected)
        parent[parts[-1]] = (expected, payload)
    git(directory, 'init', '--quiet', '--initial-branch=main', '--object-format=' + algorithm)
    expected_dirs = {q['path']: q['sha'] for q in source['rows'] if q['type'] == 'tree'}
    seen_dirs = set()

    def build(node, prefix):
        binary = bytearray()
        textual = bytearray()
        for name, value in sorted(node.items(), key=lambda t: t[0].encode() + (b'/' if isinstance(t[1], dict) else b'')):
            if isinstance(value, dict):
                path = prefix + name
                sha = build(value, path + '/')
                equal(sha, expected_dirs[path]);seen_dirs.add(path)
                mode, cli_mode, kind = '40000', '040000', 'tree'
            else:
                sha, payload = value
                equal(git(directory, 'hash-object', '-w', '--stdin', data=payload).decode().strip(), sha)
                mode = cli_mode = '100644'; kind = 'blob'
            binary.extend(mode.encode() + b' ' + name.encode() + b'\0' + bytes.fromhex(sha))
            textual.extend(cli_mode.encode() + b' ' + kind.encode() + b' ' + sha.encode() + b'\t' + name.encode() + b'\0')
        expected = object_id('tree', binary, algorithm)
        equal(git(directory, 'mktree', '-z', data=textual).decode().strip(), expected)
        return expected

    tree = build(root, '')
    require(seen_dirs == set(expected_dirs))
    equal(tree, source['tree'])
    local_base = git(directory, 'commit-tree', tree, data=b'Inert original pinned source tree fixture\n').decode().strip()
    require(local_base != source['commit'])
    git(directory, 'update-ref', 'refs/heads/main', local_base)
    equal(git(directory, 'rev-parse', 'HEAD^{tree}').decode().strip(), tree)
    # Validate the complete object roster from local tree; no checkout or code.
    local_rows = {}
    for entry in git(directory, 'ls-tree', '-r', '-z', local_base).split(b'\0'):
        if not entry:
            continue
        meta, path = entry.split(b'\t')
        mode, kind, sha = meta.decode().split(' ')
        require(mode == '100644' and kind == 'blob')
        local_rows[path.decode()] = sha
    equal(local_rows, {p: r['sha'] for p, r in rows.items()})
    return dict(source_base=source['commit'], local_base=local_base,
                exact_tree=tree, object_format=algorithm,
                original_files=len(files), original_directories=len(seen_dirs),
                checked_out=False, executed_source=False, remote_written=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--tree-json', required=True, type=Path)
    parser.add_argument('--public-root', required=True, type=Path)
    args = parser.parse_args()
    reports = {}
    for project, (source, rows, files) in checked(args.tree_json, args.public_root).items():
        with tempfile.TemporaryDirectory(prefix='renovo-original-full-tree-') as directory:
            reports[project] = materialize(Path(directory), source, rows, files)
    print(json.dumps(reports, indent=2))


if __name__ == '__main__':
    main()
