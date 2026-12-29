from subprocess import CompletedProcess
from unittest import TestCase
from unittest.mock import patch
import json

from public_history import check


class History(TestCase):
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
