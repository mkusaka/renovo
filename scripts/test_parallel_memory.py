import unittest
from parallel_memory import rollup


class Rollup(unittest.TestCase):
    def test_counts_only_full_rss_and_proportional_totals(self):
        data = "abc [rollup]\nRss: 20 kB\nPss: 12 kB\nPss_Anon: 10 kB\nPss_File: 2 kB\n"
        self.assertEqual(rollup(data), (20, 12))
        for bad in ("", data * 2, data.replace("12", "21"), data.replace("12", "0"),
                    data.replace("12", "１"), data.replace("20", "-1"), data.replace("kB", "B"),
                    data.replace("Pss:", "Pss_File:"), data.replace("Rss:", "RssAnon:")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                rollup(bad)


class Mixed(unittest.TestCase):
    def test_distinct_manager_ownership_even_in_same_directory(self):
        import json
        from copy import deepcopy
        from parallel_memory import mixed_case

        rows = [("npm", "npm", "package.json"), ("bundler", "rubygems", "Gemfile"),
                ("cargo", "crate", "Cargo.toml"), ("dockerfile", "docker", "Dockerfile")]
        for colocated in (True, False):
            data, audit = mixed_case(4, colocated)
            files = sorted(json.loads(data)["files"])
            jobs = []
            for i, (manager, source, filename) in enumerate(rows, 1):
                directory = "jobs/0" if colocated else "jobs/0/" + manager
                dep = dict(manager=manager, datasource=source, current="1.0.0",
                           file=directory + "/" + filename, name="widget")
                jobs.append(dict(manager=manager, workspace=directory,
                                 updates=[dict(dep=dep, next=f"1.{i}.0")]))
            group = dict(name="shared", checked_files=files, jobs=jobs)
            original = dict(schema=1, warnings=[], dependencies=4, groups=[group])
            audit(json.dumps(original).encode(), 4)
            for change in ("target", "duplicate", "missing", "cross", "directory"):
                bad = deepcopy(original)
                batch = bad["groups"][0]["jobs"]
                if change == "target":
                    batch[0]["updates"][0]["next"] = "1.2.0"
                elif change == "duplicate":
                    batch[1] = batch[0]
                elif change == "missing":
                    batch.pop()
                elif change == "cross":
                    batch[1]["updates"] = batch[0]["updates"]
                else:
                    batch[1]["workspace"] = "jobs/1"
                with self.subTest(change=change, colocated=colocated), self.assertRaises(ValueError):
                    audit(json.dumps(bad).encode(), 4)
        for count in (0, 3, 5):
            with self.assertRaises(ValueError):
                mixed_case(count, True)
