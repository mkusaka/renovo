"""Exercise the public plan probe with a synthetic runner descriptor."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import unittest

PROBE = Path(__file__).with_name("public_plan_probe.py")


@unittest.skipUnless(sys.platform == "linux", "Linux runner")
class PublicProbe(unittest.TestCase):
    def test_closes_runner_handles_and_forwards_only_clean_success(self):
        with tempfile.TemporaryDirectory() as root, tempfile.TemporaryFile() as extra:
            program = Path(root) / "probe"
            descriptor = extra.fileno()
            program.write_text(f"""#!/usr/bin/python3 -I
import os, sys
assert 'SYNTHETIC_RUNNER' not in os.environ
assert sys.argv[1:] == ['plan-public']
try:
    os.fstat({descriptor})
except OSError:
    pass
else:
    raise RuntimeError()
data = sys.stdin.buffer.read()
if data == b'warn':
    print('diagnostic', file=sys.stderr)
if data == b'fail':
    print('untrusted output')
    sys.exit(1)
sys.stdout.buffer.write(data)
""")
            program.chmod(0o700)
            for body in (b'{}', b'fail', b'warn', b'', b'x' * 16385):
                result = subprocess.run([sys.executable, "-IB", PROBE, program],
                                        env={"SYNTHETIC_RUNNER": "1"}, pass_fds=(descriptor,),
                                        input=body, capture_output=True, timeout=30)
                if body == b'{}':
                    self.assertEqual((result.returncode, result.stdout, result.stderr), (0, body, b''))
                else:
                    self.assertEqual((result.returncode, result.stdout, result.stderr),
                                     (1, b'', b'Isolated public plan probe failed\n'))
