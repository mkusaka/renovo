import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import public_ruby_lock as ruby

MANIFEST = """# Keep this ~> 1.2 intact
gem 'alpha', '~> 1.2'
  gem 'beta', '~> 1.3.4' # inline
gem 'gamma', '>= 2.2.2'
gem 'delta', '>= 1.0', '< 3.1'
gem 'extra', platforms: [:mingw, :mswin, :x64_mingw, :jruby]
"""
LOCK = """GEM
  remote: https://rubygems.org/
  specs:
    alpha (1.9.0)
      beta (~> 1.3)
    beta (1.3.5)
    gamma (2.2.3)
    delta (3.0.0)
      bundler

PLATFORMS
  x86_64-darwin-19

DEPENDENCIES
  alpha (~> 1.2)
  beta (~> 1.3.4)
  gamma (>= 2.2.2)
  delta (>= 1.0, < 3.1)
  extra

RUBY VERSION
   ruby 3.1.2p123

BUNDLED WITH
   2.3.0
"""
FILES = {"Gemfile": MANIFEST, "Gemfile.lock": LOCK}
UPDATED = MANIFEST.replace("'~> 1.2'", "'~> 2.0'").replace("1.3.4", "1.4.0").replace("2.2.2", "2.2.3")


class RubyLockCoverage(unittest.TestCase):
    def test_shadow_uses_pinned_literal_answers_and_preserves_full_input(self):
        from compare import normalize

        files = dict(FILES, Gemfile=MANIFEST.replace(" # inline", ""))
        _, literals = ruby.evidence(files)
        replacements = {"alpha": "~> 2.0", "beta": "~> 1.4.0", "gamma": ">= 2.2.3"}
        answers = {key: dict(depName=key, datasource="rubygems", currentValue=f"'{literals[key][0]}'",
                             next=f"'{target}'") for key, target in replacements.items()}
        with patch("ruby_oracle.reference", return_value=answers) as capture:
            data, report = ruby.shadow_pair(None, files, literals)
            self.assertEqual(report["snapshot_sha256"], hashlib.sha256(data).hexdigest())
            self.assertEqual(json.loads(data)["files"], files)
            self.assertEqual(len(normalize(report, reference=True)[0]), 1)
            samples = capture.call_args.args[1]
            self.assertEqual(samples["gamma"]["currentVersion"], "2.2.2")
            self.assertEqual(samples["gamma"]["newVersion"], "2.2.3")
            self.assertEqual(samples["alpha"]["currentVersion"], "1.9.0")
            self.assertEqual(samples["beta"]["newVersion"], "1.4.0")
            self.assertEqual(samples["beta"]["rangeStrategy"], "replace")
            answers["alpha"]["next"] = "'~> 3.0'"
            with self.assertRaises(ValueError):
                ruby.shadow_pair(None, files, literals)
            del answers["alpha"]
            with self.assertRaises(ValueError):
                ruby.shadow_pair(None, files, literals)

    def test_independent_bounds_and_controlled_precision(self):
        counts, literals = ruby.evidence(FILES)
        self.assertEqual(counts, dict(direct=5, specs=4, edges=2, platform_without_spec=1,
                                      literals=3, unversioned=1))
        config, releases, edits, text = ruby.control(MANIFEST, literals)
        self.assertEqual(text, UPDATED)
        self.assertEqual(edits, {"alpha": "~> 2.0", "beta": "~> 1.4.0", "gamma": ">= 2.2.3"})
        self.assertEqual(releases, {"rubygems:alpha": ["1.9.0", "2.0.0"],
                                    "rubygems:beta": ["1.3.5", "1.4.0"],
                                    "rubygems:gamma": ["2.2.3"]})
        self.assertEqual(config["packageRules"], [{"matchPackageNames": ["gamma"], "rangeStrategy": "bump"}])

    def test_unresolved_mismatches_and_invalid_ranges_fail_closed(self):
        for old, new in [("1.9.0", "2.0.0"), ("1.3.5", "1.4.0"), ("1.3.5", "1.3.3"),
                         ("2.2.3", "2.2.1"), ("3.0.0", "3.1.0"), ("~> 1.2", "~> 1.1"),
                         ("    delta (3.0.0)\n", ""), ("      bundler", "      missing"),
                         ("x86_64-darwin-19", "x64-mingw"), ("  extra", "  extra\n  extra"),
                         ("    beta (1.3.5)", "    beta (1.3.5)\n    beta (1.3.6)"),
                         ("https://rubygems.org/", "https://example.invalid/")]:
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                ruby.evidence({**FILES, "Gemfile.lock": LOCK.replace(old, new)})
        for manifest in [MANIFEST + "gem 'alpha'\n", MANIFEST + "gem variable\n",
                         MANIFEST.replace("platforms:", "groups:")]:
            with self.assertRaises(ValueError):
                ruby.evidence({**FILES, "Gemfile": manifest})

    def test_transitive_edges_bind_their_parent_version_and_bundler(self):
        lock = LOCK.replace("      beta (~> 1.3)", "      support (> 1, <= 1.5)")
        lock = lock.replace("      bundler", "      bundler (>= 2, != 2.2.0)")
        lock = lock.replace("    beta (1.3.5)", "    support (1.5.0)\n      beta (= 1.3.5)\n    beta (1.3.5)")
        report, _ = ruby.evidence({**FILES, "Gemfile.lock": lock})
        self.assertEqual((report["specs"], report["edges"]), (5, 3))
        for old, new in [
            ("!= 2.2.0", "!= 2.3.0"),
            ("<= 1.5", "< 1.5"),
            ("beta (= 1.3.5)", "beta (= 1.3.4)"),
            ("support (> 1, <= 1.5)", "support (> 1, <= 1.5, != 1.3)"),
            ("support (> 1, <= 1.5)", "support\n      support"),
            ("support (> 1, <= 1.5)", "alpha"),
            ("support (> 1, <= 1.5)", "beta"),
            ("      bundler (>= 2, != 2.2.0)", "      bundler (unknown)"),
        ]:
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                ruby.evidence({**FILES, "Gemfile.lock": lock.replace(old, new)})

    def test_mutated_public_edges_require_redacted_cli_denial(self):
        text = LOCK.replace("      beta (~> 1.3)", "      actionpack (= 5.2.6)")
        text = text.replace("      bundler", "      bundler (>= 1.3.0)\n    actionpack (5.2.6)")
        ruby.evidence({**FILES, "Gemfile.lock": text})
        envelope = dict(schema=1, manifest=MANIFEST, lock=text)
        denied = subprocess.CompletedProcess([], 1, b"", b"renovo: invalid or unsupported Bundler graph\n")
        with patch.object(subprocess, "run", return_value=denied) as run:
            self.assertEqual(ruby.reject_stale_edges("renovo", ".", envelope), 2)
            self.assertEqual(run.call_count, 2)
        for result in [(0, b"{}", b""), (1, b"", b"details"), (1, b"partial", denied.stderr)]:
            with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], *result)):
                with self.assertRaises(ValueError):
                    ruby.reject_stale_edges("renovo", ".", envelope)

    def test_mutations_distinguish_repeated_edges_and_unbounded_tool(self):
        text = LOCK.replace("      bundler", "      beta (~> 1.3)\n      bundler")
        ruby.evidence({**FILES, "Gemfile.lock": text})
        changed = list(ruby.stale_edges(text))
        self.assertEqual(len(set(changed)), 3)
        for index, lock in enumerate(changed):
            rows = [line for line in lock.splitlines() if line.startswith("      ")]
            self.assertEqual([i for i, row in enumerate(rows) if "!=" in row], [index])
            self.assertIn("!= 2.3.0" if index == 2 else "!= 1.3.5", rows[index])
            with self.assertRaises(ValueError):
                ruby.evidence({**FILES, "Gemfile.lock": lock})

    def test_mutation_replay_stops_on_first_result_or_budget_failure(self):
        envelope = dict(schema=1, manifest=MANIFEST, lock=LOCK)
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0, b"{}", b"")) as run:
            with self.assertRaises(ValueError):
                ruby.reject_stale_edges("renovo", ".", envelope)
            run.assert_called_once()
        with patch.object(ruby.time, "monotonic", side_effect=[0, 31]), patch.object(subprocess, "run") as run:
            with self.assertRaises(ValueError):
                ruby.reject_stale_edges("renovo", ".", envelope)
            run.assert_not_called()

    def test_trial_checks_both_plans_patch_and_second_pass(self):
        _, literals = ruby.evidence(FILES)
        extracted = [dict(manager="bundler", datasource="rubygems", file="Gemfile",
                          name=name, current=value[0]) for name, value in literals.items()]
        blank = dict(dependencies=3, warnings=[], groups=[])
        updates = [dict(dep=d, next=n) for d, n in zip(extracted, ("~> 2.0", "~> 1.4.0", ">= 2.2.3"))]
        job = dict(workspace=".", manager="bundler", updates=updates)
        plan = {**blank, "groups": [dict(name="ruby-trial", jobs=[job])]}
        held = subprocess.CompletedProcess([], 1, b"", ruby.REVIEWED_ARTIFACT_HOLD)
        actual = [extracted, blank, plan, held, plan, {"Gemfile": UPDATED}, blank]

        def run(outputs):
            responses = [row if isinstance(row, subprocess.CompletedProcess) else
                         subprocess.CompletedProcess([], 0, json.dumps(row).encode(), b"") for row in outputs]
            with patch.object(subprocess, "run", side_effect=responses) as cli:
                report = ruby.trial("renovo", FILES, literals)
                calls = cli.call_args_list
                self.assertEqual([call.args[0][1] for call in calls],
                                 ["extract", "plan", "plan", "patch", "plan", "patch", "plan"])
                self.assertTrue(all(call.kwargs["env"] == {} for call in calls))
                first = json.loads(calls[1].kwargs["input"])
                self.assertEqual(first["config"], "{}")
                self.assertEqual(first["releases"], {"rubygems:alpha": ["1.9.0"], "rubygems:beta": ["1.3.5"],
                                                     "rubygems:gamma": ["2.2.3"]})
                self.assertEqual(json.loads(calls[3].kwargs["input"])["files"], FILES)
                self.assertEqual(json.loads(calls[4].kwargs["input"])["files"], {"Gemfile": MANIFEST})
                self.assertEqual(json.loads(calls[5].kwargs["input"])["files"], {"Gemfile": MANIFEST})
                self.assertEqual(json.loads(calls[6].kwargs["input"])["files"], {**FILES, "Gemfile": UPDATED})
                return report

        self.assertEqual(run(actual), dict(locked_groups=0, controlled_groups=1, locked_patch_held=1,
                                           unlocked_control_groups=1, edits=3, followup_groups=0))
        for index, replacement in enumerate([extracted[:2], plan, blank, {"Gemfile": UPDATED}, blank,
                                              {"Gemfile": UPDATED + "\n"}, plan]):
            with self.subTest(index=index), self.assertRaises(ValueError):
                run(actual[:index] + [replacement] + actual[index + 1:])
        for denied in [subprocess.CompletedProcess([], 1, b"", b"unexpected"),
                       subprocess.CompletedProcess([], 1, b"{}", ruby.REVIEWED_ARTIFACT_HOLD)]:
            with self.assertRaises(ValueError):
                run(actual[:3] + [denied] + actual[4:])

    def test_snapshot_rejects_tampering_and_symlinks_before_invocation(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            project = root / ruby.PROJECT
            project.mkdir()
            inventory = root / "inventory.json"
            for name, data in FILES.items():
                (project / name).write_bytes(data.encode())
            hashes = {name: hashlib.sha256(data.encode()).hexdigest() for name, data in FILES.items()}
            inventory.write_text(json.dumps({ruby.PROJECT: {"files": hashes}}))
            lock = project / "Gemfile.lock"
            with patch.object(ruby, "INVENTORY", inventory), patch.object(ruby, "evidence") as check:
                lock.write_text(LOCK + "\n")
                with self.assertRaises(ValueError):
                    ruby.replay(root, inventory)
                lock.unlink()
                copy = project / "copy"
                copy.write_text(LOCK)
                lock.symlink_to(copy)
                with self.assertRaises(ValueError):
                    ruby.replay(root, inventory)
                check.assert_not_called()


if __name__ == "__main__":
    unittest.main()
