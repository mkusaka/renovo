"""Static checks for the fixed frozen graph fixture and extraction boundary."""
import copy
import json
from pathlib import Path
import tempfile
import unittest

import yarn_classic_frozen_reference as frozen
import yarn_dedupe_oracle as oracle


class FrozenFixture(unittest.TestCase):
    def cases(self):
        return list(oracle.fixtures())

    def graph(self, state, records):
        receipts = frozen.fixture_receipts(records)
        targets = frozen.selectors(state["lock"], receipts)
        return frozen.fixture_expected(state["manifest"], targets, receipts)

    def test_tool_fixed_size_and_member_allowlist(self):
        self.assertEqual(len(frozen.MEMBERS), 11)
        self.assertEqual(sum(size for size,_ in frozen.MEMBERS.values()), frozen.EXPANDED)
        self.assertEqual(frozen.SIZE, 1238429)
        for member,(size,digest) in frozen.MEMBERS.items():
            self.assertTrue(member.startswith("package/"))
            self.assertGreater(size,0)
            self.assertRegex(digest,r"^[0-9a-f]{64}$")

    def test_inexact_archives_never_extract(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            bad=root/"different.tgz"
            bad.write_bytes(b"not official")
            with self.assertRaises(ValueError):
                frozen.unpack_tool(bad, root/"tool")
            self.assertFalse((root/"tool").exists())
            link=root/"alias.tgz"
            link.symlink_to(bad)
            with self.assertRaises(ValueError):
                frozen.unpack_tool(link, root/"tool")

    def test_expected_graph_reachable_identity_and_edge_counts(self):
        expected = {
            "partial":((4,2),(4,2)),
            "collapse-identical-edges":((5,4),(4,3)),
            "highest":((5,2),(4,2)),
            "scoped-zero":((5,2),(4,2)),
            "no-op":((3,1),(3,1)),
        }
        seen=set()
        for case in self.cases():
            if case["expected"] is None:
                continue
            before=case["input"]
            after=case["repeat"]
            actual=tuple(tuple(len(x) for x in self.graph(state,before["trusted"]))
                         for state in (before,after))
            self.assertEqual(actual,expected[case["name"]])
            seen.add(case["name"])
        self.assertEqual(seen,set(expected))

    def test_receipt_identity_metadata_digest_and_scope(self):
        rows=self.cases()[0]["input"]["trusted"]
        for key,value in (("integrity","sha512-wrong"),("resolved","https://other.example/"),
                          ("package","../leaf"),("version","unknown"),("script_free",False),
                          ("peer_free",False),("optional_free",False),("dependencies",{"x":"1.0.0"})):
            broken=copy.deepcopy(rows)
            broken[0][key]=value
            with self.assertRaises((ValueError,KeyError)):
                frozen.fixture_receipts(broken)
        with self.assertRaises(ValueError):
            frozen.fixture_receipts([*rows,rows[0]])

    def test_lock_receipt_and_duplicate_selector_mismatch_hold(self):
        before=self.cases()[0]["input"]
        receipts=frozen.fixture_receipts(before["trusted"])
        for bad in (before["lock"].replace("sha512-", "sha256-",1),
                    before["lock"].replace('version "1.0.0"','version "9.9.9"',1),
                    before["lock"]+"\n"+before["lock"][len(oracle.HEADER):],
                    before["lock"].replace('    leaf "1.0.0"','    leaf "2.0.0"')):
            with self.assertRaises((ValueError,KeyError)):
                frozen.selectors(bad,receipts)

    def test_installed_graph_does_not_accept_unreachable_copies_or_symlinks(self):
        case=self.cases()[-3]
        before=case["input"]
        receipts=frozen.fixture_receipts(before["trusted"])
        targets=frozen.selectors(before["lock"],receipts)
        with tempfile.TemporaryDirectory() as tmp:
            project=Path(tmp)
            modules=project/"node_modules"
            modules.mkdir()
            for identity,(_,_,meta) in receipts.items():
                name,version=identity
                target=modules/name
                # no-op has two leaf versions; put 1.2.0 under parent-high.
                if name=="leaf" and version=="1.2.0":
                    target=modules/"parent-high"/"node_modules"/name
                target.mkdir(parents=True,exist_ok=True)
                (target/"package.json").write_text(json.dumps(meta))
            self.assertEqual(frozen.verify_install(project,before["manifest"],targets,receipts),
                             {"versions":3,"installed_copies":3,"edges":1})
            extra=modules/"parent-high"/"node_modules"/"parent-high"
            extra.mkdir()
            (extra/"package.json").write_text(json.dumps(receipts["parent-high","1.0.0"][2]))
            with self.assertRaises(ValueError):
                frozen.verify_install(project,before["manifest"],targets,receipts)
            (extra/"package.json").unlink()
            extra.rmdir()
            (modules/"untrusted-alias").symlink_to(modules/"leaf")
            with self.assertRaises(ValueError):
                frozen.verify_install(project,before["manifest"],targets,receipts)
