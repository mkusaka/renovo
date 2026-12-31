import json
import unittest
from unittest.mock import patch

from paired_npm_multifile import SHAPES, digest, encode, fixture, load, paired


class MultiManifest(unittest.TestCase):
    def test_same_count_distinct_paths_and_exact_output(self):
        for name, widths in SHAPES.items():
            raw, expected, updates = fixture(widths)
            files = load(raw)["files"]
            self.assertEqual(set(files), set(expected))
            self.assertEqual(len(updates), 4 if name == "small" else 512)
            self.assertEqual(len({(row[4], row[2]) for row in updates}), len(updates))
            for path, old in files.items():
                new = expected[path]
                self.assertEqual(new.replace("1.0.12", "1.0.0"), old)
                self.assertEqual(json.loads(new)["description"], "keep ^1.0.0 unchanged")

    def test_alternating_orders_and_exact_bytes(self):
        raw, expected, updates = fixture([1, 2])
        jobs = []
        for path in sorted(expected):
            members = [{"dep": dict(manager=m, datasource=d, name=n, current=c, file=f), "next": v}
                       for m, d, n, c, f, v in updates if path == f]
            jobs.append(dict(manager="npm", workspace=path.rpartition("/")[0], updates=members))
        plan = encode(dict(schema=1, groups=[dict(name="weekly", jobs=jobs,
                                                 checked_files=sorted(expected))], warnings=[]))
        suffix = b""

        def runner(args, _work, _env, data, _sampled):
            self.assertEqual(raw, data)
            output = plan if args[1] == "plan" else encode(expected) + (suffix if args[0] == "b" else b"")
            return output, dict(stdout_sha256=digest(output), wall_ns=1000, user_seconds=.1,
                                system_seconds=.2, peak_rss_kib=50)

        with patch("paired_npm_multifile.child", side_effect=runner):
            binaries = {"before": ("a",), "after": ("b",)}
            result = paired(binaries, [1, 2], 2, 0)
            self.assertEqual(result["first"]["order"], ["before", "after"])
            self.assertEqual([row["order"] for row in result["repeated"]],
                             [["after", "before"], ["before", "after"]])
            self.assertEqual(result["summary"]["after"]["samples"], 2)
            suffix = b"\n"
            with self.assertRaises(ValueError):
                paired(binaries, [1, 2], 2, 0)


if __name__ == "__main__":
    unittest.main()
