from copy import deepcopy
import unittest

from peer_matrix import handshake, release
from public_shadow import CURRENT, inspect, request


class Exchange(unittest.TestCase):
    def test_schema_id_and_versions(self):
        reply = dict(schema=1, id=3, result={"Ok": dict(op="releases", versions=["v1.4.5"])})
        self.assertEqual(release(reply, "npm", 3), "v1.4.5")
        for bad in [dict(reply, schema=2), dict(reply, id=1), dict(reply, extra=1)]:
            with self.assertRaises(ValueError):
                release(bad, "npm", 3)
        with self.assertRaises(ValueError):
            release(reply, "github-digest", 3)

    def test_negotiation_requires_exact_integer_fields_and_complete_capabilities(self):
        last = (1 << 64) - 1
        operations = ["edit", "describe", "releases", "extract"]
        body = dict(op="describe", operations=operations, max_bytes=16 << 20)
        reply = dict(id=last, schema=1, result={"Ok": body})
        handshake(reply, last)
        for bad in (dict(reply, schema=True), dict(reply, id=last - 1),
                    dict(reply, schema=1.0), dict(reply, extra=True)):
            with self.assertRaises(ValueError):
                handshake(bad, last)
        for change in (dict(max_bytes=float(16 << 20)), dict(max_bytes=1024),
                       dict(operations=operations[:-1] + ["edit"]),
                       dict(operations=operations + ["unknown"])):
            with self.assertRaises(ValueError):
                handshake(dict(reply, result={"Ok": dict(body, **change)}), last)
        for wrong in (True, 1.0):
            result = {"Ok": dict(op="releases", versions=["1.4.5"])}
            with self.assertRaises(ValueError):
                release(dict(id=wrong, schema=1, result=result), "npm", 1)

    def test_live_input_is_a_projection(self):
        data = request()
        self.assertEqual(data["snapshot"]["releases"], {})
        self.assertEqual(set(data["snapshot"]["files"]), {"package.json"})
        self.assertEqual({p["package"] for p in data["permits"]}, set(CURRENT))

    def test_group_integrity(self):
        updates = [dict(dep=dict(name=key, current=value, manager="npm", datasource="npm",
                                file="package.json"), next="^8.1.0") for key, value in CURRENT.items()]
        job = dict(manager="npm", workspace=".", updates=updates)
        group = dict(name="runtime (major)", checked_files=["package.json"], jobs=[job])
        plan = dict(dependencies=2, warnings=[], groups=[group])
        self.assertEqual(inspect(plan), dict(jobs=1, groups=1, packages=2))
        for bad in (dict(plan, warnings=["held"]), dict(plan, groups=[]),
                    dict(plan, groups=[group, group]), dict(plan, dependencies=1)):
            with self.assertRaises(ValueError):
                inspect(bad)
        for key, value in [("manager", "bundler"), ("workspace", "nested"), ("updates", [])]:
            bad = deepcopy(plan)
            bad["groups"][0]["jobs"][0][key] = value
            with self.assertRaises(ValueError):
                inspect(bad)

    def test_public_plan_is_reconstructed_and_converges_in_an_offline_catalog(self):
        import json
        from public_shadow import converge
        snapshot = request()["snapshot"]
        targets = {"tslib": "^2.8.1", "compare-versions": "^6.1.1"}
        plan = dict(schema=1, dependencies=2, warnings=[], groups=[])
        final = deepcopy(plan)
        for name, group in zip(CURRENT, ("runtime", "runtime (major)"), strict=True):
            dep = dict(name=name, manager="npm", datasource="npm",
                       current=CURRENT[name], file="package.json")
            job = dict(manager="npm", workspace=".", updates=[dict(dep=dep, next=targets[name])])
            plan["groups"].append(dict(name=group, jobs=[job], checked_files=["package.json"]))
        partial = dict(CURRENT, tslib=targets["tslib"])

        def replay(fault):
            def invoke(state, command, *args):
                self.assertEqual(set(state), {"files", "config", "releases"})
                self.assertEqual(state["releases"]["npm:tslib"], ["2.2.0", "2.8.1"])
                current = json.loads(state["files"]["package.json"])["dependencies"]
                if command == "plan":
                    if current == CURRENT:
                        return final if fault == "selection" else plan
                    self.assertEqual(current, targets)
                    return plan if fault == "repeat" else final
                self.assertEqual(command, "patch")
                if args == ("runtime",):
                    updated = targets if fault == "unrelated" else partial
                else:
                    self.assertEqual(current, partial)
                    self.assertEqual(args, ("runtime (major)",))
                    updated = targets
                return {"package.json": json.dumps(dict(dependencies=updated))}
            converge(snapshot, plan, invoke)

        replay(None)
        for fault in ("selection", "unrelated", "repeat"):
            with self.assertRaises(ValueError):
                replay(fault)
