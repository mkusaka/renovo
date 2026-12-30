import unittest

from dockerfile_oracle import CASES, compare_template, snapshot


class DockerfileTemplates(unittest.TestCase):
    def test_single_known_template_failure_cannot_hide_native_or_upstream_drift(self):
        differences = []
        for case in CASES:
            _, before = snapshot(case)
            after = before.replace(case.current, case.target)
            missing = before == "ARG IMAGE_VERSION=${IMAGE_VERSION:-node:20}\n"
            row = dict(name=case.image, datasource="docker", current=case.current, before=before,
                       after=None if missing else after, held=False)
            result, mismatch = compare_template(case, [row] * case.references)
            self.assertEqual(result, after)
            if mismatch:
                differences.append(before)
                self.assertEqual(result, "ARG IMAGE_VERSION=${IMAGE_VERSION:-node:22}\n")
            for changed in (dict(row, after=after if missing else None),
                            dict(row, before=before.rstrip()), dict(row, held=True)):
                with self.assertRaises(ValueError):
                    compare_template(case, [changed] * case.references)
        self.assertEqual(differences, ["ARG IMAGE_VERSION=${IMAGE_VERSION:-node:20}\n"])
