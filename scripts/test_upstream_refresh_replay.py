import gzip
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from upstream_refresh_replay import CANDIDATE, FIXTURES, PROJECTIONS, materialize, replay

class UpstreamRefreshReplay(unittest.TestCase):
    def test_actual_fixed_tree_route_and_disposable_revert(self):
        result = replay()
        self.assertEqual(result['candidate'], CANDIDATE)
        self.assertEqual(result['affected_routes'], 12)
        self.assertTrue(result['disposable_pin_inventory_revert'])
        self.assertFalse(result['actual_pin_changed'])
        self.assertFalse(result['executed_upstream'])

    def test_corrupt_projection_rejected_before_inventory(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            name = PROJECTIONS[0][0]
            raw = gzip.decompress((FIXTURES / name).read_bytes())
            (root / name).write_bytes(gzip.compress(raw[:-1] + b' '))
            with self.assertRaises(ValueError):
                materialize(root, root)
