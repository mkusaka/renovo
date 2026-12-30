import hashlib
import json
from subprocess import CompletedProcess
from unittest import TestCase
from unittest.mock import patch

import public_yarn_graph as yarn


class PublicYarnGraph(TestCase):
    def test_complete_head_hashes_and_single_descriptor(self):
        manifest = '{"prettier": "^2.3.0"}'
        lock = "header\n\nprettier@^2.3.0:\n  old\n\nother"
        files = {"package.json": manifest, "yarn.lock": lock}
        replacement = "prettier@^3.1.0:\n  new"
        expected = lock.replace("prettier@^2.3.0:\n  old", replacement)
        updated = manifest.replace("2.3.0", "3.1.0")
        case = (*yarn.MAJORS[0][:-1], hashlib.sha256(updated.encode()).hexdigest())
        with patch.dict(yarn.LEAVES, {34: (replacement, hashlib.sha256(expected.encode()).hexdigest())}):
            self.assertEqual(yarn.proposal(files, case), (updated, expected))
            for key, value in (("package.json", manifest + " "), ("yarn.lock", lock + " "),
                               ("yarn.lock", lock + "\n\nprettier@^2.3.0:\n  old")):
                with self.assertRaises(ValueError):
                    yarn.proposal({**files, key: value}, case)

    def test_crossed_pairs_need_specific_graph_refusal(self):
        denial = b"renovo: invalid or unsupported Yarn Classic graph\n"
        with patch.object(yarn.subprocess, "run") as run:
            run.return_value = CompletedProcess([], 1, b"", denial)
            yarn.verify("unused", ".", "a", "b", accepted=False)
            for code, out, err in ((1, b"", b"other"), (-9, b"", denial), (1, b"partial", denial),
                                   (0, json.dumps(yarn.EXPECTED).encode(), b"")):
                run.return_value = CompletedProcess([], code, out, err)
                with self.assertRaises(ValueError):
                    yarn.verify("unused", ".", "a", "b", accepted=False)
            yarn.verify("unused", ".", "a", "b", accepted=True)
