import hashlib
import json
from subprocess import CompletedProcess
from unittest import TestCase
from unittest.mock import patch

from public_history_npm import MAJORS, check_major


class MajorProposals(TestCase):
    def exercise(self, case, *, extra="", drift=False, repeated=False):
        number, head, name, current, target, _ = case
        package = dict(dependencies={name: current},
                       devDependencies={str(i): "^1.0.0" for i in range(13)})
        original = json.dumps(package)
        package["dependencies"][name] = target
        after = json.dumps(package)
        digest = hashlib.sha256(after.encode()).hexdigest()
        dep = dict(name=name, current=current, manager="npm", datasource="npm", file="package.json")
        job = dict(manager="npm", updates=[dict(dep=dict(dep, file="other" if drift else "package.json"), next=target)])
        empty = dict(schema=1, dependencies=14, warnings=[], groups=[])
        label = f"npm:{name} (major)"
        plan = dict(empty, groups=[dict(name=label, jobs=[job])])
        outputs = [plan, {"package.json": after + extra}, plan if repeated else empty]
        with patch("public_history_npm.subprocess.run", side_effect=[
                CompletedProcess([], 0, json.dumps(row).encode(), b"") for row in outputs]) as run:
            check_major("unused", original, (number, head, name, current, target, digest))
        self.assertEqual([call.args[0][1:] for call in run.call_args_list], [["plan"], ["patch", label], ["plan"]])
        first, _, last = [json.loads(call.kwargs["input"]) for call in run.call_args_list]
        self.assertEqual(first["releases"], last["releases"])
        self.assertEqual(len(first["releases"]), 14)
        self.assertEqual(first["releases"]["npm:" + name], [current[1:], target[1:]])
        self.assertEqual(last["files"], {"package.json": after})

    def test_two_runtime_and_development_ranges_with_competing_heads(self):
        self.assertEqual([case[0] for case in MAJORS], [34, 35, 38, 40])
        for case in MAJORS:
            self.exercise(case)

    def test_reject_changed_identity_byte_drift_and_repeat(self):
        for change in (dict(extra=" "), dict(drift=True), dict(repeated=True)):
            with self.assertRaises(ValueError):
                self.exercise(MAJORS[0], **change)
