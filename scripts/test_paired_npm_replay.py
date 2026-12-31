import unittest
from unittest.mock import patch

from paired_npm_replay import (
    CALLS, SHAPES, case, checked_samples, encode, fixture, load, payload, summarize,
)


class DirectReplay(unittest.TestCase):
    def setUp(self):
        self.data, self.expected, self.updates = fixture(SHAPES["small"])
        self.jobs = []
        for path in sorted(self.expected):
            rows = [dict(dep=dict(manager=m, datasource=d, name=n, current=c, file=f), next=v)
                    for m, d, n, c, f, v in self.updates if path == f]
            self.jobs.append(dict(manager="npm", workspace=path.rpartition("/")[0], updates=rows))

    def plan(self):
        return encode(dict(schema=1, warnings=[],
                           groups=[dict(name="weekly", jobs=self.jobs, checked_files=sorted(self.expected))]))

    def test_actual_job_order_is_retained(self):
        blob = payload(self.data, self.expected, self.updates, self.plan(), CALLS["small"])
        trial = load(blob)
        self.assertEqual(trial["files"], load(self.data)["files"])
        self.assertEqual(trial["expected"], self.expected)
        self.assertEqual(trial["group"]["updates"], [r for job in self.jobs for r in job["updates"]])
        self.jobs.reverse()
        with self.assertRaises(ValueError):
            payload(self.data, self.expected, self.updates, self.plan(), CALLS["small"])

    def test_exact_patch_and_all_samples_required(self):
        def result(patch, values):
            return checked_samples(encode(dict(patch=patch, samples_ns=values)), self.expected, 2)

        self.assertEqual(result(self.expected, [5, 6]), [5, 6])
        for values in ([5], [True, 6], [0, 6]):
            with self.assertRaises(ValueError):
                result(self.expected, values)
        with self.assertRaises(ValueError):
            result({path: body + "\n" for path, body in self.expected.items()}, [5, 6])

    def test_per_child_means_and_balanced_order(self):
        values = summarize([dict(before=[1000, 5000], after=[1500, 500]),
                            dict(before=[1000, 3000], after=[4000, 2000])])
        self.assertEqual(values["before"], dict(median_us=2.5, p95_us=3))
        self.assertEqual(values["median_paired_change_us"], -.5)
        self.assertEqual(values["faster_pairs"], 1)

        def runner(command, _cwd, _env, data, _sample):
            if len(command) > 1:
                self.assertEqual(data, self.data)
                return (self.plan() if command[1] == "plan" else encode(self.expected)), {}
            trial = load(data)
            self.assertEqual(trial["iterations"], CALLS["small"])
            return encode(dict(patch=self.expected, samples_ns=[20] * trial["iterations"])), {}

        with patch("paired_npm_replay.child", side_effect=runner):
            sides = {"before": ("b",), "after": ("a",)}
            report = case(sides, sides, "small", 2, 1)
        self.assertEqual([p["order"] for p in report["pairs"]], [["after", "before"], ["before", "after"]])
        self.assertEqual(report["summary"]["pairs"], 2)


if __name__ == "__main__":
    unittest.main()
