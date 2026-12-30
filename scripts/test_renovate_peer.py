"""Exercise the actual wire bridge against local synthetic manager functions."""
import ast
import contextlib
import io
import itertools
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from renovate_peer import (ADMISSION, actions_snapshot, bun_runtime_snapshot, compare_mixed_steps, docker_external_snapshot, docker_go_vectors,
                           dockerfile_snapshot,
                           gitlab_snapshot, go_mixed_snapshot, launcher, marker_snapshot,
                           mise_snapshot, mixed_pip_snapshot, mixed_reference, npm_alias_snapshot, npm_edit_vectors, npm_page_vectors, npm_tool_snapshot,
                           nuget_assets_snapshot, nuget_snapshot, pep621_snapshot, precommit_snapshot, registry_page_vectors,
                           ruby_group_snapshot, ruby_projects_snapshot)
from wire import verify, verify_boundaries


def install_logger(root):
    module = root / "lib/logger/index.ts"
    module.parent.mkdir(parents=True, exist_ok=True)
    module.write_text("""
        export async function init() {
          if (globalThis.ready || process.env.LOG_LEVEL !== 'fatal') throw Error();
          await Promise.resolve();
          globalThis.ready = true;
        }
    """)


class PipPeer(unittest.TestCase):
    def test_peer_helpers_are_not_shadowed(self):
        tree = ast.parse(Path(__file__).with_name("renovate_peer.py").read_bytes())
        names = [node.name for node in tree.body if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))]
        self.assertEqual(len(names), len(set(names)), [name for name in set(names) if names.count(name) > 1])

    def test_request_shape_precedes_schema_negotiation(self):
        dep = dict(file="package.json", manager="npm", datasource="npm", name="demo", current="1.0.0")
        fields = dict(file="package.json", contents="{}", update=dict(dep=dep, next="1.1.0"),
                      datasource="npm", body="{}")
        shapes = dict(describe=set(), extract={"file", "contents"}, edit={"contents", "update"},
                      releases={"datasource", "body"})
        # Compile the checked-in admission program once. Only the synthetic
        # JSON on stdin varies. No manager or filesystem is needed.
        program = compile(ADMISSION, "<admission>", "exec")
        for op, required in shapes.items():
            for flags in itertools.product((False, True), repeat=len(fields)):
                present = {k: v for (k, v), use in zip(fields.items(), flags, strict=True) if use}
                with self.subTest(op=op, fields=tuple(present)):
                    frame = dict(id=1, min_schema=2, max_schema=2, request=dict(present, op=op))
                    stdin = SimpleNamespace(buffer=io.BytesIO(json.dumps(frame).encode()))
                    stdout, stderr = io.StringIO(), io.StringIO()
                    with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                        with self.assertRaises(SystemExit) as result:
                            exec(program, {"sys": SimpleNamespace(stdin=stdin, exit=sys.exit)})
                    self.assertFalse(stderr.getvalue())
                    if present.keys() == required:
                        self.assertEqual(result.exception.code, 0)
                        self.assertEqual(json.loads(stdout.getvalue()), dict(
                            schema=1, id=1, result={"Err": "unsupported_schema"}))
                    else:
                        self.assertEqual((result.exception.code, stdout.getvalue()), (1, ""))

    @unittest.skipUnless(Path("/usr/bin/python3").exists(), "requires the Python launcher")
    def test_local_metadata_never_starts_node_or_returns_partial_pages(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            peer, restricted = root / "peer", root / "restricted"
            with patch("renovate_peer.shutil.which", return_value=str(root / "missing-node")):
                launcher(root / "absent", peer)
                bun = root / "bun"
                marker = '{"lockfileVersion": 2}\n'
                launcher(root / "absent", bun, bun_locks=(marker,))
                self.assertNotIn("lockfileVersion", bun.read_text())
                with self.assertRaises(ValueError):
                    launcher(root / "absent", bun, writable="Cargo.toml", bun_locks=(marker,))
                launcher(root / "absent", restricted, writable="requirements.txt", pip_policy=True)
            self.assertEqual(verify_boundaries(peer), 16)

            def check(program, request, expected, schema=1):
                identifier = (1 << 64) - 1
                data = dict(id=identifier, min_schema=schema, max_schema=schema, request=request)
                result = subprocess.run([program, "provider"], env={}, cwd=root, check=True, timeout=15,
                                        input=json.dumps(data).encode(), capture_output=True)
                self.assertFalse(result.stderr)
                self.assertEqual(json.loads(result.stdout), dict(schema=1, id=identifier, result=expected))

            reject = {"Err": "rejected"}
            lock = dict(op="extract", file="bun.lock", contents=marker)
            check(bun, lock, {"Ok": dict(op="extract", dependencies=[])})
            check(bun, lock, {"Err": "unsupported_schema"}, schema=2)
            check(bun, dict(lock, contents=marker.rstrip()), reject)
            check(peer, lock, reject)
            check(restricted, lock, reject)
            dep = dict(file="bun.lock", manager="bun", datasource="npm", name="demo", current="1.0.0")
            check(bun, dict(op="edit", contents=marker, update=dict(dep=dep, next="1.1.0")), reject)
            description = {"Ok": dict(op="describe", operations=["describe", "extract", "edit", "releases"],
                                      max_bytes=16 << 20)}
            for program in (peer, restricted):
                check(program, {"op": "describe"}, description)
                check(program, {"op": "describe"}, {"Err": "unsupported_schema"}, schema=2)
            for vectors in (npm_page_vectors(), registry_page_vectors(), docker_go_vectors()):
                for request, expected in vectors:
                    check(peer, request, expected)
                    if "Ok" in expected:
                        check(restricted, request, reject)
            good = dict(op="releases", datasource="npm", body='{"versions":{}}')
            check(restricted, good, reject)
            check(peer, dict(good, datasource="crate"), reject)
            check(peer, dict(good, body="{"), {"Err": "unsupported_schema"}, schema=2)
            go = dict(op="releases", datasource="go")
            tag = "v1.2.3+" + "a" * 505
            for ending in ("", "\n", "\r\n"):
                check(peer, dict(go, body=tag + ending), {"Ok": dict(op="releases", versions=[tag])})
                check(peer, dict(go, body=tag + "a" + ending), reject)
            check(peer, dict(go, body="\n" * 100_000), reject)
            check(peer, dict(go, body="v1.2.3\n" * 100_000), {"Ok": dict(op="releases", versions=["v1.2.3"])})
            key = "é" * 256
            for name, expected in [(key, {"Ok": dict(op="releases", versions=[key])}), (key + "a", reject)]:
                check(peer, dict(good, body=json.dumps({"versions": {name: {}}})), expected)
            for levels, expected in [(126, {"Ok": dict(op="releases", versions=[])}), (127, reject)]:
                body = '{"versions":{},"metadata":' + "[" * levels + "0" + "]" * levels + "}"
                check(peer, dict(good, body=body), expected)

    def test_mixed_manifest_grants_only_the_selected_writer(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scratch = root / "scratch"
            scratch.mkdir()
            work = root / "source"
            install_logger(work)

            def module(name, text):
                file = work / "lib" / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(text)

            module("config/global.ts", "export const GlobalConfig={set(){}}")
            module("modules/manager/cargo/extract.ts", """
                export function extractPackageFile(source) {
                  const path=process.env.RENOVO_SCRATCH+'/Cargo.toml';
                  if (source.startsWith('# mislabeled')) console.error('writer invoked on wrong identity');
                  if (!process.permission.has('fs.read',path)) throw Error();
                  if (source.startsWith('# read') && process.permission.has('fs.write',path)) throw Error();
                  const dep={depName:'widget',datasource:'crate',currentValue:'1.0.0'};
                  if (source.includes('package = "compiler"')) {
                    dep.depName='local';
                    dep.packageName='compiler';
                  }
                  if (source.startsWith('# skip'))dep.skipReason='path-dependency';
                  if (source.startsWith('# custom'))dep.managerData={registryName:'alt'};
                  if (source.startsWith('# routed'))dep.registryUrls=['https://example.invalid'];
                  if (source.startsWith('# repeat'))return {deps:[dep,{...dep,depName:'another'}]};
                  return {deps:[dep]};
                }
            """)
            module("workers/repository/update/branch/auto-replace.ts", """
                import {writeFileSync} from 'node:fs';
                export function doAutoReplace(upgrade,source) {
                  const dir=process.env.RENOVO_SCRATCH;
                  if (process.permission.has('fs.write',dir+'/package.json')) throw Error();
                  if (source.includes('package = "compiler"') &&
                      (upgrade.packageName!=='compiler' || upgrade.depName!=='local')) throw Error();
                  const result=source.replace(upgrade.currentValue,upgrade.newValue);
                  writeFileSync(dir+'/Cargo.toml',result);
                  return result;
                }
            """)
            module("modules/manager/npm/extract/common/package-file.ts", """
                export function extractPackageJson(input) {
                  const path=process.env.RENOVO_SCRATCH+'/Cargo.toml';
                  if (process.permission.has('fs.read',path) || process.permission.has('fs.write',path)) throw Error();
                  return {deps:[{depName:'widget',datasource:'npm',currentValue:input.dependencies.widget}]};
                }
            """)
            module("modules/manager/npm/update/dependency/index.ts", """
                export function updateDependency({fileContent,upgrade}) {
                  const doc=JSON.parse(fileContent);
                  doc.dependencies.widget=upgrade.newValue;
                  if(upgrade.newValue==='1.0.7')doc.private=false;
                  if(upgrade.newValue==='1.0.8')doc.name='renamed';
                  if(upgrade.newValue==='1.0.9')doc.version='2.0.0';
                  return JSON.stringify(doc);
                }
            """)
            peer = root / "peer"
            launcher(work, peer, writable="Cargo.toml")

            def request(**fields):
                data = dict(id=99, min_schema=1, max_schema=1, request=fields)
                result = subprocess.run([peer, "provider"], env={}, cwd=scratch, check=True,
                                        input=json.dumps(data).encode(), capture_output=True, timeout=15)
                self.assertFalse(result.stderr)
                return json.loads(result.stdout)["result"]

            toml = '[dependencies]\nwidget="1.0.0"\n'
            cargo = request(op="extract", file="Cargo.toml", contents="# read\n" + toml)["Ok"]["dependencies"][0]
            for wrong in (dict(cargo, manager="npm"), dict(cargo, datasource="npm")):
                bad = request(op="edit", contents="# mislabeled\n" + toml, update=dict(dep=wrong, next="1.1.0"))
                self.assertEqual(bad, {"Err": "rejected"})
            alias = '[build-dependencies]\nlocal = { package = "compiler", version = "1.0.0" }\n'
            compiler = dict(cargo, name="compiler")
            self.assertEqual(request(op="extract", file="Cargo.toml", contents=alias)["Ok"]["dependencies"],
                             [compiler])
            for comment in ("skip", "custom", "routed"):
                self.assertEqual(request(op="extract", file="Cargo.toml", contents=f"# {comment}\n" + alias),
                                 {"Err": "rejected"})
            for body, dep in [(alias, dict(compiler, name="local")), ("# repeat\n" + alias, compiler)]:
                self.assertEqual(request(op="edit", contents=body, update=dict(dep=dep, next="1.1.0")),
                                 {"Err": "rejected"})
            self.assertFalse((scratch / "Cargo.toml").exists())
            renamed = request(op="edit", contents=alias, update=dict(dep=compiler, next="1.1.0"))
            self.assertEqual(renamed, {"Ok": dict(op="edit", contents=alias.replace("1.0.0", "1.1.0"))})
            updated = request(op="edit", contents=toml, update=dict(dep=cargo, next="1.1.0"))
            self.assertEqual(updated, {"Ok": dict(op="edit", contents=toml.replace("1.0.0", "1.1.0"))})
            manifest = '{"name":"sample","version":"1.0.0","dependencies":{"widget":"1.0.0"}}'
            npm = request(op="extract", file="package.json", contents=manifest)["Ok"]["dependencies"][0]
            changed = request(op="edit", contents=manifest, update=dict(dep=npm, next="1.1.0"))
            self.assertEqual(changed, {"Ok": dict(op="edit", contents=manifest.replace(
                '"widget":"1.0.0"', '"widget":"1.1.0"'))})
            private = manifest.replace('{"name"', '{"private":true,"name"')
            self.assertEqual(request(op="edit", contents=private, update=dict(dep=npm, next="1.0.7")),
                             {"Err": "rejected"})
            self.assertEqual(request(op="extract", file="package.json", contents=private.replace("true", '"true"')),
                             {"Err": "rejected"})
            for target in ("1.0.8", "1.0.9"):
                self.assertEqual(request(op="edit", contents=manifest, update=dict(dep=npm, next=target)),
                                 {"Err": "rejected"})
            self.assertEqual(list(scratch.iterdir()), [scratch / "Cargo.toml"])
            self.assertEqual((scratch / "Cargo.toml").read_text(), updated["Ok"]["contents"])

    def test_dockerfile_rechecks_stage_roles_and_exact_template_without_writes(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scratch = root / "scratch"
            scratch.mkdir()
            work = root / "source"
            install_logger(work)
            manager = work / "lib/modules/manager/dockerfile/extract.ts"
            template = work / "lib/util/template/index.ts"
            for file in (manager, template):
                file.parent.mkdir(parents=True)
            manager.write_text(r"""
                export function extractPackageFile(source) {
                  const lines=source.trimEnd().split('\n').filter(line=>!line.startsWith('COPY --from=build '));
                  const deps=lines.map((line,index)=>{
                    const syntax=line.startsWith('# syntax=');
                    const image=syntax?line.slice(9):line.startsWith('FROM ')?
                      line.split(' ').find(word=>word.includes(':')):line.match(/from=([^ ,]+)/)[1];
                    const colon=image.lastIndexOf(':');
                    const name=image.slice(0,colon),currentValue=image.slice(colon+1);
                    return {depName:name,packageName:name,currentValue,replaceString:image,
                      datasource:'docker',depType:syntax?'syntax':
                        index<lines.length-1 || currentValue==='1.2.9'?'stage':'final',
                      autoReplaceStringTemplate:'image-tag'};
                  });
                  return {deps};
                }
            """)
            template.write_text("""
                export function compile(template,{depName,newValue}) {
                  return template==='image-tag' && newValue!=='1.2.8' ? depName+':'+newValue : 'wrong';
                }
            """)
            peer = root / "peer"
            launcher(work, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=51, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                self.assertFalse(proc.stderr)
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (51, 1))
                return reply["result"]

            text = dockerfile_snapshot()["files"]["Dockerfile"]
            rows = exchange(op="extract", file="Dockerfile", contents=text)["Ok"]["dependencies"]
            self.assertEqual(rows, [dict(file="Dockerfile", name="example/" + name, current="1.2.3",
                                         manager="dockerfile", datasource="docker") for name in ("build", "app")])
            for version in ("1.2.3", "1.2.8", "1.2.9", "latest"):
                self.assertEqual(exchange(op="edit", contents=text, update=dict(dep=rows[1], next=version)),
                                 {"Err": "rejected"})
            for row in reversed(rows):
                edit = dict(op="edit", update=dict(dep=row, next="1.2.4"))
                expected = text.replace(row["name"] + ":1.2.3", row["name"] + ":1.2.4")
                self.assertEqual(exchange(contents=text, **edit), {"Ok": dict(op="edit", contents=expected)})
                self.assertEqual(exchange(contents=expected, **edit), {"Err": "rejected"})
                text = expected
            self.assertEqual(text, dockerfile_snapshot(updated=True)["files"]["Dockerfile"])
            for source in (text.replace("app:", "build:"), text.replace("1.2.4", "$TAG"),
                           text.replace("1.2.4", "1.2.4@sha256:" + "a" * 64),
                           text.replace(" AS build", ""), text.replace("--from=build", "--from=example/app"),
                           text + "RUN true\n"):
                self.assertEqual(exchange(op="extract", file="Dockerfile", contents=source),
                                 {"Err": "rejected"})
            text = dockerfile_snapshot(frontend=True)["files"]["Dockerfile"]
            rows = exchange(op="extract", file="Dockerfile", contents=text)["Ok"]["dependencies"]
            self.assertEqual([row["name"] for row in rows], ["docker/dockerfile", "example/build", "example/app"])
            for row in (rows[0], rows[2]):
                text = exchange(op="edit", contents=text, update=dict(dep=row, next="1.2.4"))["Ok"]["contents"]
            self.assertEqual(text, dockerfile_snapshot(updated=True, frontend=True)["files"]["Dockerfile"])
            for source in (text.replace("example/build", "docker/dockerfile"),
                           text.replace("# syntax=", "# syntax=$"), "# syntax=docker/dockerfile:1.2.3\n" + text):
                self.assertEqual(exchange(op="extract", file="Dockerfile", contents=source),
                                 {"Err": "rejected"})
            text = docker_external_snapshot()["files"]["Dockerfile"]
            rows = exchange(op="extract", file="Dockerfile", contents=text)["Ok"]["dependencies"]
            self.assertEqual([row["name"] for row in rows], [
                "example/build", "example/app", "registry.example.org:5000/team/tool", "example/check"])
            for old, new in [("$BUILDPLATFORM", "$UNKNOWN"), ("--from=build", "--from=0"),
                             (":5000/", ":5001/"), ("echo 1.2.3", "echo 1.2.4"),
                             ("from=example/check", "from=other,from=example/check")]:
                self.assertEqual(exchange(op="extract", file="Dockerfile", contents=text.replace(old, new)),
                                 {"Err": "rejected"})
            for row in reversed(rows[2:]):
                text = exchange(op="edit", contents=text, update=dict(dep=row, next="1.2.4"))["Ok"]["contents"]
            self.assertEqual(text, docker_external_snapshot(updated=True)["files"]["Dockerfile"])
            self.assertEqual(list(scratch.iterdir()), [])

    def test_bun_runtime_checks_registry_identity_and_terminator(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "source"
            scratch = Path(directory) / "scratch"
            scratch.mkdir()
            install_logger(work)
            manager = work / "lib/modules/manager/bun-version/index.ts"
            manager.parent.mkdir(parents=True)
            manager.write_text("""
                export function extractPackageFile(source){
                  const currentValue=source.trim();
                  return {deps:[{depName:'Bun',packageName:currentValue==='1.0.8'?'wrong':'bun',
                    datasource:'npm',currentValue,skipReason:currentValue==='1.0.9'?'skip':undefined}]};
                }
            """)
            versioner = work / "lib/modules/versioning/npm/index.ts"
            versioner.parent.mkdir(parents=True)
            versioner.write_text("""
                export const api={getNewValue({currentValue,newVersion,rangeStrategy}){
                  return rangeStrategy==='bump' && newVersion!=='1.0.7'?newVersion:currentValue;
                }};
            """)
            peer = Path(directory) / "peer"
            launcher(work, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=9, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                self.assertFalse(proc.stderr)
                return json.loads(proc.stdout)["result"]

            file = ".bun-version"
            source = bun_runtime_snapshot()["files"][file]
            expected = bun_runtime_snapshot(updated=True)["files"][file]
            dep = dict(file=file, name="bun", current="1.0.0", datasource="npm", manager="bun-version")
            self.assertEqual(exchange(op="extract", file=file, contents=source),
                             {"Ok": dict(op="extract", dependencies=[dep])})
            for suffix in ("", "\n", "\r\n"):
                result = exchange(op="edit", contents=source.rstrip() + suffix, update=dict(dep=dep, next="1.0.1"))
                self.assertEqual(result, {"Ok": dict(op="edit", contents=expected.rstrip() + suffix)})
            for value in ("latest", "1.0", "v1.0.0", "1.0.0\n\n", "1.0.0 # old", "01.0.0"):
                self.assertEqual(exchange(op="extract", file=file, contents=value), {"Err": "rejected"})
            for target in ("1.0.0", "1.0.7", "1.0.8", "1.0.9"):
                self.assertEqual(exchange(op="edit", contents=source, update=dict(dep=dep, next=target)),
                                 {"Err": "rejected"})
            for wrong in (dict(dep, name="Bun"), dict(dep, manager="npm"), dict(dep, manager="bun")):
                self.assertEqual(exchange(op="edit", contents=source, update=dict(dep=wrong, next="1.0.1")),
                                 {"Err": "rejected"})
            self.assertEqual(list(scratch.iterdir()), [])

    @contextlib.contextmanager
    def read_only_manager(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "source"
            scratch = Path(directory) / "scratch"
            scratch.mkdir()

            def module(name, text):
                path = work / "lib" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)

            peer = Path(directory) / "peer"
            install_logger(work)
            launcher(work, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=43, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (43, 1))
                return reply["result"]

            yield module, exchange
            self.assertEqual(list(scratch.iterdir()), [])

    def test_mise_requires_only_a_single_unlocked_selector(self):
        with self.read_only_manager() as (module, exchange):
            module("config/global.ts", """
                export const GlobalConfig={set({localDir}) {
                  if(!localDir.endsWith('/.renovo-mise-empty'))throw Error();
                  globalThis.emptyDir=localDir;
                }};
            """)
            module("modules/manager/mise/extract.ts", r"""
                export async function extractPackageFile(source) {
                  if(!globalThis.emptyDir)throw Error();
                  const currentValue=source.split('"')[1];
                  return {deps:[{currentValue,depName:'node',packageName:'node',datasource:'node-version',
                    depType:'tools'}],lockFiles:currentValue==='22.1.9'?['mise.lock']:undefined};
                }
            """)
            for file, source in mise_snapshot()["files"].items():
                expected = mise_snapshot(updated=True)["files"][file]
                deps = exchange(op="extract", file=file, contents=source)["Ok"]["dependencies"]
                self.assertEqual(deps, [dict(file=file, name="node", current="22.1.0",
                                             manager="mise", datasource="node-version")])
                update = dict(dep=deps[0], next="22.1.1")
                self.assertEqual(exchange(op="edit", contents=source, update=update),
                                 {"Ok": dict(op="edit", contents=expected)})
                for target in ("22.1.9", "22", "22.1.0"):
                    self.assertEqual(exchange(op="edit", contents=source, update=dict(update, next=target)),
                                     {"Err": "rejected"})
                for selector in ['[ "22.1.0", "24.1.0" ]', '{ version = "22.1.0", tag_regex = "x" }',
                                 '{ version = "22.1.0" ]', '[ "22.1.9" ]']:
                    changed = "[tools]\nnode = " + selector + "\n"
                    self.assertEqual(exchange(op="extract", file=file, contents=changed), {"Err": "rejected"})

    def test_precommit_keeps_repository_identity_during_edits(self):
        with self.read_only_manager() as (module, exchange):
            module("modules/manager/pre-commit/extract.ts", r"""
                export function extractPackageFile(source) {
                  return {deps:source.split('  - repo: ').slice(1).map(row=>{
                    const [,host,depName]=row.match(/https:\/\/(github|gitlab)\.com\/(.+)\.git/);
                    const [,currentValue]=row.match(/rev: '([^']+)'/);
                    return {depName,currentValue,packageName:depName,datasource:host+'-tags',
                      depType:currentValue==='v1.2.9'?'dependency':'repository'};
                  })};
                }
            """)
            file = ".pre-commit-config.yaml"
            source = precommit_snapshot()["files"][file]
            expected = precommit_snapshot(updated=True)["files"][file]
            deps = exchange(op="extract", file=file, contents=source)["Ok"]["dependencies"]
            self.assertEqual([(d["datasource"], d["name"]) for d in deps],
                             [("github-tags", "team/tools"), ("gitlab-tags", "team/ci/checks")])
            for before, after in [("github.com", "gitlab.com"), ("https:", "http:"),
                                  ("hooks:", "entry:"), ("v1.2.3", "main")]:
                changed = source.replace(before, after, 1)
                self.assertNotEqual(changed, source)
                self.assertEqual(exchange(op="extract", file=file, contents=changed), {"Err": "rejected"})
            for dep, target in [(dict(deps[0], datasource="gitlab-tags"), "v1.2.4"), (deps[1], "v1.2.9")]:
                self.assertEqual(exchange(op="edit", contents=source, update=dict(dep=dep, next=target)),
                                 {"Err": "rejected"})
            for dep, target in zip(deps, ["v1.2.4", "v1.2.5"], strict=True):
                update = dict(dep=dep, next=target)
                source = exchange(op="edit", contents=source, update=update)["Ok"]["contents"]
                self.assertEqual(exchange(op="edit", contents=source, update=update), {"Err": "rejected"})
            self.assertEqual(source, expected)

    def test_actions_validates_workflow_roles_and_pinned_templates(self):
        with self.read_only_manager() as (module, exchange):
            module("util/cache/memory/index.ts", """
                export function init(){globalThis.cacheReady=true}
                export function set(key,value){
                  if(!globalThis.cacheReady || key!=='github-actions:actions.lock')throw Error();
                  globalThis.lock=value;
                }
            """)
            module("util/cache/package/key.ts", "export const buildCacheKey=(name,path)=>name+':'+path;")
            module("modules/manager/github-actions/common.ts", "export const actionsLockFile='actions.lock';")
            module("modules/manager/gitlabci-include/extract.ts", r"""
                export function extractPackageFile(source) {
                  const [,depName]=source.match(/project: ([^\n]+)/);
                  const [replaceString,currentValue]=source.match(/ref: "([^"]+)"/);
                  const template=currentValue==='v1.2.9'?'tag: "TARGET"':'ref: "TARGET"';
                  return {deps:[{depName,depType:'repository',datasource:'gitlab-tags',currentValue,
                    replaceString,autoReplaceStringTemplate:template,
                    registryUrls:currentValue==='v1.2.8'?['https://example.invalid']:undefined}]};
                }
            """)
            module("modules/manager/github-actions/extract.ts", r"""
                export async function extractPackageFile(source) {
                  if((await globalThis.lock).type!=='missing')throw Error();
                  const deps=source.split('\n').filter(line=>line.includes('uses: ')).map(line=>{
                    const replaceString=line.split('uses: ')[1];
                    const [path,currentValue]=replaceString.replaceAll('"','').split('@');
                    const depName=path.split('/').slice(0,2).join('/');
                    const workflow=path.includes('/.github/workflows/');
                    const depType=workflow && currentValue!=='v1.0.9'?'workflow':'action';
                    return {depName,depType,currentValue,datasource:'github-tags',versioning:'github-actions',
                      replaceString,digestManagedExternally:currentValue==='v1.0.8',
                      autoReplaceStringTemplate:replaceString.replace(currentValue,'TARGET')};
                  });
                  return {deps};
                }
            """)
            module("modules/versioning/github-actions/index.ts", """
                export const api={getNewValue({rangeStrategy,newVersion}){
                  return rangeStrategy==='replace' && newVersion!=='v1.0.6'?newVersion:null;
                }};
            """)
            module("util/template/index.ts", """
                export function compile(template,{newValue}){
                  if(newValue==='v1.0.7')template=template.replace('check.yml','other.yml');
                  return template.replace('TARGET',newValue);
                }
            """)
            file = ".github/workflows/ci.yml"
            source = actions_snapshot()["files"][file]
            expected = actions_snapshot(updated=True)["files"][file]
            deps = exchange(op="extract", file=file, contents=source)["Ok"]["dependencies"]
            pins = [("actions/checkout", "v4.1.0"), ("actions/setup-node", "v4.0.0"), ("example/templates", "v1.0.0")]
            self.assertEqual(deps, [dict(name=name, current=version, file=file, manager="github-actions",
                                         datasource="github-tags") for name, version in pins])
            for before, after in [("actions/checkout", "actions/setup-node"), ("v4.1.0", "main"),
                                  ("v4.1.0", "a" * 40), ("v4.1.0", "v4"), ("- uses:", "- run:"),
                                  ("/.github/workflows/check.yml", ""), ("v1.0.0", "v1.0.8")]:
                changed = source.replace(before, after, 1)
                self.assertNotEqual(changed, source)
                self.assertEqual(exchange(op="extract", file=file, contents=changed), {"Err": "rejected"})
            for target in ("v1.0.6", "v1.0.7", "v1.0.8", "v1.0.9", "1.1.0", "v1.0.0"):
                self.assertEqual(exchange(op="edit", contents=source, update=dict(dep=deps[2], next=target)),
                                 {"Err": "rejected"})
            for dep, target in [(deps[2], "v1.0.1"), (deps[1], "v4.0.1")]:
                update = dict(dep=dep, next=target)
                source = exchange(op="edit", contents=source, update=update)["Ok"]["contents"]
                self.assertEqual(exchange(op="edit", contents=source, update=update), {"Err": "rejected"})
            self.assertEqual(source, expected)
            for file, source in gitlab_snapshot()["files"].items():
                expected = gitlab_snapshot(updated=True)["files"][file]
                deps = exchange(op="extract", file=file, contents=source)["Ok"]["dependencies"]
                self.assertEqual(len(deps), 1)
                self.assertEqual(deps[0]["manager"], "gitlabci-include")
                update = dict(dep=deps[0], next="v1.2.4")
                self.assertEqual(exchange(op="edit", contents=source, update=update),
                                 {"Ok": dict(op="edit", contents=expected)})
                self.assertEqual(exchange(op="edit", contents=expected, update=update), {"Err": "rejected"})
                for value in ("v1.2.8", "v1.2.9"):
                    changed = source.replace("v1.2.3", value, 1)
                    other = dict(dep=dict(deps[0], current=value), next="v1.3.0")
                    self.assertEqual(exchange(op="edit", contents=changed, update=other), {"Err": "rejected"})

    def test_pep621_checks_group_labels_and_postimage(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "source"
            scratch = Path(directory) / "scratch"
            scratch.mkdir()

            def module(name, text):
                path = work / "lib" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)

            module("util/toml.ts", "export function parse(s){return s} export const massage=parse;")
            module("modules/manager/pep621/schema.ts", r"""
                export const PyProject={parse(source){
                  const rows=Array.from(source.matchAll(/"([a-z]+)==([0-9.]+)"/g),
                    ([,depName,currentVersion],i)=>[{depName,packageName:depName,datasource:'pypi',
                      currentVersion,currentValue:'=='+currentVersion,
                      depType:['project.dependencies','project.optional-dependencies','dependency-groups'][i],
                      managerData:{depGroup:currentVersion==='1.0.9'?'wrong':[undefined,'docs','qa'][i]}}]);
                  return {project:{dependencies:rows[0],'optional-dependencies':rows[1]},
                          'dependency-groups':rows[2]};
                }};
            """)
            module("modules/versioning/pep440/index.ts", r"""
                export const api={getNewValue({currentValue,currentVersion,newVersion,rangeStrategy}){
                  return currentValue==='=='+currentVersion && rangeStrategy==='bump' && newVersion!=='1.0.8'
                    ? '=='+newVersion : null;
                }};
            """)
            peer = Path(directory) / "peer"
            install_logger(work)
            launcher(work, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=43, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (43, 1))
                return reply["result"]

            file = "pyproject.toml"
            source = pep621_snapshot()["files"][file]
            expected = pep621_snapshot(updated=True)["files"][file]
            deps = exchange(op="extract", file=file, contents=source)["Ok"]["dependencies"]
            self.assertEqual(deps, [dict(file=file, name=name, manager="pep621", datasource="pypi", current="1.0.0")
                                    for name in ("requests", "click", "pytest")])
            for before, after in [("click", "requests"), ("==", ">="), ("docs=", "test="),
                                  ("pytest==1.0.0", "pytest==1.0.9"), ("requests", "requests[security]")]:
                changed = source.replace(before, after)
                self.assertNotEqual(source, changed)
                self.assertEqual(exchange(op="extract", file=file, contents=changed), {"Err": "rejected"})
            for dep, target in [(deps[0], "1.0.8"), (deps[2], "1.0.9"), (deps[2], "1.0.0"),
                                (dict(deps[0], manager="pip_requirements"), "1.0.1")]:
                self.assertEqual(exchange(op="edit", contents=source, update=dict(dep=dep, next=target)),
                                 {"Err": "rejected"})
            for dep in [deps[0], deps[2]]:
                update = dict(dep=dep, next="1.0.1")
                source = exchange(op="edit", contents=source, update=update)["Ok"]["contents"]
                self.assertEqual(exchange(op="edit", contents=source, update=update), {"Err": "rejected"})
            self.assertEqual(source, expected)
            self.assertEqual(list(scratch.iterdir()), [])

    def test_nuget_uses_names_instead_of_upstream_xml_order_and_checks_postimage(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory) / "source"
            scratch = Path(directory) / "scratch"
            scratch.mkdir()

            def module(name, text):
                path = work / "lib" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)

            module("config/global.ts", "export const GlobalConfig={set(){}};")
            module("modules/manager/nuget/extract.ts", r"""
                export async function extractPackageFile(source) {
                  const deps=Array.from(source.matchAll(/Include="([^"]+)"(?: Version="|>\s*<Version>)([^"<]+)/g),
                    ([,depName,currentValue])=>({depName,depType:'nuget',datasource:'nuget',
                      currentValue:currentValue==='1.0.9'?'unexpected':currentValue})).reverse();
                  return {deps,lockFiles:source.includes('Locked')?['packages.lock.json']:[]};
                }
            """)
            module("modules/versioning/nuget/index.ts", r"""
                export default {getNewValue({rangeStrategy,newVersion}){
                  return rangeStrategy==='bump' && newVersion!=='1.0.8' ? newVersion : null;
                }};
            """)
            peer = Path(directory) / "peer"
            install_logger(work)
            launcher(work, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=43, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (43, 1))
                return reply["result"]

            files = nuget_snapshot()["files"]
            updated = nuget_snapshot(updated=True)["files"]
            for file, names in (("App.csproj", ["Alpha", "Retained"]), ("Directory.Packages.props", ["Beta"])):
                result = exchange(op="extract", file=file, contents=files[file])
                deps = result["Ok"]["dependencies"]
                self.assertEqual(deps, [dict(file=file, name=name, current="1.0.0",
                                             manager="nuget", datasource="nuget") for name in names])
                change = dict(op="edit", contents=files[file], update=dict(dep=deps[0], next="1.0.1"))
                self.assertEqual(exchange(**change), {"Ok": dict(op="edit", contents=updated[file])})
                self.assertEqual(exchange(**dict(change, contents=updated[file])), {"Err": "rejected"})
                for version in ("1.0.8", "1.0.9"):
                    change["update"]["next"] = version
                    self.assertEqual(exchange(**change), {"Err": "rejected"})
            text = files["App.csproj"]
            for before, after in [("Alpha", "Locked"), ("Retained", "alpha"), ("1.0.0", "$(Shared)"),
                                  ("1.0.0", "[1.0.0]"), ("Version=", "VersionOverride=")]:
                self.assertEqual(exchange(op="extract", file="App.csproj", contents=text.replace(before, after)),
                                 {"Err": "rejected"})
            files = nuget_assets_snapshot()["files"]
            expected = nuget_assets_snapshot(updated=True)["files"]
            for file, names in (("App.csproj", ["Retained", "Tools"]), ("Directory.Packages.props", ["Analyzers"])):
                reply = exchange(op="extract", file=file, contents=files[file])
                deps = reply["Ok"]["dependencies"]
                self.assertEqual([dep["name"] for dep in deps], names)
                update = dict(dep=deps[-1], next="1.0.1")
                self.assertEqual(exchange(op="edit", contents=files[file], update=update),
                                 {"Ok": dict(op="edit", contents=expected[file])})
            project = files["App.csproj"]
            for before, after in [
                ("<PrivateAssets>all", "<PrivateAssets>$(Policy)"),
                ("runtime; build", "runtime; unknown"),
                ('Include="Tools"', 'Include="Tools" Version="1.0.0"'),
                ('Include="Tools"', 'Include="Tools" Condition="true"'),
                ("<Version>", "<VersionOverride>"),
                ("\r\n", "\n"),
            ]:
                changed = project.replace(before, after, 1)
                self.assertNotEqual(project, changed)
                self.assertEqual(exchange(op="extract", file="App.csproj", contents=changed), {"Err": "rejected"})
            assets = "runtime; build; native; contentfiles; analyzers; buildtransitive"
            attributes = text.replace(' />', f' PrivateAssets="all" IncludeAssets="{assets}" />', 1)
            reply = exchange(op="extract", file="App.csproj", contents=attributes)
            self.assertEqual(len(reply["Ok"]["dependencies"]), 2)
            self.assertEqual(list(scratch.iterdir()), [])

    def test_go_floor_and_indirect_pins_keep_upstream_line_numbers(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scratch = root / "scratch"
            scratch.mkdir()
            manager = root / "lib/modules/manager/gomod"
            manager.mkdir(parents=True)
            (manager / "extract.ts").write_text(r"""
                export function extractPackageFile(text) {
                  const deps=[];
                  text.split('\n').forEach((line,lineNumber)=>{
                    if (line.startsWith('go ')) {
                      deps.push({depType:'golang',depName:'go',datasource:'golang-version',
                        currentValue:line.slice(3),managerData:{lineNumber}});
                    }
                    const m=/^(?:require |\t)(\S+) (v\S+)( \/\/ indirect)?$/.exec(line);
                    if(m) deps.push({depType:m[3]?'indirect':'require',depName:m[1],
                      currentValue:m[2],datasource:'go',managerData:{lineNumber}});
                  });
                  return {deps};
                }
            """)
            (manager / "update.ts").write_text(r"""
                export function updateDependency({fileContent,upgrade}) {
                  const lines=fileContent.split('\n'), index=upgrade.managerData.lineNumber;
                  if (!lines[index].includes(upgrade.depName)) throw Error();
                  lines[index]=lines[index].replace(upgrade.currentValue,upgrade.newValue);
                  return lines.join('\n');
                }
            """)
            peer = root / "peer"
            install_logger(root)
            launcher(root, peer)

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=77, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (77, 1))
                return reply["result"]

            text = go_mixed_snapshot()["files"]["go.mod"]
            result = exchange(op="extract", file="go.mod", contents=text)
            direct, active, held = result["Ok"]["dependencies"]
            for row, name in zip((direct, active, held), ("direct", "active", "held"), strict=True):
                self.assertEqual(row, dict(file="go.mod", name="example.org/" + name,
                                           current="v1.2.3", datasource="go", manager="gomod"))
            for dep in (active, direct):
                change = dict(dep=dep, next="v1.2.4")
                expected = text.replace(dep["name"] + " v1.2.3", dep["name"] + " v1.2.4")
                self.assertEqual(exchange(op="edit", contents=text, update=change),
                                 {"Ok": dict(op="edit", contents=expected)})
                self.assertEqual(exchange(op="edit", contents=expected, update=change), {"Err": "rejected"})
                text = expected
            self.assertIn("example.org/held v1.2.3 // indirect", text)
            for extra in ("go 1.23", "require example.org/active v1.2.5", "replace example.org/held => ./held"):
                self.assertEqual(exchange(op="extract", file="go.mod", contents=text + extra), {"Err": "rejected"})
            self.assertEqual(list(scratch.iterdir()), [])

    def test_schema_ranges_large_ids_and_invalid_frames(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            peer = root / "peer"
            npm = root / "lib/modules/manager/npm"
            extract = npm / "extract/common/package-file.ts"
            update = npm / "update/dependency/index.ts"
            extract.parent.mkdir(parents=True)
            update.parent.mkdir(parents=True)
            extract.write_text("""
                if (!globalThis.ready) console.error('logger must precede manager import');
                export function extractPackageJson(input) {
                  const deps=[];
                  for (const depType of ['dependencies','devDependencies']){
                    for (const [depName,value] of Object.entries(input[depType]??{})){
                      const d={depName,depType,currentValue:value,datasource:'npm'};
                      if(value.startsWith('npm:')){
                        const split=value.lastIndexOf('@');
                        d.npmPackageAlias=true;
                        d.packageName=value.slice(4,split);
                        d.currentValue=value.slice(split+1);
                        if(d.currentValue==='1.0.8')d.packageName='unexpected';
                      }
                      deps.push(d);
                    }
                  }
                  if(input.packageManager||input.devEngines){
                    const [depName,currentValue]=input.packageManager?.split('@')??
                      [input.devEngines.packageManager.name,input.devEngines.packageManager.version];
                    const depType=input.packageManager?'packageManager':'devEngines.packageManager';
                    const modern=depName==='yarn' && Number(currentValue.split('.')[0])>=2;
                    if(currentValue!=='4.1.8')deps.push({depName,currentValue,depType,datasource:'npm',
                      packageName:modern && currentValue!=='4.1.9'?'@yarnpkg/cli-dist':depName});
                  }
                  return {deps};
                }
            """)
            update.write_text("""
                export function updateDependency({fileContent,upgrade}) {
                  if(upgrade.npmPackageAlias){
                    const prefix='npm:'+upgrade.packageName+'@';
                    const result=fileContent.replace(prefix+upgrade.currentValue,prefix+upgrade.newValue);
                    return upgrade.newValue==='^1.0.9'?result.replace('web-ui','alternate'):result;
                  }
                  const edited=fileContent.replace(upgrade.currentValue,upgrade.newValue);
                  if(upgrade.newValue==='9.2.9')return edited.replace('warn','error');
                  return upgrade.newValue==='1.0.9' ? edited.replace('2.0.0','2.9.0') : edited;
                }
            """)
            install_logger(root)
            launcher(root, peer)
            positions = []
            self.assertEqual(verify(peer, strict=True, before=positions.append), 18)
            self.assertEqual(positions, list(range(18)))

            def run(raw):
                return subprocess.run([peer, "provider"], cwd=root, env={}, timeout=15,
                                      capture_output=True, input=raw)

            def check_edit(request, expected):
                frame = dict(id=1, min_schema=1, max_schema=1, request=request)
                response = run(json.dumps(frame).encode())
                self.assertEqual((response.returncode, response.stderr), (0, b""))
                self.assertEqual(json.loads(response.stdout), dict(schema=1, id=1, result=expected))

            file = "package.json"
            source = npm_alias_snapshot()["files"][file]
            expected = npm_alias_snapshot(updated=True)["files"][file]
            aliases = [dict(name=name, file=file, manager="npm", datasource="npm", current=value)
                       for name, value in (("@example/ui", "^1.2.3"), ("tools", "~1.2.3"))]
            check_edit(dict(op="extract", contents=source, file=file), {"Ok": dict(op="extract", dependencies=aliases)})
            for dep, target in [(dict(aliases[0], name="web-ui"), "1.3.4"), (aliases[0], "1.0.9")]:
                check_edit(dict(op="edit", contents=source, update=dict(dep=dep, next=target)), {"Err": "rejected"})
            for value in ("1.0.8", "latest", "^1.2.3 || ^2.0.0"):
                changed = source.replace("^1.2.3", value)
                check_edit(dict(op="extract", contents=changed, file=file), {"Err": "rejected"})
            duplicate = source.replace("npm:tools@~1.2.3", "npm:@example/ui@^1.2.3")
            check_edit(dict(op="edit", contents=duplicate, update=dict(dep=aliases[0], next="1.3.4")),
                       {"Err": "rejected"})
            middle = source.replace("~1.2.3", "~1.3.4")
            for before, after, dep in [(source, middle, aliases[1]), (middle, expected, aliases[0])]:
                check_edit(dict(op="edit", contents=before, update=dict(dep=dep, next="1.3.4")),
                           {"Ok": dict(op="edit", contents=after)})
            for nested, name, current, target, wrong in [
                (False, "@yarnpkg/cli-dist", "4.1.0", "4.2.0", "1.22.22"),
                (True, "pnpm", "9.1.0", "9.2.0", "9.2.9"),
            ]:
                body = npm_tool_snapshot(nested=nested)["files"][file]
                dep = dict(name=name, file=file, manager="npm", datasource="npm", current=current)
                for next_version, outcome in [(target, {"Ok": dict(op="edit", contents=body.replace(current, target))}),
                                              (wrong, {"Err": "rejected"})]:
                    check_edit(dict(op="edit", contents=body, update=dict(dep=dep, next=next_version)), outcome)
            root_tool = npm_tool_snapshot(nested=False)["files"][file]
            for value in ("yarn@4.1.8", "yarn@4.1.9", "yarn@4.1.0+sha512.dead", "npm@^1.0.0", "other@1.0.0"):
                changed = root_tool.replace("yarn@4.1.0", value)
                check_edit(dict(op="extract", contents=changed, file=file), {"Err": "rejected"})
            nested = npm_tool_snapshot(nested=True)["files"][file]
            for change in ('"onFail":"run"', '"onFail":"warn","extra":true'):
                changed = nested.replace('"onFail":"warn"', change)
                check_edit(dict(op="extract", contents=changed, file=file), {"Err": "rejected"})
            for request, expected in npm_edit_vectors():
                check_edit(request, expected)
            request, _ = next(npm_edit_vectors())
            for target in ("1.0.9", "01.2.3", "1.2.3 || 2.0.0"):
                request["update"]["next"] = target
                check_edit(request, {"Err": "rejected"})

            base = dict(id=0, min_schema=0, max_schema=65535, request=dict(op="describe"))
            reply = run(json.dumps(base).encode())
            self.assertEqual(reply.returncode, 0)
            self.assertEqual(json.loads(reply.stdout)["id"], 0)
            for record in (dict(id=True), dict(id=-1), dict(id=1 << 64), dict(id=1.0),
                           dict(min_schema=-1), dict(max_schema=65536), dict(max_schema="1"),
                           dict(request=dict(op="describe", token="synthetic")),
                           dict(request=dict(op="extract", contents="missing file")),
                           dict(credential="synthetic")):
                result = run(json.dumps(dict(base, **record)).encode())
                self.assertEqual((result.returncode, result.stdout, result.stderr), (1, b"", b""))
            raw = json.dumps(base).encode()
            for malformed in (raw.replace(b'"id":', b'"id":7,"id":'),
                              raw.replace(b'"op":', b'"op":"edit","op":'),
                              raw + b"{}", raw + b"\xff", raw.ljust((16 << 20) + 1)):
                result = run(malformed)
                self.assertEqual((result.returncode, result.stdout, result.stderr), (1, b"", b""))

    def test_pin_projection_and_scratch_scope(self):
        node = shutil.which("node")
        if not node or not Path("/usr/bin/python3").exists():
            self.skipTest("requires Node and the Linux launcher")
        if int(subprocess.check_output([node, "-p", "process.versions.node.split('.')[0]"])) < 24:
            self.skipTest("requires Node 24")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            work = root / "work"
            work.mkdir()
            scratch = root / "scratch"
            scratch.mkdir()

            def module(name, contents):
                path = work / "lib" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(contents)

            module("config/global.ts", "export const GlobalConfig={set(){}};")
            module("modules/manager/pip_requirements/extract.ts", r"""
                export function extractPackageFile(input) {
                  return {deps: input.trim().split('\n').filter(line=>!line.startsWith('#')).map(line=>{
                    const [name,currentVersion] = line.split(';')[0].trim().split('==');
                    const depName=name.split('[')[0];
                    return {depName, packageName:depName, datasource:'pypi',
                      currentVersion, currentValue:'=='+currentVersion};
                  })};
                }
            """)
            module("workers/repository/update/branch/auto-replace.ts", """
                import {writeFileSync} from 'node:fs';
                export function doAutoReplace(upgrade, source) {
                  const edited=source.replace(upgrade.currentValue,upgrade.newValue);
                  writeFileSync(process.env.RENOVO_SCRATCH+'/'+upgrade.packageFile, edited);
                  return edited;
                }
            """)
            install_logger(work)
            module("modules/manager/custom/regex/index.ts", """
                if (!globalThis.ready) throw Error('logger must precede mixed manager import');
                export function extractPackageFile(source, file, custom) {
                  const match = new RegExp(custom.matchStrings[0]).exec(source);
                  return {deps:[{...match.groups,datasource:custom.datasourceTemplate}]};
                }
            """)
            filename = "requirements.txt"
            traces = mixed_reference(work)

            def patch(snapshot):
                catalog = snapshot["releases"]
                return {filename: ("# local-tool=" + catalog["pypi:local-tool"][0] +
                                   "\nalpha==" + catalog["pypi:alpha"][0] +
                                   "\nwidget==" + catalog["pypi:widget"][0] + "\n")}

            self.assertEqual(compare_mixed_steps(traces, patch), 6)
            with self.assertRaises(ValueError):
                compare_mixed_steps(traces[:1], patch)
            with self.assertRaises(ValueError):
                compare_mixed_steps(traces, lambda _: {filename: traces[0][-1]})
            traces[1][1] += " "
            with self.assertRaises(ValueError):
                compare_mixed_steps(traces, patch)
            peer = root / "peer"

            def exchange(**request):
                frame = dict(min_schema=1, max_schema=1, id=9, request=request)
                proc = subprocess.run([peer, "provider"], cwd=scratch, env={}, check=True,
                                      timeout=15, capture_output=True, input=json.dumps(frame).encode())
                reply = json.loads(proc.stdout)
                self.assertEqual((reply["id"], reply["schema"]), (9, 1))
                return reply["result"]

            with self.assertRaises(ValueError):
                launcher(work, peer, writable="../other")
            launcher(work, peer, writable=filename)
            text = "alpha==1.0.0\nzulu==2.0.0\n"
            extracted = exchange(op="extract", file=filename, contents=text)
            dep = extracted["Ok"]["dependencies"][1]
            self.assertEqual(dep, dict(file=filename, current="2.0.0", name="zulu",
                                       datasource="pypi", manager="pip_requirements"))
            change = dict(op="edit", contents=text, update=dict(dep=dep, next="2.0.1"))
            self.assertEqual(exchange(**change), {"Ok": dict(op="edit", contents=text.replace(
                "2.0.0", "2.0.1"))})
            self.assertEqual(exchange(**dict(change, contents="zulu==2.0.2\n")), {"Err": "rejected"})
            self.assertEqual(exchange(op="extract", file=filename, contents=text+text), {"Err": "rejected"})
            source = marker_snapshot()["files"][filename]
            deps = exchange(op="extract", file=filename, contents=source)["Ok"]["dependencies"]
            self.assertEqual([d["name"] for d in deps], ["alpha", "widget"])
            # The synthetic writer changes the first matching occurrence.
            # A matching comment must never be accepted as the intended edit.
            misleading = "# ==1.2.3\r\n" + source
            self.assertEqual(exchange(op="edit", contents=misleading, update=dict(dep=deps[0], next="1.2.4")),
                             {"Err": "rejected"})
            for invalid in ("alpha== 1.2.3", "alpha==1.2.3 # --hash", "alpha==1.2.3 ; unknown"):
                self.assertEqual(exchange(op="extract", file=filename, contents=invalid), {"Err": "rejected"})
            for pin, target in zip(deps, ["1.2.4", "2.0.1"], strict=True):
                result = exchange(op="edit", contents=source, update=dict(dep=pin, next=target))
                source = result["Ok"]["contents"]
            self.assertEqual(source, marker_snapshot(updated=True)["files"][filename])
            self.assertEqual((scratch / filename).read_bytes(), source.encode())
            self.assertEqual(list(scratch.iterdir()), [scratch / filename])
            with self.assertRaises(ValueError):
                launcher(work, peer, writable="Cargo.toml", pip_policy=True)
            peer = root / "pip-policy"
            launcher(work, peer, writable=filename, pip_policy=True)
            source = mixed_pip_snapshot()["files"][filename]
            extracted = exchange(op="extract", file=filename, contents=source)
            alpha, widget = extracted["Ok"]["dependencies"]
            for pin, new in [(alpha, "1.2.4"), (widget, "2.0.1")]:
                update = dict(dep=pin, next=new)
                leaked = source.replace("7.0.0", "7.0.1")
                self.assertEqual(exchange(op="edit", contents=leaked, update=update), {"Err": "rejected"})
                expected = source.replace(pin["current"], new)
                self.assertEqual(exchange(op="edit", contents=source, update=update),
                                 {"Ok": dict(op="edit", contents=expected)})
                source = expected
            self.assertEqual((scratch / filename).read_text(), source)
            readonly = root / "readonly"
            launcher(work, readonly)
            peer = readonly
            self.assertEqual(exchange(**change), {"Err": "rejected"})

            module("modules/manager/bundler/extract.ts", r"""
                export function extractPackageFile(text, path) {
                  if(path!==undefined)throw Error('unexpected Gemfile path');
                  const deps=[];
                  const registryUrls=[];
                  let depTypes;
                  for(const [lineNumber,raw] of text.split(/\r?\n/).entries()){
                    const line=raw.trim();
                    if(!line)continue;
                    if(line.startsWith('source ')){
                      registryUrls.push(text.includes('# drift')?'https://other.invalid':line.slice(8,-1));
                      continue;
                    }
                    if(line==='end'){depTypes=undefined;continue}
                    if(line.startsWith('group ')){
                      depTypes=line.slice(7,-3).split(', :');
                      continue;
                    }
                    const [name,currentValue]=line.split(' #')[0].split(', ');
                    deps.push({depName:name.slice(5,-1), currentValue, datasource:'rubygems',
                      managerData:{lineNumber}, depTypes:line.endsWith('# drift')&&!registryUrls.length?[]:depTypes});
                  }
                  return {deps,registryUrls};
                }
            """)
            module("modules/versioning/ruby/index.ts", r"""
                export default {
                  matches: (version, pin) => pin === pin[0]+version+pin[0],
                  getNewValue: ({currentValue,newVersion}) => currentValue[0]+newVersion+currentValue[0]
                };
            """)
            gems = "gem 'rack', '1.2.3'\ngem 'rake', '2.0.0'"
            ruby = exchange(op="extract", file="Gemfile", contents=gems)
            rack, rake = ruby["Ok"]["dependencies"]
            self.assertEqual(rake, dict(file="Gemfile", current="2.0.0", name="rake",
                                        manager="bundler", datasource="rubygems"))
            edit = dict(op="edit", contents=gems, update=dict(dep=rake, next="2.0.1"))
            expected = gems.replace("2.0.0", "2.0.1")
            self.assertEqual(exchange(**edit), {"Ok": dict(op="edit", contents=expected)})
            self.assertEqual(exchange(**dict(edit, contents=expected)), {"Err": "rejected"})
            for bad in (gems + "\n" + gems, "gemspec", "gem 'rack', '~> 1.0'", "gem name, version"):
                self.assertEqual(exchange(op="extract", file="Gemfile", contents=bad), {"Err": "rejected"})
            grouped = ruby_group_snapshot()["files"]["Gemfile"]
            deps = exchange(op="extract", file="Gemfile", contents=grouped)["Ok"]["dependencies"]
            self.assertEqual([d["name"] for d in deps], ["rack", "rake", "rspec"])
            for bad in (grouped.removesuffix("end\r\n"), grouped.replace("# keep 1.2.3", "# drift"),
                        grouped.replace("group :development, :test do", "group :test, :test do"),
                        grouped.replace('"rake"', '"rake\'')):
                self.assertEqual(exchange(op="extract", file="Gemfile", contents=bad), {"Err": "rejected"})
            for dep in deps[1:]:
                result = exchange(op="edit", contents=grouped, update=dict(dep=dep, next="1.2.4"))
                grouped = result["Ok"]["contents"]
            self.assertEqual(grouped, ruby_group_snapshot(updated=True)["files"]["Gemfile"])
            projects = ruby_projects_snapshot()["files"]
            updated = ruby_projects_snapshot(updated=True)["files"]
            for path, source in projects.items():
                rows = exchange(op="extract", file=path, contents=source)["Ok"]["dependencies"]
                self.assertEqual([row["file"] for row in rows], [path] * len(rows))
                reply = exchange(op="edit", contents=source, update=dict(dep=rows[0], next="1.2.4"))
                self.assertEqual(reply["Ok"]["contents"], updated[path])
            path = "apps/web/Gemfile"
            source = projects[path]
            for invalid in (source.replace("rubygems.org", "other.invalid"),
                            source.replace("# retain", "# drift"), source + '\nsource "https://rubygems.org"',
                            source.split("\n", 1)[1], 'eval_gemfile "Gemfile"'):
                self.assertEqual(exchange(op="extract", file=path, contents=invalid), {"Err": "rejected"})
            self.assertEqual(list(scratch.iterdir()), [scratch / filename])
