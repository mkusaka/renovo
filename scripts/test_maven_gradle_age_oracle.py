import copy
import unittest

from maven_gradle_age_oracle import MANAGER, NOW, cases, check_source


def expected(scenario):
    epoch = scenario["expected_epoch"]
    observations = {}
    for kind, current, target in [("maven", "1.0.0", "1.0.1"),
                                  ("gradle", "8.5.0", "8.5.1")]:
        observations[kind] = [dict(version=current, epoch=NOW - 864000)]
        if scenario["present"]:
            observations[kind].append(dict(version=target, epoch=epoch))
    groups = []
    missing = []
    for manager, dep in MANAGER.items():
        if not scenario["present"]:
            continue
        if epoch is None:
            missing.append(dep["datasource"] + ":" + dep["name"])
        elif NOW - epoch >= 100:
            groups.append(dict(name=manager, updates=[dict(dep={
                "manager": manager, **{key: dep[key] for key in
                                      ("name", "datasource", "current", "file")}
            }, next=dep["target"])]))
    return dict(observations=observations, groups=groups, missing=missing)


class MavenGradleAgeTests(unittest.TestCase):
    def setUp(self):
        self.scenarios = list(cases())
        self.reference = [expected(scenario) for scenario in self.scenarios]

    def test_fixed_age_edges_and_old_response_difference(self):
        check_source(self.scenarios, self.reference)
        for new, old in [(0, 5), (1, 6), (2, 7), (3, 8)]:
            self.assertNotEqual(self.scenarios[new]["mavenXml"], self.scenarios[old]["mavenXml"])
            self.assertNotEqual(self.scenarios[new]["metadataModified"],
                                self.scenarios[old]["metadataModified"])
            self.assertEqual(self.scenarios[new]["gradleReleases"],
                             self.scenarios[old]["gradleReleases"])
            self.assertEqual(self.reference[new], self.reference[old])
        self.assertFalse(self.reference[-1]["groups"])
        self.assertFalse(self.reference[-1]["missing"])
        self.assertEqual(len(self.reference[-1]["observations"]["maven"]), 1)

    def test_incorrect_timestamps_and_source_status_fail(self):
        for row, mutate in [
            (0, lambda data: data["observations"]["maven"][1].update(epoch=NOW - 100)),
            (1, lambda data: data["groups"][0].update(name="wrong-group")),
            (3, lambda data: data["missing"].pop()),
            (9, lambda data: data["observations"]["gradle"].append(
                dict(version="8.5.1", epoch=NOW - 100))),
        ]:
            wrong = copy.deepcopy(self.reference)
            mutate(wrong[row])
            with self.assertRaises(ValueError):
                check_source(self.scenarios, wrong)


if __name__ == "__main__":
    unittest.main()
