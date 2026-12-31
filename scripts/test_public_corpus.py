import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from subprocess import CompletedProcess

from public_corpus import GO_ARTIFACT_HOLD, PROVIDER_HOLD, probes, read_files, replay


class PublicCorpus(unittest.TestCase):
    def test_pinned_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            file = root / "go.mod"
            file.write_bytes(b"module demo\r\n")
            case = {"go.mod": hashlib.sha256(file.read_bytes()).hexdigest()}
            self.assertEqual(read_files(root, case), {"go.mod": "module demo\r\n"})
            file.write_bytes(b"module demo\n")
            with self.assertRaises(ValueError):
                read_files(root, case)

    def test_missing_probe_does_not_remove_pseudo_version(self):
        pin = "v0.0.0-20240101000000-0123456789ab"
        deps = [dict(manager=m, datasource=d, name="demo", current=v)
                for m, d, v in [("gomod", "go", pin), ("npm", "npm", "^1.2.3"),
                                ("github-actions", "github-tags", "v4"),
                                ("bundler", "rubygems", "~> 3.4")]]
        self.assertEqual(probes(deps), {"go:demo": [pin], "npm:demo": ["1.2.3", "1.2.4"],
                                        "github-tags:demo": ["v4", "v5"],
                                        "rubygems:demo": ["3.4", "4.0.0"]})

    def test_unrelated_failure_is_not_an_unsupported_config(self):
        with patch("public_corpus.subprocess.run", side_effect=[
                CompletedProcess([], 0, b"[]"), CompletedProcess([], 1, b"", b"unexpected")]):
            with self.assertRaises(ValueError):
                replay("unused", {"renovate.json5": "{}"})

    def guarded_go_fixture(self, tamper=None):
        files = {"go.mod": "module demo\n\ngo 1.25.0\n", "go.sum": "pinned checksums\n"}
        go = dict(file="go.mod", manager="gomod", datasource="golang-version", name="go", current="1.25.0")
        module = dict(file="go.mod", manager="gomod", datasource="go", name="example.invalid/demo",
                      current="v1.2.3")

        def group(name, dep, next_version):
            return {"name": name, "checked_files": ["go.mod"], "jobs": [{
                "manager": "gomod", "workspace": ".", "updates": [{"dep": dep, "next": next_version}],
            }]}

        held = group("go:example.invalid/demo", module, "v1.2.4")
        editable = group("golang-version:go", go, "1.25.1")
        full = {"schema": 1, "dependencies": 2, "groups": [held, editable], "warnings": []}
        safe = {**full, "groups": [editable]}
        report = {"schema": 1, "manifests": 2, "dependencies": 2, "groups": 1, "edits": 1,
                  "custom_dependencies": 0}
        full_bytes = json.dumps(full).encode()
        digest = hashlib.sha256(full_bytes).hexdigest()
        calls = []

        def result(args, code=0, payload=None, stderr=b""):
            return CompletedProcess(args, code, b"" if payload is None else json.dumps(payload).encode(),
                                    stderr)

        def command(args, **kwargs):
            snapshot = json.loads(kwargs["input"])
            self.assertEqual(snapshot["files"], files)
            call = args[1]
            calls.append(call)
            key = "go:example.invalid/demo"
            is_full = "v1.2.4" in snapshot["releases"].get(key, [])
            if call == "extract":
                return result(args, payload=[go, module])
            if call == "plan":
                if not is_full:
                    self.assertEqual(snapshot["releases"][key], ["v1.2.3"])
                    self.assertIn("1.25.1", snapshot["releases"]["golang-version:go"])
                return result(args, payload=full if is_full or tamper == "safe-plan" else safe)
            if call == "check-provider":
                if is_full:
                    if tamper == "full-audit":
                        return result(args, payload=report)
                    return result(args, code=1, stderr=PROVIDER_HOLD)
                if tamper == "safe-audit":
                    return result(args, payload={**report, "edits": 0})
                return result(args, payload=report)
            self.assertEqual(call, "patch")
            if args[2] == held["name"]:
                if tamper == "hold-output":
                    return result(args, code=1, payload={"go.mod": "unverified"}, stderr=GO_ARTIFACT_HOLD)
                return result(args, code=1, stderr=b"unexpected" if tamper == "hold-status" else GO_ARTIFACT_HOLD)
            self.assertEqual(args[2], editable["name"])
            patch_value = {"go.mod": files["go.mod"].replace("1.25.0", "1.25.1")}
            if tamper == "toolchain-patch":
                patch_value["go.sum"] = "changed"
            return result(args, payload=patch_value)

        with patch("public_corpus.subprocess.run", side_effect=command):
            observed = replay("unused", files.copy(), go_plan_sha256="0" * 64 if tamper == "plan-digest" else digest)
        self.assertEqual(calls, ["extract", "plan", "check-provider", "patch", "patch", "plan", "check-provider"])
        return observed

    def test_guarded_go_replay_requires_exact_plan_holds_and_positive_toolchain_audit(self):
        self.assertEqual(self.guarded_go_fixture(),
                         {"config_accepted": None, "extracted": 2, "groups": 2,
                          "patched": 1, "held": 1, "warnings": 0})

    def test_guarded_go_replay_rejects_any_changed_plan_hold_or_audit(self):
        for tamper in ["plan-digest", "full-audit", "hold-output", "hold-status",
                       "toolchain-patch", "safe-plan", "safe-audit"]:
            with self.subTest(tamper=tamper), self.assertRaises(ValueError):
                self.guarded_go_fixture(tamper)

    def test_reviewed_companion_replay_requires_positive_peer_audit_and_all_patch_holds(self):
        from public_corpus import REVIEWED_ARTIFACT_HOLD
        for manifest, lock, manager, datasource in [
                ("Cargo.toml", "Cargo.lock", "cargo", "crate"),
                ("Gemfile", "Gemfile.lock", "bundler", "rubygems")]:
            files = {manifest: "fixture", lock: "lock fixture"}
            dep = dict(file=manifest, manager=manager, datasource=datasource, name="demo", current="1.2.3")
            groups = [{"name": "demo", "checked_files": [manifest], "jobs": [{
                "manager": manager, "workspace": ".", "updates": [{"dep": dep, "next": "1.2.4"}],
            }]}]
            plan = {"warnings": [], "groups": groups}
            digest = hashlib.sha256(json.dumps(plan).encode()).hexdigest()
            audit = {"schema": 1, "manifests": 2, "dependencies": 1, "groups": 1, "edits": 1,
                     "custom_dependencies": 0}
            for fault in [None, "peer-failure", "peer-drift", "ordinary-success", "ordinary-output",
                          "wrong-hold", "plan-drift"]:
                with self.subTest(manager=manager, fault=fault):
                    calls = []

                    def command(args, **kwargs):
                        self.assertEqual(json.loads(kwargs["input"])["files"], files)
                        call = args[1]
                        calls.append(call)
                        if call == "extract":
                            payload = [dep]
                        elif call == "plan":
                            payload = plan if fault != "plan-drift" else {**plan, "extra": 1}
                        elif call == "check-provider":
                            if fault == "peer-failure":
                                return CompletedProcess(args, 1, b"", PROVIDER_HOLD)
                            payload = audit if fault != "peer-drift" else {**audit, "edits": 0}
                        else:
                            self.assertEqual(call, "patch")
                            if fault == "ordinary-success":
                                return CompletedProcess(args, 0, b"{}")
                            return CompletedProcess(args, 1, b"{}" if fault == "ordinary-output" else b"",
                                                    b"unexpected" if fault == "wrong-hold" else REVIEWED_ARTIFACT_HOLD)
                        return CompletedProcess(args, 0, json.dumps(payload).encode())

                    with patch("public_corpus.subprocess.run", side_effect=command):
                        if fault is None:
                            self.assertEqual(replay("unused", files.copy(), reviewed_plan_sha256=digest),
                                             dict(extracted=1, config_accepted=None, groups=1,
                                                  patched=0, held=1, warnings=0))
                            self.assertEqual(calls, ["extract", "plan", "check-provider", "patch"])
                        else:
                            with self.assertRaises(ValueError):
                                replay("unused", files.copy(), reviewed_plan_sha256=digest)
