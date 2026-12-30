"""Offline checks for the upstream source inventory and change detector."""

import contextlib
import io
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import upstream


def fixture():
    entries = dict.fromkeys(("lib/config", "lib/workers", "lib/util", "lib/modules"), "1" * 40)
    for kind in upstream.KINDS:
        entries[f"lib/modules/{kind}/index.ts"] = "2" * 40
        add_module(entries, f"{kind}/example")
    add_module(entries, "manager/custom")
    add_module(entries, "manager/custom/regex")
    add_module(entries, "manager/example/helper")
    add_module(entries, "platform/utils")
    return entries


def add_module(entries, key):
    entries[f"lib/modules/{key}"] = "3" * 40
    entries[f"lib/modules/{key}/index.ts"] = "4" * 40


def response(entries, **metadata):
    rows = [{"path": name, "sha": sha} for name, sha in entries.items()]
    return io.BytesIO(json.dumps({"tree": rows, **metadata}).encode())


def compare(before, after):
    out = io.StringIO()
    replies = [response(before, truncated=False, sha=upstream.REVISION),
               response(after, truncated=False, sha="a" * 40)]
    with patch.object(upstream, "REPORT") as report, patch.object(upstream, "urlopen", side_effect=replies), \
            patch("sys.argv", ["upstream.py", "--compare", "a" * 40]), \
            contextlib.redirect_stdout(out):
        report.read_text.return_value = upstream.render(upstream.inventory(before), before)
        result = upstream.main()
    return result, out.getvalue().splitlines()


