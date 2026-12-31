"""Static checks for the fixed official Yarn tool archive boundary."""
import base64
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

import yarn_deduplicate_tool_reference as tool


class FixedToolPins(unittest.TestCase):
    def test_official_pin_closure_and_member_allowlist(self):
        pins = tool.pins()
        self.assertEqual(len(pins), 5)
        self.assertEqual(sum(len(p["members"]) for p in pins), 99)
        for package in pins:
            name = package["name"]
            self.assertEqual(package["dependencies"],
                             tool.DEPENDENCIES if name == "yarn-deduplicate" else {})
            self.assertIn("package/package.json", package["members"])
            self.assertTrue(package["url"].startswith("https://registry.npmjs.org/"))
            self.assertEqual((package["version"],package["sha256"]), tool.PACKAGES[name])

    def test_member_path_cannot_escape_package_or_use_alias_spellings(self):
        self.assertEqual(tool.member_parts("package/dist/cli.js"),
                         ["package","dist","cli.js"])
        for path in ("/package/file", "package/../outside", "package/./file",
                     "package/x\\file", "package/x:y", "package//file",
                     "package/with space", "package/../../outside", "other/file"):
            with self.assertRaises(ValueError, msg=path):
                tool.member_parts(path)

    def fixture_archive(self, directory, *, symlink=False, wrong_digest=False):
        name = "fixture"
        version = "1.0.0"
        payload = json.dumps({"name":name,"version":version}).encode()
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode="w:gz") as tar:
            item = tarfile.TarInfo("package/package.json")
            if symlink:
                item.type = tarfile.SYMTYPE
                item.linkname = "../../outside"
                tar.addfile(item)
            else:
                item.size = len(payload)
                tar.addfile(item, io.BytesIO(payload))
        blob = data.getvalue()
        filename = "fixture.tgz"
        (directory / filename).write_bytes(blob)
        return dict(name=name,version=version,filename=filename,size=len(blob),
                    sha256=hashlib.sha256(blob).hexdigest(),
                    sha1=hashlib.sha1(blob,usedforsecurity=False).hexdigest(),
                    integrity="sha512-"+base64.b64encode(hashlib.sha512(blob).digest()).decode(),
                    dependencies={},members={"package/package.json":{
                        "kind":"file","size":0 if symlink else len(payload),
                        "sha256":"0"*64 if wrong_digest or symlink else hashlib.sha256(payload).hexdigest()}})

    def test_verified_regular_member_is_copied_without_extractall(self):
        with tempfile.TemporaryDirectory() as scratch:
            root=Path(scratch)
            package=self.fixture_archive(root)
            result=tool.extract_verified(package,root,root/"modules")
            self.assertEqual(result,root/"modules"/"fixture")
            self.assertEqual(json.loads((result/"package.json").read_text()),
                             {"name":"fixture","version":"1.0.0"})

    def test_bad_archive_digest_and_member_digest_hold(self):
        with tempfile.TemporaryDirectory() as scratch:
            root=Path(scratch)
            package=self.fixture_archive(root)
            package["sha256"]="0"*64
            with self.assertRaises(ValueError):
                tool.extract_verified(package,root,root/"modules")
            self.assertFalse((root/"modules").exists())
        with tempfile.TemporaryDirectory() as scratch:
            root=Path(scratch)
            package=self.fixture_archive(root,wrong_digest=True)
            with self.assertRaises(ValueError):
                tool.extract_verified(package,root,root/"modules")
            self.assertFalse((root/"modules"/"fixture"/"package.json").exists())

    def test_symlink_member_cannot_become_a_regular_runtime_file(self):
        with tempfile.TemporaryDirectory() as scratch:
            root=Path(scratch)
            package=self.fixture_archive(root,symlink=True)
            with self.assertRaises(ValueError):
                tool.extract_verified(package,root,root/"modules")
            self.assertFalse((root/"outside").exists())
            self.assertFalse((root/"modules"/"fixture"/"package.json").exists())
