import io
import json
from pathlib import Path
import random
import subprocess
import sys
import tarfile
import tomllib
import unittest
from package import assemble, inventory


class Package(unittest.TestCase):
    lock = Path("Cargo.lock").read_text()

    def test_reproducible_files(self):
        args = (b"synthetic binary", self.lock, b"license", b"readme")
        blob = assemble(*args)
        self.assertEqual(blob, assemble(*args))
        with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as tar:
            self.assertEqual(tar.getnames(), ["renovo", "LICENSE", "README.md", "bom.cdx.json"])
            self.assertEqual(tar.getmember("renovo").mode, 0o755)
            self.assertTrue(all(i.isfile() and i.mtime == i.uid == i.gid == 0 for i in tar))
            bom = json.load(tar.extractfile("bom.cdx.json"))
            self.assertEqual(bom["metadata"]["component"]["name"], "renovo")
            self.assertGreater(len(bom["components"]), 0)

    def test_file_packaging_omits_temp_name_and_leaves_previous_pair_after_input_error(self):
        import hashlib
        from tempfile import TemporaryDirectory
        from package import package

        with TemporaryDirectory() as temp:
            base = Path(temp)
            binary = base / "unpublished-build"
            payload = b"synthetic" * 32768
            binary.write_bytes(payload)
            directory = base / "out"
            package(binary, directory)
            archive = assemble(payload, self.lock, Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            expected = {"renovo.tar.gz": archive, "SHA256SUMS":
                        (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode()}
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, expected)
            binary.write_bytes(b"")
            with self.assertRaises(ValueError):
                package(binary, directory)
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, expected)

    def test_executable_length_is_exact_and_reads_are_bounded(self):
        from package import write_archive

        class Bounded(io.BytesIO):
            def read(self, size=-1):
                if not 0 < size <= 65536:
                    raise AssertionError("unbounded package input")
                return super().read(size)

        payload = b"x" * 131073
        for size in (len(payload) - 1, len(payload) + 1, (64 << 20) + 1):
            with self.assertRaises((ValueError, OSError)):
                write_archive(io.BytesIO(), Bounded(payload), size, self.lock, b"license", b"readme")
        write_archive(io.BytesIO(), Bounded(payload), len(payload), self.lock, b"license", b"readme")

    @unittest.skipUnless(sys.platform == "linux", "requires Linux file-size limits")
    def test_archive_write_limit_preserves_previous_pair(self):
        from tempfile import TemporaryDirectory
        from package import package

        with TemporaryDirectory() as temp:
            base = Path(temp)
            binary, directory = base / "binary", base / "out"
            binary.write_bytes(b"previous binary")
            package(binary, directory)
            previous = {p.name: p.read_bytes() for p in directory.iterdir()}
            binary.write_bytes(random.Random(0).randbytes(65536))

            child = """
import errno
import resource
import runpy
import signal
import sys

signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
resource.setrlimit(resource.RLIMIT_FSIZE, (8192, 8192))
sys.argv = sys.argv[1:]
try:
    runpy.run_path(sys.argv[0], run_name='__main__')
except OSError as error:
    if error.errno != errno.EFBIG:
        raise
    sys.exit(42)
"""
            result = subprocess.run([sys.executable, "-B", "-c", child, "scripts/package.py",
                                     "--binary", str(binary), "--out", str(directory)],
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 42, result.stderr)
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, previous)

    def test_refuse_unexpected_origins_and_checksums(self):
        for changed in (self.lock.replace("registry+", "local+", 1),
                        self.lock.replace('checksum = "', 'checksum = "bad', 1)):
            with self.assertRaises(ValueError):
                inventory(changed)

    def test_graph_resolves_every_locked_edge_once(self):
        bom = inventory(self.lock)
        app = bom["metadata"]["component"]["bom-ref"]
        refs = {app, *(dep["bom-ref"] for dep in bom["components"])}
        edges = {item["ref"]: item["dependsOn"] for item in bom["dependencies"]}
        self.assertEqual(set(edges), refs)
        self.assertEqual(len(edges), len(bom["dependencies"]))
        self.assertTrue(edges[app])
        self.assertTrue(all(set(deps) <= refs for deps in edges.values()))

    def test_packaged_inventory_matches_exact_locked_components_and_edges(self):
        packages = tomllib.loads(self.lock)["package"]
        blob = assemble(b"synthetic binary", self.lock, b"license", b"readme")
        with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as tar:
            bom = json.load(tar.extractfile("bom.cdx.json"))

        expected = {(p["name"], p["version"]): [{"alg": "SHA-256", "content": p["checksum"]}]
                    for p in packages if "source" in p}
        actual = {(c["name"], c["version"]): c["hashes"] for c in bom["components"]}
        self.assertEqual(actual, expected)
        for component in bom["components"]:
            url = f'pkg:cargo/{component["name"]}@{component["version"]}'
            self.assertEqual(component["purl"], url)
            self.assertEqual(component["bom-ref"], url)

        by_ref = {row["ref"]: row["dependsOn"] for row in bom["dependencies"]}
        for entry in packages:
            with self.subTest(package=entry["name"], version=entry["version"]):
                edges = []
                for key in entry.get("dependencies", []):
                    name, _, version = key.partition(" ")
                    match, = [p for p in packages if p["name"] == name
                              and (not version or p["version"] == version)]
                    edges.append(f'pkg:cargo/{name}@{match["version"]}')
                self.assertCountEqual(by_ref[f'pkg:cargo/{entry["name"]}@{entry["version"]}'], edges)

    def test_multiversion_edges_must_identify_one_component(self):
        lock = '''[[package]]
name = "renovo"
version = "0.1.0"
dependencies = ["demo 2.0.0"]
'''
        for version in ("1.0.0", "2.0.0"):
            lock += f'''[[package]]
name = "demo"
version = "{version}"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{'0' * 64}"
'''
        self.assertEqual(inventory(lock)["dependencies"][0]["dependsOn"],
                         ["pkg:cargo/demo@2.0.0"])
        for name in ("demo", "demo 3.0.0", 'demo 2.0.0", "demo 2.0.0'):
            with self.assertRaises(ValueError):
                inventory(lock.replace("demo 2.0.0", name))
