from subprocess import CompletedProcess
from unittest import TestCase
from unittest.mock import patch
import json

from public_history import check, check_modi


class History(TestCase):
    def test_modi_checks_ordered_historical_patches_and_dependency_groups(self):
        path = "go.mod"
        module = "github.com/go-git/go-git/v5"
        before = {path: f"module test.invalid/modi\ngo 1.26.0\ntoolchain go1.27.4\nrequire {module} v5.19.4\n"
                        "require github.com/skeema/knownhosts v1.3.1 // indirect\n"
                        "require golang.org/x/crypto v0.59.0 // indirect\n"
                        "require golang.org/x/net v0.62.0 // indirect\n"}
        middle = {path: before[path].replace("1.27.4", "1.27.5")}
        after = {path: middle[path].replace("v5.19.4", "v5.19.5")
                 .replace("v0.59.0", "v0.60.0").replace("v0.62.0", "v0.64.0")}

        def group(name, source, versions):
            updates = [dict(dep=dict(file=path, name=dependency, datasource=source,
                                     manager="gomod", current=current), next=target)
                       for dependency, current, target in versions]
            return dict(name=name, checked_files=[path],
                        jobs=[dict(manager="gomod", workspace=".", updates=updates)])

        def report(*groups):
            return dict(schema=1, warnings=[], groups=list(groups))

        module_group = group("module", "go", [
            (module, "v5.19.4", "v5.19.5"),
            ("golang.org/x/crypto", "v0.59.0", "v0.60.0"),
            ("golang.org/x/net", "v0.62.0", "v0.64.0"),
        ])
        toolchain_group = group("toolchain", "golang-version", [("go", "1.27.4", "1.27.5")])
        responses = [report(module_group, toolchain_group), middle, report(module_group), after, report()]
        with patch("public_history.subprocess.run", side_effect=[
                CompletedProcess([], 0, json.dumps(item).encode(), b"") for item in responses]) as run:
            check_modi("unused", before, middle, after)
        self.assertEqual([call.args[0][1:] for call in run.call_args_list],
                         [["plan"], ["patch", "toolchain"], ["plan"], ["patch", "module"], ["plan"]])
        inputs = [json.loads(call.kwargs["input"]) for call in run.call_args_list]
        self.assertEqual([row["files"] for row in inputs], [before, before, middle, middle, after])
        self.assertTrue(all(row["releases"] == {
            f"go:{module}": ["v5.19.4", "v5.19.5"],
            "go:github.com/skeema/knownhosts": ["v1.3.1", "v1.3.2"],
            "go:golang.org/x/crypto": ["v0.59.0", "v0.60.0"],
            "go:golang.org/x/net": ["v0.62.0", "v0.64.0"],
            "golang-version:go": ["1.27.4", "1.27.5"],
        } for row in inputs))
        with patch("public_history.subprocess.run", return_value=CompletedProcess(
                [], 0, json.dumps(report(dict(module_group, name="wrong group"), toolchain_group)).encode(), b"")):
            with self.assertRaises(ValueError):
                check_modi("unused", before, middle, after)
        unexpected = group("unexpected", "go", [("github.com/skeema/knownhosts", "v1.3.1", "v1.3.2")])
        with patch("public_history.subprocess.run", return_value=CompletedProcess(
                [], 0, json.dumps(report(module_group, toolchain_group, unexpected)).encode(), b"")):
            with self.assertRaises(ValueError):
                check_modi("unused", before, middle, after)

    def replay(self, patch_value, second):
        before = {"go.mod": "toolchain go1.27.2\r\n"}
        after = {"go.mod": "toolchain go1.27.3\r\n"}
        results = [[{"datasource": "golang-version", "name": "go", "current": "1.27.2"}],
                   {"warnings": [], "groups": [{"name": "go"}]}, patch_value, second]
        with patch("public_history.subprocess.run", side_effect=[
                CompletedProcess([], 0, json.dumps(item).encode()) for item in results]):
            check("unused", before, after)

    def test_whole_file_and_idempotence(self):
        updated = {"go.mod": "toolchain go1.27.3\r\n"}
        empty = {"warnings": [], "groups": []}
        self.replay(updated, empty)
        with self.assertRaises(ValueError):
            self.replay({"go.mod": "toolchain go1.27.3\n"}, empty)
        with self.assertRaises(ValueError):
            self.replay(updated, {"warnings": [], "groups": [{"name": "go"}]})
