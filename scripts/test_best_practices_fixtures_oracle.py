"""Check the policy input boundary, scope and zero-age buffer semantics offline."""
import json
from pathlib import Path
import tempfile
import unittest

from best_practices_fixtures_oracle import FIXTURES, ROOT, check_fixture, prepare


class BestPracticesFixtures(unittest.TestCase):
    def test_only_reviewed_configs_are_forwarded(self):
        cases = prepare(ROOT / "fixtures")
        self.assertEqual(len(cases), 11)
        for case in cases:
            self.assertEqual(set(case), {"project", "raw"})
            self.assertTrue(case["raw"].startswith("{extends:['config:best-practices'],"))

    def test_changed_policy_is_rejected_before_resolution(self):
        with tempfile.TemporaryDirectory() as temp:
            for name in FIXTURES:
                dest = Path(temp) / name
                dest.parent.mkdir(exist_ok=True)
                obj = json.loads((ROOT / "fixtures" / name).read_text())
                if name == "public-plan.json":
                    obj["snapshot"]["config"] = "{groupName:'unexpected'}"
                dest.write_text(json.dumps(obj))
            with self.assertRaises(ValueError):
                prepare(Path(temp))

    def setUp(self):
        rows = []
        ages = []
        for index in range(20):
            actions = 10 <= index < 15
            effective = 0 if actions else 261000
            rows.append([actions, True, True, index < 10, False, True, effective])
            ages.append(dict(buffer_seconds=1800, buffer_source="default",
                             age_seconds=0 if actions else 259200, effective_seconds=effective,
                             age_source="default" if actions else "npm_preset"))
        inspection = dict(schema=1, full_config_supported=False, holds=["best_practices"],
                          root_overrides=0, rule_overrides=0, custom_managers=0)
        self.facts = dict(inspection=inspection, ages=ages, decisions=rows)

    def test_manager_buffer_stays_scoped_and_preset_exemptions_remain_clear(self):
        for i, (age, row) in enumerate(zip(self.facts["ages"], self.facts["decisions"], strict=True)):
            row[3] = False
            if i < 10:
                age.update(buffer_source="manager", buffer_seconds=3600)
                if i in (2, 7):
                    age.update(age_source="package_rule", age_seconds=86400)
            elif i < 15:
                age.update(age_source="manager", age_seconds=345600, buffer_source="manager", buffer_seconds=0)
            else:
                age.update(buffer_source="repository", buffer_seconds=7200)
            row[-1] = age["effective_seconds"] = age["age_seconds"] + age["buffer_seconds"]
        self.facts["checks"] = [
            dict(effective_seconds=value, missing_timestamp_pending=value > 0)
            for value in [262800, 262800, 90000, 262800] + [0] * 6
        ]
        check_fixture("manager_age", self.facts)
        self.facts["checks"][-1]["missing_timestamp_pending"] = True
        with self.assertRaises(ValueError):
            check_fixture("manager_age", self.facts)
        self.facts["checks"][-1]["missing_timestamp_pending"] = False
        self.facts["ages"][-1]["buffer_source"] = "manager"
        with self.assertRaises(ValueError):
            check_fixture("manager_age", self.facts)

    def test_zero_age_preserves_buffer_without_applying_it(self):
        check_fixture("mixed.json", self.facts)
        self.facts["ages"][10]["buffer_seconds"] = 0
        with self.assertRaises(ValueError):
            check_fixture("mixed.json", self.facts)

    def test_equal_counts_cannot_mask_changed_membership(self):
        rows = self.facts["decisions"]
        rows[0][3], rows[10][3] = False, True
        with self.assertRaises(ValueError):
            check_fixture("mixed.json", self.facts)

    def test_global_group_includes_every_manager(self):
        with self.assertRaises(ValueError):
            check_fixture("provider-matrix.json", self.facts)
        for row in self.facts["decisions"]:
            row[3] = True
        check_fixture("provider-matrix.json", self.facts)

    def test_empty_whitespace_and_template_group_membership(self):
        for i, row in enumerate(self.facts["decisions"]):
            row[3] = i in (7, 11, 12, 13, 16, 17)
        check_fixture("group_reset", self.facts)
        for i in (0, 1, 7, 13):
            row = self.facts["decisions"][i]
            row[3] = not row[3]
            with self.subTest(index=i), self.assertRaises(ValueError):
                check_fixture("group_reset", self.facts)
            row[3] = not row[3]

    def test_equal_duration_keeps_provenance_and_null_clears_group(self):
        for i, row in enumerate(self.facts["decisions"]):
            row[3] = i != 17
            row[-1] = 261000
            self.facts["ages"][i].update(buffer_source="repository", age_seconds=259200,
                                         age_source="repository" if row[0] else "npm_preset",
                                         effective_seconds=261000)
        check_fixture("equal_durations", self.facts)
        self.facts["decisions"][17][3] = True
        with self.assertRaises(ValueError):
            check_fixture("equal_durations", self.facts)
        self.facts["decisions"][17][3] = False
        self.facts["ages"][1]["buffer_source"] = "default"
        with self.assertRaises(ValueError):
            check_fixture("equal_durations", self.facts)

    def test_later_null_overrides_positive_buffer_even_with_zero_age(self):
        for i, row in enumerate(self.facts["decisions"]):
            row[3] = False
            age = self.facts["ages"][i]
            if i < 10 or i in (11, 12, 16, 17):
                row[-1] = 0
                age.update(age_seconds=0, effective_seconds=0, age_source="package_rule",
                           buffer_seconds=0 if i < 10 else 86400, buffer_source="package_rule")
            else:
                row[-1] = 608400 if row[0] else 262800
                age.update(age_seconds=row[-1] - 3600, effective_seconds=row[-1],
                           age_source="repository" if row[0] else "npm_preset",
                           buffer_source="repository", buffer_seconds=3600)
        check_fixture("age_reset", self.facts)
        self.facts["ages"][1]["buffer_seconds"] = 86400
        with self.assertRaises(ValueError):
            check_fixture("age_reset", self.facts)
