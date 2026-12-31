"""Mutation checks of the independently asserted pinned Go directive source."""
import unittest
from pathlib import Path
from compare import load
from go_directive_source_oracle import validate
FIXED=Path(__file__).resolve().parents[1]/"fixtures/go-directive-source.reference.json"
class GoDirectiveSourceTests(unittest.TestCase):
    def test_fixed(self):
        validate(load(FIXED.read_bytes()))
    def test_source_distinctions(self):
        for mutation in (
            lambda r:r["profiles"][0]["deps"][0]["lookup"]["updates"][0].__setitem__(1,"1.19.5"),
            lambda r:r["profiles"][7]["deps"][0]["lookup"]["updates"][1].__setitem__(4,"module example.invalid/inert\n\ngo 2.0.0\n"),
            lambda r:r["profiles"][9]["deps"][0]["lookup"].update(current="1.21.9"),
            lambda r:r["profiles"][17]["deps"][0]["lookup"]["updates"][0].__setitem__(4,"module example.invalid/inert\r\n\r\ngo 1.22.2\r\n"),
            lambda r:r["controls"][14].__setitem__(7,False),
        ):
            with self.subTest(mutation=mutation):
                data=load(FIXED.read_bytes());mutation(data)
                with self.assertRaises(ValueError):validate(data)
if __name__=="__main__":unittest.main()
