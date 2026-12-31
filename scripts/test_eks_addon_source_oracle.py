"""Independently validate the captured inert EKS source observations."""
import copy
import unittest
from pathlib import Path

from compare import load
from eks_addon_source_oracle import validate

FIXED=Path(__file__).resolve().parents[1]/"fixtures/eks-addon-source.reference.json"

class EksSourceOracleTests(unittest.TestCase):
    def test_captured_source(self):
        validate(load(FIXED.read_bytes()))

    def test_route_and_response_identity_cannot_be_rewritten(self):
        for mutation in (
            lambda r:r["profiles"][1]["routes"][0]["input"].update(kubernetesVersion="1.31"),
            lambda r:r["profiles"][2]["raw"]["releases"][1].update(default=False),
            lambda r:r["profiles"][15]["routes"].clear(),
            lambda r:r["profiles"][8]["keys"][0].__setitem__(0,"getReleases:other"),
        ):
            with self.subTest(mutation=mutation):
                r=copy.deepcopy(load(FIXED.read_bytes()));mutation(r)
                with self.assertRaises(ValueError):validate(r)

    def test_version_order_prefix_and_held_cases_are_checked(self):
        for mutation in (
            lambda r:r["lookups"][3]["updates"][0].__setitem__(1,"v1.2.3-eksbuild.10"),
            lambda r:r["lookups"][8].update(calls=1),
            lambda r:r["controls"][14].__setitem__(12,-1),
        ):
            with self.subTest(mutation=mutation):
                r=copy.deepcopy(load(FIXED.read_bytes()));mutation(r)
                with self.assertRaises(ValueError):validate(r)

if __name__=="__main__":unittest.main()
