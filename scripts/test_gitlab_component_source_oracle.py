"""Independent assertion mutation checks for pinned GitLab component source."""
import unittest
from pathlib import Path
from compare import load
from gitlab_component_source_oracle import validate
FIXED=Path(__file__).resolve().parents[1]/"fixtures/gitlab-component-source.reference.json"
class GitLabComponentSourceTests(unittest.TestCase):
    def test_fixed(self):
        validate(load(FIXED.read_bytes()))
    def test_distinctions(self):
        for mutation in (
            lambda r:r["observed"]["routes"][0].__setitem__(1,False),
            lambda r:r["observed"]["primary"]["releases"][0].__setitem__(2,"b"*40),
            lambda r:r["profiles"][1]["lookup"]["updates"][0].__setitem__(1,"1.3.1"),
            lambda r:r["profiles"][4]["lookup"]["updates"][1].__setitem__(1,"v2.1.0"),
            lambda r:r["profiles"][8]["lookup"].update(updates=[["v2.1.0","v2.1.0","pin",None,False,None]]),
            lambda r:r["profiles"][13]["lookup"].update(calls=1),
            lambda r:r["profiles"][17]["extracted"][0].update(registryUrls=["https://other.example.invalid"]),
            lambda r:r["profiles"][18]["extracted"][0].update(skip=None),
            lambda r:r["profiles"][20]["extracted"][0].update(digestPinningUnsupported=False),
            lambda r:r["controls"][10].__setitem__(8,True),
        ):
            with self.subTest(mutation=mutation):
                data=load(FIXED.read_bytes());mutation(data)
                with self.assertRaises(ValueError):validate(data)
if __name__=="__main__":unittest.main()
