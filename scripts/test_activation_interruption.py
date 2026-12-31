"""Exercise a real process exit during recovery of a staged candidate."""
import hashlib
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from activate import current, switch


INTERRUPT_RECOVERY = """
import os
from pathlib import Path
import sys
from unittest.mock import patch

from activate import current, switch

root = Path(sys.argv[1])
previous, selected, staging_name = sys.argv[2:]

def stop_before_sync(fd):
    assert os.path.samestat(os.fstat(fd), root.stat())
    assert not (root / staging_name).exists()
    assert (root / selected).stat().st_nlink == 1
    assert current(root) == previous
    os._exit(71)

with patch("activate.os.fsync", side_effect=stop_before_sync):
    switch(root, previous, b"second")
raise AssertionError("the recovery sync was not reached")
"""


class ActivationInterruption(unittest.TestCase):
    def test_process_exit_after_removing_staging_link_preserves_selection(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            previous = switch(root, "empty", b"first")["current"]
            candidate = b"second"
            selected = hashlib.sha256(candidate).hexdigest()
            target = root / selected
            staging = root / ("staging-" + "a" * 32)
            target.write_bytes(candidate)
            target.chmod(0o500)
            staging.hardlink_to(target)
            self.assertEqual(target.stat().st_nlink, 2)

            child = subprocess.run(
                [sys.executable, "-B", "-c", INTERRUPT_RECOVERY, str(root),
                 previous, selected, staging.name],
                cwd=Path(__file__).resolve().parent, capture_output=True, timeout=15,
            )
            self.assertEqual(child.returncode, 71, child.stderr)
            self.assertEqual(child.stdout, b"")
            self.assertEqual(child.stderr, b"")
            self.assertEqual(current(root), previous)
            self.assertEqual((root / previous).read_bytes(), b"first")
            self.assertEqual(target.read_bytes(), candidate)
            self.assertEqual(target.stat().st_nlink, 1)
            self.assertFalse(staging.exists())
            self.assertFalse(list(root.glob("pending-*")))

            self.assertEqual(switch(root, previous, candidate),
                             {"previous": previous, "current": selected})
            self.assertEqual(current(root), selected)
            with patch("activate.os.replace", side_effect=AssertionError("unexpected rename")):
                self.assertEqual(switch(root, selected, candidate),
                                 {"previous": selected, "current": selected})


if __name__ == "__main__":
    unittest.main()
