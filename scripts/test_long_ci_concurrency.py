"""Lock the long-main gate concurrency policy; no additional execution slots."""
from pathlib import Path
import re
import unittest

ROOT=Path(__file__).resolve().parents[1]/'.github/workflows'

class LongCiConcurrency(unittest.TestCase):
    def test_long_validation_keeps_running_and_at_most_one_pending(self):
        for file,group in [('reference.yml','reference'),('candidate.yml','candidate')]:
            with self.subTest(file=file):
                source=(ROOT/file).read_text()
                block=re.search(r'^concurrency:\n((?:  [^\n]+\n)+)',source,re.M)
                self.assertIsNotNone(block)
                entries=[line.strip() for line in block[1].splitlines() if not line.strip().startswith('#')]
                self.assertEqual(entries,[f"group: {group}-${{{{ github.event_name == 'push' && github.ref || github.run_id }}}}","cancel-in-progress: false"])
                self.assertIn('permissions:\n  contents: read\n',source)
                self.assertNotIn('queue: max',source)

    def test_fast_ci_retains_its_existing_cancellation(self):
        source=(ROOT/'ci.yml').read_text()
        self.assertIn("  cancel-in-progress: ${{ github.event_name != 'workflow_dispatch' }}",source)

if __name__=='__main__':
    unittest.main()
