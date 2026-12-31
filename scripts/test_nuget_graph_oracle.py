"""Bound graph oracle fixtures to known, inert, deterministic package metadata."""
import io
import unittest
from xml.etree import ElementTree
import zipfile

import nuget_graph_oracle as oracle


class NugetGraphOracle(unittest.TestCase):
    def test_archive_metadata_and_hash_bind_the_constraint(self):
        deps = {oracle.MIDDLE: "[2.0.0, 3.0.0)", oracle.DEEP: "[3.0.0]"}
        first = oracle.archive(oracle.TOP, oracle.NEW, deps)
        self.assertEqual(first, oracle.archive(oracle.TOP, oracle.NEW, dict(reversed(deps.items()))))
        self.assertNotEqual(first, oracle.archive(oracle.TOP, oracle.NEW, {oracle.MIDDLE: "[2.0.0]"}))
        with zipfile.ZipFile(io.BytesIO(first)) as package:
            self.assertEqual(package.namelist(), [oracle.TOP + ".nuspec", "lib/net10.0/_._"])
            document = ElementTree.fromstring(package.read(oracle.TOP + ".nuspec"))
            self.assertEqual(document.findtext("./metadata/id"), oracle.TOP)
            self.assertEqual(document.findtext("./metadata/version"), oracle.NEW)
            group = document.find("./metadata/dependencies/group")
            self.assertEqual(group.attrib, {"targetFramework": oracle.FRAMEWORK})
            self.assertEqual({row.attrib["id"]: row.attrib["version"] for row in group}, deps)
            self.assertEqual(package.read("lib/net10.0/_._"), b"")

    def test_manifest_controls_direct_and_transitive_roots(self):
        for middle in (None, oracle.MID_OLD):
            document = ElementTree.fromstring(oracle.project(oracle.OLD, middle))
            references = {row.attrib["Include"]: row.attrib["Version"]
                          for row in document.findall("./ItemGroup/PackageReference")}
            expected = {oracle.TOP: oracle.OLD}
            if middle:
                expected[oracle.MIDDLE] = middle
            self.assertEqual(references, expected)