class InventoryTests(unittest.TestCase):
    def test_public_module_layout(self):
        found = upstream.inventory(fixture())
        self.assertEqual(
            {key for key in found if not key.startswith("lib/")},
            {"manager/custom.regex", "manager/example", "datasource/example",
             "platform/example", "versioning/example"},
        )

    def test_same_module_names_do_not_hide_a_changed_baseline(self):
        entries = fixture()
        recorded = upstream.render(upstream.inventory(entries), entries)
        self.assertEqual(recorded, upstream.render(upstream.inventory(entries), dict(reversed(entries.items()))))
        for path in ["lib/config", "lib/modules/manager/example", "lib/modules/manager/example/index.ts",
                     "lib/internal/unlisted.ts", "README.md"]:
            changed = {**entries, path: "e" * 40}
            reply = response(changed, truncated=False, sha=upstream.REVISION)
            with self.subTest(path=path), patch.object(upstream, "REPORT") as report, \
                    patch.object(upstream, "urlopen", return_value=reply) as fetch, \
                    patch("sys.argv", ["upstream.py", "--compare", "b" * 40]), \
                    contextlib.redirect_stdout(io.StringIO()) as output:
                report.read_text.return_value = recorded
                with self.assertRaisesRegex(ValueError, "reviewed inventory"):
                    upstream.main()
                fetch.assert_called_once()
                report.write_text.assert_not_called()
                self.assertEqual(output.getvalue(), "")

    def test_same_revision_cannot_have_two_path_sets(self):
        before = fixture()
        after = {**before, "README.md": "c" * 40}
        replies = [response(paths, truncated=False, sha=upstream.REVISION) for paths in (before, after)]
        with patch.object(upstream, "REPORT") as report, patch.object(upstream, "urlopen", side_effect=replies), \
                patch("sys.argv", ["upstream.py", "--compare", upstream.REVISION]):
            report.read_text.return_value = upstream.render(upstream.inventory(before), before)
            with self.assertRaisesRegex(ValueError, "same-revision"):
                upstream.main()

    def test_reordering_is_not_a_change(self):
        entries = fixture()
        self.assertEqual(compare(entries, dict(reversed(entries.items()))), (0, []))

    def test_changed_trees_even_with_unchanged_index(self):
        before = fixture()
        after = before.copy()
        del after["lib/modules/manager/custom/regex/index.ts"]
        del after["lib/modules/manager/custom/regex"]
        add_module(after, "manager/custom/jsonata")
        after["lib/modules/datasource/example"] = "5" * 40
        after["lib/config"] = "6" * 40
        after["lib/modules"] = "7" * 40
        self.assertEqual(compare(before, after), (1, [
            "modified datasource/example", "modified lib/config", "modified lib/modules",
            "added manager/custom.jsonata", "removed manager/custom.regex",
        ]))

    def test_incomplete_tree_fails_closed(self):
        for flags in ({}, {"truncated": True}, {"truncated": None}):
            with self.subTest(flags=flags), patch.object(
                upstream, "urlopen", return_value=response(fixture(), **flags)
            ), self.assertRaisesRegex(ValueError, "incomplete"):
                upstream.tree(upstream.REVISION)

    def test_reject_duplicate_tree_paths_and_invalid_ids_before_comparison(self):
        item = dict(path="lib/modules", sha="a" * 40)
        for rows in [[item, item], [item, dict(item, sha="b" * 40)], [dict(item, sha="0" * 40)],
                     [dict(item, sha="short")], [None], [], {}]:
            reply = io.BytesIO(json.dumps(dict(tree=rows, truncated=False, sha=upstream.REVISION)).encode())
            with patch.object(upstream, "urlopen", return_value=reply), self.assertRaises(ValueError):
                upstream.tree(upstream.REVISION)

    def test_names_must_be_safe_and_unique_after_projection(self):
        for name in ["manager/custom.regex", "manager/injected\nheading", "manager/a`b"]:
            entries = fixture()
            add_module(entries, name)
            with self.assertRaises(ValueError):
                upstream.inventory(entries)

    def test_missing_module_family(self):
        entries = fixture()
        del entries["lib/modules/platform/example/index.ts"]
        with self.assertRaisesRegex(ValueError, "no platform"):
            upstream.inventory(entries)

    def test_ref_must_be_pinned_before_network_access(self):
        with patch.object(upstream, "urlopen") as fetch:
            with self.assertRaises(ValueError):
                upstream.tree("main")
            fetch.assert_not_called()

    def test_duplicate_metadata_and_missing_or_wrong_revision_never_enter_inventory(self):
        revision = upstream.REVISION
        for payload in (response(fixture(), truncated=False).getvalue(),
                        response(fixture(), truncated=False, sha="e" * 40).getvalue(),
                        b'{"sha":"wrong","sha":"' + revision.encode() + b'","tree":[],"truncated":false}'):
            with patch.object(upstream, "urlopen", return_value=io.BytesIO(payload)), self.assertRaises(ValueError):
                upstream.tree(revision)
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            upstream.metadata(io.BytesIO(b'{"tree":[{"path":"x","path":"y"}]}'))

    def test_offline_comparison_binds_each_tree_and_never_fetches(self):
        with TemporaryDirectory() as work, patch.object(upstream, "urlopen") as fetch, \
                patch.object(upstream, "REPORT") as report:
            original, updated = Path(work) / "old", Path(work) / "new"
            before = fixture()
            report.read_text.return_value = upstream.render(upstream.inventory(before), before)
            after = dict(before, **{"lib/config": "9" * 40})
            original.write_bytes(response(before, truncated=False, sha=upstream.REVISION).getvalue())
            updated.write_bytes(response(after, truncated=False, sha="a" * 40).getvalue())
            args = ["upstream.py", "--tree", str(original), "--compare", "a" * 40, "--compare-tree", str(updated)]
            with patch("sys.argv", args), contextlib.redirect_stdout(io.StringIO()) as output:
                self.assertEqual(upstream.main(), 1)
                self.assertEqual(output.getvalue(), "modified lib/config\n")
            deps = dict(before, **{"pnpm-lock.yaml": "8" * 40})
            updated.write_bytes(response(deps, truncated=False, sha="a" * 40).getvalue())
            with patch("sys.argv", args), contextlib.redirect_stdout(io.StringIO()) as output:
                self.assertEqual(upstream.main(), 1)
                self.assertEqual(output.getvalue(), "added pnpm-lock.yaml\n")
            with patch("sys.argv", args[:-1] + [str(original)]), self.assertRaisesRegex(ValueError, "revision"):
                upstream.main()
            with patch("sys.argv", ["upstream.py", "--compare", "0" * 40]), self.assertRaises(ValueError):
                upstream.main()
            fetch.assert_not_called()


if __name__ == "__main__":
    unittest.main()
