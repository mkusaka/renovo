"""Exercise the actual wire bridge against local synthetic manager functions."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from renovate_peer import launcher


class PipPeer(unittest.TestCase):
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
                  return {deps: input.trim().split('\n').map(line=>{
                    const [depName,currentVersion] = line.split('==');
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
            filename = "requirements.txt"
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
            self.assertEqual(list(scratch.iterdir()), [scratch / filename])
            readonly = root / "readonly"
            launcher(work, readonly)
            peer = readonly
            self.assertEqual(exchange(**change), {"Err": "rejected"})
