import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import abi


def header(machine, kind=3):
    return b"\x7fELF\x02\x01\x01" + bytes(9) + kind.to_bytes(2, "little") + machine.to_bytes(2, "little")


NEEDS = b"""Version symbols section '.gnu.version' contains 4 entries:
  0x0010: Name: GLIBC_9.99 Flags: none Version: 1
Version needs section '.gnu.version_r' contains 2 entries:
  000000: Version: 1  File: libc.so.6  Cnt: 3
  0x0010:   Name: GLIBC_2.9  Flags: none  Version: 2
  0x0020:   Name: GLIBC_2.10  Flags: none  Version: 3
  0x0030:   Name: GLIBC_2.10.1  Flags: none  Version: 4
  0x0040: Version: 1  File: libstdc++.so.6  Cnt: 1
  0x0050:   Name: GLIBCXX_3.4  Flags: none  Version: 5
Version definition section '.gnu.version_d' contains 1 entry:
  0x0060:   Name: GLIBC_9.99  Flags: none  Version: 6
"""


class Requirements(unittest.TestCase):
    def test_only_requirements_in_numeric_order(self):
        self.assertEqual(abi.requirements(NEEDS)["glibc_max"], "2.10.1")
        for malformed in [b"", NEEDS * 2, NEEDS.replace(b"GLIBC_", b"GCC_"),
                          NEEDS.replace(b"GLIBC_2.10.1", b"GLIBC_PRIVATE"),
                          NEEDS.replace(b"Cnt: 3", b"Cnt: 4"),
                          NEEDS.partition(b"0x0030")[0], b"readelf: warning\n" + NEEDS]:
            with self.assertRaises(ValueError):
                abi.requirements(malformed)

    def test_feature_markers_are_separate_from_numeric_requirements(self):
        feature = NEEDS.replace(b"GLIBC_2.9", b"GLIBC_ABI_DT_RELR")
        self.assertEqual(abi.requirements(feature), {"glibc_max":"2.10.1","requires_dt_relr":True})
        for marker in (b"GLIBC_PRIVATE", b"GLIBC_ABI_DT_RELR_BAD", b"GLIBC_ABI_OTHER"):
            with self.assertRaises(ValueError):
                abi.requirements(feature.replace(b"GLIBC_2.10.1", marker))
        with self.assertRaises(ValueError):
            abi.requirements(feature.replace(b"GLIBC_2.10", b"OTHER_2.10"))

    def test_supported_architectures_and_file_types(self):
        self.assertEqual(abi.machine(header(62, 2)), "x86_64")
        self.assertEqual(abi.machine(header(183)), "aarch64")
        for bad in [header(0), header(62, 1), header(62)[:15],
                    header(62).replace(b"ELF\x02\x01", b"ELF\x02\x02")]:
            with self.assertRaises((ValueError, KeyError)):
                abi.machine(bad)

    @unittest.skipUnless(sys.platform == "linux", "Linux descriptor contract")
    def test_reject_paths_and_redact_process_diagnostics(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "private-synthetic-path"
            path.write_bytes(header(62) + bytes(64))
            link = path.with_suffix(".link")
            link.symlink_to(path)
            with self.assertRaises(OSError):
                abi.inspect(link)
            for bad in [path, link, path.with_suffix(".missing"), path.parent]:
                result = subprocess.run([sys.executable, "-B", abi.__file__, "--binary", str(bad)],
                                        capture_output=True, timeout=15)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertEqual(result.stderr, b"ELF requirements unavailable\n")

    @unittest.skipUnless(sys.platform == "linux" and Path(abi.READELF).is_file(),
                         "GNU readelf on Linux")
    def test_nonexecutable_elf_is_read_as_data(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "@private-synthetic-path"
            path.write_bytes(Path(abi.READELF).read_bytes())
            path.chmod(0o600)
            result = subprocess.run([sys.executable, "-B", abi.__file__, "--binary", str(path)],
                                    capture_output=True, timeout=15, check=True)
            self.assertEqual(result.stderr, b"")
            report = json.loads(result.stdout)
            self.assertEqual(set(report), {"arch", "glibc_max", "requires_dt_relr"})
            self.assertIn(report["arch"], abi.MACHINES.values())
            self.assertRegex(report["glibc_max"], r"^[0-9]+(?:\.[0-9]+){1,2}$")
            with patch.object(abi, "MAX_OUTPUT", 1), self.assertRaises(ValueError):
                abi.inspect(path)
