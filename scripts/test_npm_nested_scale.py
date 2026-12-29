"""Structural controls for the synthetic nested graph benchmark."""
import json
import unittest

from npm_nested_scale import checked_input


class NestedFixture(unittest.TestCase):
    def test_depth_and_shared_peers_are_real_graph_properties(self):
        for levels in (2, 4, 16, 17):
            data, expected = checked_input(73, levels)
            self.assertEqual((data, expected), checked_input(73, levels))
            request = json.loads(data)
            nodes = json.loads(request["lock"])["packages"]
            self.assertEqual(nodes.pop(""), json.loads(request["manifest"]))
            self.assertEqual(expected["records"], len(nodes))
            self.assertEqual(levels, max(name.count("node_modules/") for name in nodes))
            self.assertEqual(expected["nested"], sum("/node_modules/" in path for path in nodes))
            peers = sum(len(node.get("peerDependencies", {})) for node in nodes.values())
            self.assertEqual(expected["peer_edges"], peers)
            normal = sum(len(node.get("dependencies", {})) for node in nodes.values())
            self.assertEqual(expected["edges"], peers + normal)
            missing = sum(len(node.get("optionalDependencies", {})) for node in nodes.values())
            self.assertEqual(expected["absent_optional"], missing)
            self.assertNotIn("node_modules/absent", nodes)

    def test_generation_limits(self):
        for nodes, levels in [(19, 2), (16385, 2), (20, 1), (20, 18)]:
            with self.assertRaises(ValueError):
                checked_input(nodes, levels)
