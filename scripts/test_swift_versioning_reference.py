import unittest

from swift_versioning_reference import expected, scenarios


class SwiftVersioningReference(unittest.TestCase):
    def test_finite_versioning_scope(self):
        rows={(r["label"], r["strategy"]):r for r in expected()}
        self.assertEqual(len(rows),20)
        self.assertEqual(len(list(scenarios())),20)
        self.assertEqual(len(rows["from","auto"]["updates"]),2)
        self.assertEqual(len(rows["from","widen"]["updates"]),1)
        self.assertEqual(rows["bounded","bump"]["updates"],[["v2.0.0",'"1.2.3"..<"2.0.0"',"major"]])
        self.assertEqual(rows["from-zero","replace"]["updates"],[["1.0.0",'from: "1.0.0"',"major"]])


if __name__=="__main__":
    unittest.main()
