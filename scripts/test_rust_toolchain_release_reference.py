import copy
from pathlib import Path
import unittest
from compare import load
from rust_toolchain_release_reference import cases, validate
from rust_toolchain_channel_native_oracle import request, seal, sha

class RustToolchainSourceFixture(unittest.TestCase):
    def test_exact_saved_observation_and_independent_expectations(self):
        fixture=Path(__file__).resolve().parents[1]/'fixtures/rust-toolchain-release-source.reference.json'
        self.assertEqual(sha(fixture.read_bytes()),'6c7905b3e219cc5140f71746163d4cb7acd60ecbab56a65fe9ef7cf4ed910dcc')
        x=load(fixture.read_bytes());validate(x)
        drift=copy.deepcopy(x);drift['observed']['releases'][0][1]='2024-10-19T00:00:00.000Z'
        with self.assertRaises(ValueError):validate(drift)
    def test_reviewed_receipt_preserves_old_declared_value(self):
        x=request(list(cases())[2]);old=x['trusted']['files_sha256'];source=x['trusted']['observation_sha256']
        x['files']['rust-toolchain.toml']=x['files']['rust-toolchain.toml'].replace('1.82','1.82.1')
        self.assertEqual(source,x['trusted']['observation_sha256']);seal(x)
        self.assertNotEqual(old,x['trusted']['files_sha256']);self.assertEqual(source,x['trusted']['observation_sha256'])

if __name__=='__main__':unittest.main()
