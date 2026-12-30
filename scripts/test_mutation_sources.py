"""Detect stale anchors without running the compiler."""

import re
import unittest

import mutate_budget as budget
import mutate_dispatch as dispatch
import mutate_output as output


class MutationSources(unittest.TestCase):
    def test_dispatch_driver_includes_all_referenced_crate_roots(self):
        production = (dispatch.ROOT / "src/dispatch.rs").read_text().partition("#[cfg(test)]")[0]
        driver = "\n".join(dispatch.DRIVER)
        roots = set(re.findall(r"crate::([a-zA-Z_]\w*)", production))
        self.assertIn("unique_json", roots)
        for name in roots:
            self.assertRegex(driver, rf"\b{name}\b")
        for source in re.findall(r'path = "\.\./(src/[^"]+)"', driver):
            self.assertTrue((dispatch.ROOT / source).is_file())

    def test_supervisor_mutations_keep_the_same_replay(self):
        cases = budget.supervisor_cases()
        self.assertEqual(len(set(cases.values())), 9)
        replay = (budget.ROOT / "verification/supervisor_replay.rs").read_text()
        for body in cases.values():
            self.assertTrue(body.endswith(replay + "\n}\n"))
            self.assertNotIn("generate_with_stats", body)
            self.assertIn("impl Drop for BatchPermit", body)

    def test_all_campaigns_target_current_production_code(self):
        for module, source in [
            (budget, (budget.ROOT / "src/budget.rs").read_text(encoding="utf-8")),
            (dispatch, (dispatch.ROOT / "src/dispatch.rs").read_text(encoding="utf-8").partition("#[cfg(test)]")[0]),
            (output, output.production()),
        ]:
            with self.subTest(campaign=module.__name__):
                cases = budget.variants(source, module.MUTATIONS)
                self.assertEqual(cases["baseline"], source)
                self.assertEqual(len(set(cases.values())), len(module.MUTATIONS) + 1)

    def test_window_mutations_target_only_production(self):
        source = (budget.ROOT / "src/budget.rs").read_text().partition("#[cfg(test)]")[0]
        cases = budget.variants(source, budget.WINDOW_MUTATIONS)
        self.assertEqual(len(set(cases.values())), 3)

    def test_worker_frame_mutations_are_unique(self):
        source = output.input_production()
        cases = budget.variants(source, output.INPUT_MUTATIONS)
        self.assertEqual(cases["baseline"], source)
        self.assertEqual(len(set(cases.values())), len(output.INPUT_MUTATIONS) + 1)

    def test_encoded_mutations_are_unique(self):
        source = output.encoded_production()
        cases = budget.variants(source, output.ENCODED_MUTATIONS)
        self.assertEqual(cases["baseline"], source)
        self.assertEqual(len(set(cases.values())), 9)

    def test_missing_or_ambiguous_anchor_is_fatal(self):
        for source in ("absent", "anchor anchor"):
            with self.subTest(source=source), self.assertRaises(SystemExit):
                budget.variants(source, {"case": ("anchor", "replacement")})

    def test_partial_or_unrelated_failure_is_not_a_kill(self):
        output = (
            "running 2 tests\ntest change::tests::first ... ok\n"
            "test change::tests::last ... FAILED\n"
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out\n"
        )
        self.assertEqual(budget.evidence(output, "change", "tests"), ({"first", "last"}, 1))
        for old, new in (("last", "first"), ("last", "other name"), ("2 tests", "1 test"),
                         ("1 failed", "2 failed"), ("0 ignored", "1 ignored"),
                         ("change::tests::last", "other::tests::last")):
            with self.assertRaises(SystemExit):
                budget.evidence(output.replace(old, new), "change", "tests")

    def test_mutant_must_run_the_baseline_test_inventory(self):
        from unittest.mock import patch
        from subprocess import CompletedProcess

        baseline = CompletedProcess([], 0,
            "running 1 test\ntest baseline::tests::one ... ok\n"
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out\n")
        mutant = CompletedProcess([], 101,
            "running 1 test\ntest change::tests::two ... FAILED\n"
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out\n")
        with patch("mutate_budget.subprocess.run", side_effect=[baseline, mutant]), \
                patch("builtins.print"), self.assertRaisesRegex(SystemExit, "inventory changed"):
            budget.evaluate(".", "runner", ["baseline", "change"], "tests")
