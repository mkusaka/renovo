"""Detect stale anchors without running the compiler."""

import unittest

import mutate_budget as budget
import mutate_dispatch as dispatch
import mutate_output as output


class MutationSources(unittest.TestCase):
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

    def test_missing_or_ambiguous_anchor_is_fatal(self):
        for source in ("absent", "anchor anchor"):
            with self.subTest(source=source), self.assertRaises(SystemExit):
                budget.variants(source, {"case": ("anchor", "replacement")})
