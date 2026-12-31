"""Static fixture record checks; real pinned Renovate/pip runners are opt-in."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import tempfile
import unittest

import pip_hash_set_oracle as oracle


class PipHashSetOracle(unittest.TestCase):
    def test_fixed_fixture_and_reference_preserve_display_and_canonical_names(self):
        fixture = oracle.static()
        ref = json.loads(oracle.CAPTURE.read_bytes())
        self.assertEqual(ref['revision'], oracle.REVISION)
        self.assertEqual(ref['fixture_sha256'], oracle.sha(oracle.FIXTURE.read_bytes()))
        for i, rows in enumerate(ref['rows']):
            self.assertEqual(len(rows), 2)
            self.assertEqual(rows[0], dict(name=oracle.NAME, package=oracle.PACKAGE,
                datasource='pypi', constraint='==1.0.0' if i == 0 else '==1.1.0',
                version='1.0.0' if i == 0 else '1.1.0'))
            self.assertEqual(rows[1], dict(name=oracle.UNCHANGED, package=oracle.OTHER,
                datasource='pypi', constraint='==2.0.0', version='2.0.0'))
        request = fixture['request']
        self.assertEqual(oracle.sha(request['files'][oracle.FILE].encode()), request['source_sha256'])
        self.assertEqual(oracle.sha(fixture['expected'][oracle.FILE].encode()), request['replacement_sha256'])
        self.assertEqual(request['files'][oracle.FILE].split('# Keep this pin')[1],
                         fixture['expected'][oracle.FILE].split('# Keep this pin')[1])

    def test_venv_interpreter_link_path_is_not_resolved_away(self):
        with tempfile.TemporaryDirectory() as scratch:
            link = Path(scratch) / 'python'
            try:
                link.symlink_to(sys.executable)
            except OSError:
                self.skipTest('interpreter symlinks unavailable')
            self.assertEqual(oracle.python_executable(link), link.absolute())
            self.assertNotEqual(oracle.python_executable(link), link.resolve())

    def test_payload_artifact_name_digest_and_non_yanked_are_all_bound(self):
        source = oracle.fixture()['request']['trusted'][0]['old'][0]
        for field, value in [('filename', 'wrong.whl'), ('sha256', 'f' * 64), ('yanked', True),
                             ('data_base64', 'UEsDBA==')]:
            bad = deepcopy(source)
            bad[field] = value
            with self.assertRaises(ValueError):
                oracle.check_wheel(bad, oracle.PACKAGE, oracle.NAME, '1.0.0', oracle.TAGS[0])


if __name__ == '__main__':
    unittest.main()
