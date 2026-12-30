import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import go_versioning_oracle as oracle


CORPUS = Path("synthetic-corpus")
MANIFESTS = {
    "gtok": "module example.invalid/gtok\nrequire github.com/creack/pty v1.1.24\n",
    "modi": "module example.invalid/modi\nrequire github.com/go-git/go-git/v5 v5.19.5\n",
    "trending": "module example.invalid/trending\nrequire github.com/mmcdole/gofeed/v2 v2.0.1\n",
}


class GoVersioning(unittest.TestCase):
    def setUp(self):
        files = patch.object(oracle, "read_files",
                             side_effect=lambda directory, _: {"go.mod": MANIFESTS[directory.name]})
        self.read_files = files.start()
        self.addCleanup(files.stop)
        inventory = patch.object(oracle, "INVENTORY")
        source = inventory.start()
        self.addCleanup(inventory.stop)
        source.read_bytes.return_value = json.dumps({
            project: {"files": {"go.mod": f"{i:064x}"}} for i, project in enumerate(MANIFESTS, 1)
        }).encode()

    def test_reads_frozen_public_requirements(self):
        cases = list(oracle.controls(CORPUS))
        self.assertEqual(len(cases), 6)
        self.assertEqual(len({module for module, _, _ in cases}), 3)
        self.assertEqual(sum(current == target for _, current, target in cases), 3)
        self.assertEqual([call.args for call in self.read_files.call_args_list], [
            (CORPUS / project, {"go.mod": f"{i:064x}"}) for i, project in enumerate(MANIFESTS, 1)
        ])

    @patch("go_versioning_oracle.subprocess.run")
    @patch("go_versioning_oracle.verify")
    def test_reference_uses_pinned_versioning(self, verify, process):
        inputs = [dict(current=current, target=target) for _, current, target in oracle.controls(CORPUS)]
        values = [row["target"] for row in inputs]
        process.return_value = SimpleNamespace(stderr=b"", stdout=json.dumps({"values": values}).encode())
        self.assertEqual(oracle.capture(Path("reviewed"), inputs), values)
        verify.assert_called_once_with(Path("reviewed"))
        self.assertIn("api.getNewValue", process.call_args.args[0][-1])
        self.assertEqual(json.loads(process.call_args.kwargs["input"]), inputs)
        process.return_value.stdout = b'{"values":[]}'
        with self.assertRaises(ValueError):
            oracle.capture(Path("reviewed"), inputs)

    @patch("go_versioning_oracle.subprocess.run")
    def test_candidate_keeps_v_prefix_and_matches_exact_module(self, process):
        module, current, target = oracle.CONTROLS["modi"]
        dep = dict(manager="gomod", datasource="go", file="go.mod", name=module, current=current)
        job = dict(manager="gomod", workspace=".", updates=[dict(dep=dep, next=target)])
        group = dict(name="group", checked_files=["go.mod"], jobs=[job])
        process.return_value = SimpleNamespace(
            stderr=b"", stdout=json.dumps(dict(schema=1, dependencies=1, warnings=[], groups=[group])).encode()
        )
        self.assertEqual(oracle.compare("candidate", module, current, target, target), 1)
        request = json.loads(process.call_args.kwargs["input"])
        self.assertEqual(request["releases"], {f"go:{module}": [target]})
        self.assertIn(f"require {module} {current}", request["files"]["go.mod"])
        with self.assertRaises(ValueError):
            oracle.compare("candidate", module, current, target, target.removeprefix("v"))
        process.return_value.stdout = b'{"schema":1,"dependencies":1,"warnings":[],"groups":[]}'
        self.assertEqual(oracle.compare("candidate", module, current, current, current), 0)
