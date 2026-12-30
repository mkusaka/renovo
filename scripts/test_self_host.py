import unittest
from self_host import inventory


class SelfHost(unittest.TestCase):
    def test_direct_dependency_version_disambiguation(self):
        manifest = {"package": {"name": "app"},
                    "dependencies": {"local": {"path": ".."},
                                     "alias": {"package": "example", "version": "1"}}}
        app = {"name": "app", "dependencies": ["local", "example 1.1.0"]}
        source = "registry+https://github.com/rust-lang/crates.io-index"
        lock = {"package": [app, {"name": "example", "version": "1.1.0", "source": source},
                            {"name": "example", "version": "2.0.0", "source": source}]}
        self.assertEqual(inventory(manifest, lock), {"example": ("1", "1.1.0")})
        app["dependencies"] = ["local", "example"]
        with self.assertRaises(ValueError):
            inventory(manifest, lock)


class WorkflowSelfHost(unittest.TestCase):
    def test_identical_references_share_a_review_but_not_a_different_tag(self):
        from self_host import pins
        sha = "a" * 40
        line = f"      - uses: actions/checkout@{sha} # v1.2.3\n"
        self.assertEqual(pins(line * 2), {("actions/checkout", sha, "v1.2.3"): 2})
        local = "      - uses: ./.github/actions/build\n"
        self.assertEqual(pins(line + local), pins(line))
        for invalid in ("./../ignored", "./actions/setup-node@v5", "./folder//nested"):
            with self.assertRaises(ValueError):
                pins(line + f"      - uses: {invalid}\n")
        for bad in (line.replace(sha, "v2"), line.replace("v1.2.3", "v1.3.0"),
                    line.replace(sha, "c" * 40), line.replace("# ", "# tag=")):
            with self.assertRaises(ValueError):
                pins(line + bad)

    def test_self_host_rejects_an_automatic_action_or_patched_review(self):
        from unittest.mock import patch
        import self_host
        extra = dict(file="ci.yml", manager="github-actions", name="actions/checkout",
                     datasource="github-tags", current="v1.2.3")
        with patch.object(self_host, "invoke", return_value=[extra]):
            with self.assertRaises(ValueError):
                self_host.no_tag_edits("unused", {}, {}, set())
        with patch.object(self_host, "invoke", return_value={
            "update_type": "digest", "status": "checks_passed", "group": "actions",
            "minimum_group_size": 1, "minimum_age_seconds": 0, "patch": {},
        }):
            with self.assertRaises(ValueError):
                self_host.workflows("unused")

    def test_tag_resolutions_agree_across_files_and_subpaths(self):
        from self_host import checked_pins
        sha = "a" * 40
        line = f"    - uses: taiki-e/install-action@{sha} # v2.91.13\n"
        nested = line.replace("taiki-e/install-action", "Taiki-e/install-action/example")
        files = {"ci.yml": line * 2, "reference.yml": nested, "candidate.yml": line}
        rows = checked_pins(files)
        self.assertEqual([sum(row.values()) for row in rows.values()], [2, 1, 1])
        changed = nested.replace(sha, "b" * 40)
        with self.assertRaises(ValueError):
            checked_pins({**files, "reference.yml": changed})
        with self.assertRaises(ValueError):
            checked_pins({"ci.yml": line.replace(sha, "0" * 40)})
        # Pinact can legitimately resolve a new release to a different commit.
        checked_pins({**files, "reference.yml": changed.replace("v2.91.13", "v2.91.14")})
