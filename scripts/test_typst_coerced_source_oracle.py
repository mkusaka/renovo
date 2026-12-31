"""Independent mutation checks for fixed Typst coerced source."""
import unittest
from pathlib import Path
from compare import load
from typst_coerced_source_oracle import validate
FIXED=Path(__file__).resolve().parents[1]/"fixtures/typst-coerced-source.reference.json"
class TypstCoercedSourceTests(unittest.TestCase):
    def test_fixed(self):validate(load(FIXED.read_bytes()))
    def test_boundaries(self):
        for mutation in (
            lambda r:r["observed"]["conflictingSource"].update(sourceUrl="https://example.invalid/fixture/inert"),
            lambda r:r["observed"].update(customRegistry=True),
            lambda r:r["observed"]["primary"]["releases"][0].__setitem__(1,"2025-01-02T00:00:00.000Z"),
            lambda r:r["profiles"][8]["lookup"].update(calls=1),
            lambda r:r["profiles"][9]["lookup"]["updates"][0].__setitem__(0,"1.4.0"),
            lambda r:r["profiles"][16]["lookup"]["updates"][0].__setitem__(1,"v2.0.0"),
            lambda r:r["profiles"][17]["lookup"]["updates"][0].__setitem__(0,"2.1.0+build"),
            lambda r:r["profiles"][19]["extracted"][0].update(skip=None),
            lambda r:r["controls"][8].__setitem__(7,False),
            lambda r:r["literalControls"][0].__setitem__(3,"v1.3.0"),
        ):
            with self.subTest(mutation=mutation):
                x=load(FIXED.read_bytes());mutation(x)
                with self.assertRaises(ValueError):validate(x)
if __name__=="__main__":unittest.main()
