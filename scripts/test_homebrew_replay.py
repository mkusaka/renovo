import json
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import homebrew_replay as replay


def example(version, offset):
    rows = ["opaque header", f'  version "{version}"']
    for n, target in enumerate(replay.TARGETS):
        location = (f"https://github.com/mkusaka/gtok/releases/download/v{version}/"
                    f"gtok_{version}_{target}.tar.gz")
        rows.extend([f'      url "{location}"', f'      sha256 "{n + offset:064x}"'])
    return "\n".join(rows) + "\nopaque footer\n"


class FormulaHistory(unittest.TestCase):
    def test_exact_transition_only(self):
        before, after = example("0.0.4", 1), example("0.0.5", 5)
        self.assertEqual(replay.compare(before, after), 9)
        for change in [
            after + "extra",
            after.replace("opaque footer", "modified"),
            after.replace("linux_arm64", "linux_amd64"),
            after.replace("github.com", "example.invalid"),
            after.replace("v0.0.5", "v0.0.4", 1),
            after.replace(f"{5:064x}", f"{1:064x}"),
            after.replace(f"{5:064x}", f"{6:064x}"),
            after.replace("sha256", "sha1", 1),
            after + '  version "0.0.5"\n',
        ]:
            with self.assertRaises(ValueError):
                replay.compare(before, change)

    def test_read_only_cli_holds_unverified_edits(self):
        for groups in ([], [{"name": "unexpected"}]):
            plan = json.dumps(dict(groups=groups, dependencies=0, warnings=[])).encode()
            with patch("homebrew_replay.subprocess.run", side_effect=[
                SimpleNamespace(stdout=b"[]"), SimpleNamespace(stdout=plan),
            ]) as run:
                if groups:
                    with self.assertRaises(ValueError):
                        replay.check_cli("renovo", "synthetic")
                else:
                    replay.check_cli("renovo", "synthetic")
                self.assertEqual([call.args[0] for call in run.call_args_list],
                                 [["renovo", "extract"], ["renovo", "plan"]])
                self.assertTrue(all(call.kwargs["env"] == {} for call in run.call_args_list))
