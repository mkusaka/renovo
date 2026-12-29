import hashlib
import json
from pathlib import Path
from subprocess import CompletedProcess
import tempfile
import unittest
from unittest.mock import patch

from public_custom import CONFIG, PROJECT, WORKFLOW, pinned, replay


def synthetic():
    pattern = (r"# renovate: datasource=(?<datasource>\w+) depName=(?<depName>\w+)"
               r"(?: (?:lookupName|packageName)=(?<packageName>\S+))?"
               r"(?: versioning=(?<versioning>\S+))?(?: extractVersion=(?<extractVersion>\S+))?"
               r"(?: registryUrl=(?<registryUrl>\S+))?\s+DEMO_VERSION: \"(?<currentValue>[\d.]+)\"")
    manager = dict(customType="regex", managerFilePatterns=[WORKFLOW], matchStrings=[pattern])
    return {CONFIG: json.dumps(dict(customManagers=[manager], extends=["unused"])),
            WORKFLOW: "name: Synthetic\r\n"}


class PublicCustom(unittest.TestCase):
    def test_both_pinned_inputs_are_required(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            files = synthetic()
            hashes = {name: hashlib.sha256(data.encode()).hexdigest()
                      for name, data in files.items()}
            inventory = {PROJECT: {"files": hashes}}
            for name, data in files.items():
                path = root / PROJECT / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data.encode())
            self.assertEqual(pinned(root, inventory), files)
            for name, data in files.items():
                path = root / PROJECT / name
                path.write_bytes(data.encode() + b" ")
                with self.assertRaises(ValueError):
                    pinned(root, inventory)
                path.write_bytes(data.encode())

    def simulate(self, fault=""):
        files = synthetic()

        def run(args, **kwargs):
            self.assertEqual(kwargs["env"], {})
            self.assertTrue(Path(kwargs["cwd"]).is_dir())
            command, payload = args[1], json.loads(kwargs["input"])
            if command == "migrate":
                self.assertEqual(payload, json.loads(files[CONFIG]))
                return CompletedProcess(args, 0, kwargs["input"], b"")
            policy = json.loads(payload["config"])
            self.assertEqual(set(policy), {"enabledManagers", "customManagers"})
            self.assertEqual(policy["enabledManagers"], ["custom.regex"])
            source = payload["files"][WORKFLOW]
            dep = dict(manager="custom.regex", current="1.2.3", file=WORKFLOW,
                       name="tool", datasource="npm")
            if command == "extract":
                count = source.count("# renovate:")
                if count == 2:
                    error = b"unexpected" if fault == "error" else b"renovo: custom extraction failed\n"
                    return CompletedProcess(args, 1, b"partial" if fault == "partial" else b"", error)
                response = [dep] if count or fault == "baseline" else []
            elif command == "patch":
                self.assertEqual(args[2:], ["npm:tool"])
                response = {WORKFLOW: source.replace("1.2.3", "1.2.4") + (" " if fault == "edit" else "")}
            else:
                self.assertEqual(command, "plan")
                self.assertIn("1.2.4", source)
                response = dict(groups=[], warnings=[], dependencies=int(fault != "missing"))
            return CompletedProcess(args, 0, json.dumps(response).encode(), b"")

        with patch("public_custom.subprocess.run", side_effect=run):
            return replay("unused", files)

    def test_isolated_replay(self):
        self.assertEqual(self.simulate(), dict(baseline=0, patched=3, held=4))

    def test_wrong_failures_and_incomplete_replays_are_rejected(self):
        for fault in ("baseline", "error", "partial", "edit", "missing"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.simulate(fault)
