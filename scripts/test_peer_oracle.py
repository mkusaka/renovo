"""Offline controls for the two-member sibling replay in the peer comparison."""
import unittest
from unittest.mock import patch

import peer_oracle as peer


class PeerReplay(unittest.TestCase):
    def setUp(self):
        self.rows, self.reference = peer.cases()

    def test_both_replays_use_unchanged_catalogs(self):
        fixtures = {row["name"]: row for row in self.rows}
        self.assertEqual(len(fixtures), len(self.rows))
        for _, i in peer.MEMBERS:
            values = peer.requirements(i)
            for state, requirement in values.items():
                row = fixtures[f"{state}-{i}"]
                self.assertEqual(row["releases"], fixtures[f"peer-{i}"]["releases"])
                self.assertEqual(row["requirement"], requirement)
            self.assertEqual(self.reference[f"minor-{i}", values["minor"], values["both"]], 1)
            self.assertFalse(any(name in (f"major-{i}", f"both-{i}") for name, _, _ in self.reference))

    def test_group_or_patch_drift_fails(self):
        for drift in ("members", "swapped", "alias", "replay"):
            with self.subTest(drift=drift):
                def fixture(_binary, args, request):
                    if args[0] == "patch":
                        files = peer.declarations("minor" if args[1] == "shared" else "major")
                        if drift == "alias":
                            path = "web/package.json"
                            files[path] = files[path].replace("npm:peer-23@", "")
                        return files
                    groups = []
                    for target, name in (("minor", "shared"), ("major", "shared (major)")):
                        jobs = []
                        for member, i in peer.MEMBERS:
                            values = peer.requirements(i)
                            dep = dict(name=f"peer-{i}", manager="npm", datasource="npm",
                                       current=values["peer"], file=f"{member}/package.json")
                            update = dict(dep=dep, next=values[target])
                            jobs.append(dict(manager="npm", workspace=member, updates=[update]))
                        paths = sorted(peer.declarations(target))
                        groups.append(dict(name=name, jobs=jobs, checked_files=paths))
                    if drift == "members":
                        groups[0]["checked_files"].pop()
                    if drift == "swapped":
                        left, right = (group["jobs"] for group in groups)
                        left[0], right[0] = right[0], left[0]
                    return dict(schema=1, dependencies=2, groups=groups, warnings=[])

                with patch.object(peer, "invoke", side_effect=fixture) as call:
                    with self.assertRaises(ValueError):
                        peer.workspace("unused", peer.PRESET, self.reference)
                    self.assertEqual(call.call_count, {"members": 1, "swapped": 1, "alias": 2, "replay": 4}[drift])


if __name__ == "__main__":
    unittest.main()
