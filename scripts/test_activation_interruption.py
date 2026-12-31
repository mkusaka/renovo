"""Exercise a real process exit during recovery of a staged candidate."""
import errno
import hashlib
import os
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


INTERRUPT_STAGING = """
import os
from pathlib import Path
import sys
from unittest.mock import patch

from activate import switch

operation = sys.argv[3]
original = getattr(os, operation)

def stop(*args, **kwargs):
    original(*args, **kwargs)
    os._exit(72)

with patch("activate.os." + operation, side_effect=stop):
    switch(Path(sys.argv[1]), sys.argv[2], b"x" * 131073)
"""


LIMIT_STAGING = """
from contextlib import nullcontext
import errno
from pathlib import Path
import resource
import signal
import sys
from unittest.mock import patch
from activate import switch

root, previous, mode = sys.argv[1:]
fallback = patch("activate.open_unnamed", side_effect=OSError(errno.EOPNOTSUPP, "unsupported"))
signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
resource.setrlimit(resource.RLIMIT_FSIZE, (8192, 8192))
with fallback if mode == "named" else nullcontext():
    try:
        switch(Path(root), previous, b"x" * 131073)
    except OSError as error:
        if error.errno != errno.EFBIG:
            raise
    else:
        raise AssertionError("write unexpectedly completed")
"""


class ActivationInterruption(unittest.TestCase):
    def test_kernel_write_limit_keeps_selection_and_permits_retry(self):
        for mode in ("native", "named"):
            with self.subTest(mode=mode), TemporaryDirectory() as directory:
                root = Path(directory)
                previous = switch(root, "empty", b"first")["current"]
                child = subprocess.run(
                    [sys.executable, "-B", "-c", LIMIT_STAGING, directory, previous, mode],
                    cwd=Path(__file__).resolve().parent, capture_output=True, timeout=15,
                )
                self.assertEqual(child.returncode, 0, child.stderr)
                self.assertEqual((child.stdout, child.stderr), (b"", b""))
                self.assertEqual(current(root), previous)
                self.assertEqual(set(os.listdir(root)), {"current", previous})
                candidate = b"x" * 131073
                digest = hashlib.sha256(candidate).hexdigest()
                self.assertEqual(switch(root, previous, candidate)["current"], digest)
                self.assertEqual(switch(root, digest, b"first")["current"], previous)

    def test_unnamed_staging_survives_process_exit_without_stray_names(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            try:
                os.close(os.open(root, os.O_TMPFILE | os.O_WRONLY, 0o500))
            except OSError as error:
                if error.errno in (errno.EOPNOTSUPP, errno.EISDIR, errno.EINVAL):
                    self.skipTest("filesystem lacks unnamed temporary files")
                raise
            previous = switch(root, "empty", b"first")["current"]
            candidate = b"x" * 131073
            selected = hashlib.sha256(candidate).hexdigest()
            names = {"current", previous}
            for operation in ("fsync", "fsync", "link"):
                child = subprocess.run(
                    [sys.executable, "-B", "-c", INTERRUPT_STAGING, str(root),
                     previous, operation], cwd=Path(__file__).resolve().parent,
                    capture_output=True, timeout=15,
                )
                self.assertEqual(child.returncode, 72, child.stderr)
                self.assertEqual(current(root), previous)
                if operation == "link":
                    names.add(selected)
                    self.assertEqual((root / selected).stat().st_nlink, 1)
                    self.assertEqual((root / selected).read_bytes(), candidate)
                self.assertEqual(set(os.listdir(root)), names)
            self.assertEqual(switch(root, previous, candidate)["current"], selected)
            self.assertEqual(switch(root, selected, b"first")["current"], previous)

    def test_failed_private_staging_does_not_fall_back_on_permission_or_space_errors(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            for code in (errno.EACCES, errno.ENOSPC, errno.EIO):
                with patch("activate.open_unnamed", side_effect=OSError(code, "failed")):
                    with self.assertRaises(OSError) as caught:
                        switch(root, "empty", b"candidate")
                self.assertEqual(caught.exception.errno, code)
                self.assertEqual(os.listdir(root), [])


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
