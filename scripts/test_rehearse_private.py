"""Exercise the offline inspection sequence without running any tools."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import rehearse_private as rehearsal


class ScopeRecovery(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        root = patch.object(rehearsal, "ROOT", self.root)
        root.start()
        self.addCleanup(root.stop)
        self.control = {}
        for directory in ("output", "launches", "secrets", "state"):
            path = self.root / directory
            path.mkdir()
            self.control[directory] = str(path)
        self.control["policy"] = str(self.root / "grant")
        self.binding = self.root / "secrets" / "only-bundler"
        self.binding.write_bytes(b"bundler")
        self.binding.with_name("only-npm").write_bytes(b"npm")

    def exercise(self, invoke, *, switch=False):
        with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
            return rehearsal.inspect_scopes(self.control, b'{"issued_at":1000}', b"batch", switch=switch)

    def test_hub_grants_require_exact_calls_and_reject_transport_on_scope_mismatch(self):
        def run(mode):
            counts = [0, 0, 0]
            calls = self.root / "hub-calls"
            fixture = self.root / "hub-case"

            def invoke(args, **options):
                self.assertEqual(args, ["/renovo", "lookup-paired"])
                request = json.loads(options["input"])
                case = json.loads(fixture.read_bytes())
                self.assertEqual(options["env"], {})
                self.assertEqual(request["grant"]["scope"], request["job"])
                self.assertEqual(request["grant"]["endpoint"], case["endpoint"])
                image = request["job"]["package"].removeprefix("docker.io/")
                if "/" not in image:
                    image = "library/" + image
                namespace, name = image.split("/", 1)
                valid = case["endpoint"].rstrip("/") in (
                    f"https://hub.docker.com/v2/repositories/{image}/tags",
                    f"https://hub.docker.com/v2/namespaces/{namespace}/repositories/{name}/tags",
                )
                if valid or mode == "extra":
                    calls.write_bytes(b"x" if mode == "partial" else b"x+")
                page = case["page"]
                complete = (page.get("count") == 1 and page.get("next") is None
                            and page.get("previous") is None)
                if valid and (complete or mode == "accept-partial"):
                    counts[0] += 1
                    return subprocess.CompletedProcess(args, 0, b'["1.2.3"]', b"")
                counts[1 if valid else 2] += 1
                return subprocess.CompletedProcess(args, 1, b"", b"renovo: paired metadata lookup failed\n")

            with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
                rehearsal.hub_aliases()
            return counts

        self.assertEqual(run("normal"), [8, 4, 5])
        for mode in ("extra", "partial", "accept-partial"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                run(mode)
            self.assertFalse((self.root / "hub-case").exists())
            self.assertFalse((self.root / "hub-calls").exists())

    def test_registry_pairs_deny_cross_manager_and_sibling_urls_before_transport(self):
        npm = "https://registry.npmjs.org/demo"
        gems = "https://rubygems.org/api/v1/versions/rake.json"
        fixture = self.root / "registry-case"
        calls = self.root / "registry-calls"

        def exercise(failure=None):
            seen = []

            def invoke(args, **options):
                self.assertEqual(args, ["/renovo", "lookup-paired"])
                self.assertEqual(options["env"], {})
                self.assertTrue(options["close_fds"] and options["capture_output"])
                request = json.loads(options["input"])
                manager = fixture.read_text()
                job = request["job"]
                endpoint = request["grant"]["endpoint"]
                self.assertEqual(job, request["grant"]["scope"])
                self.assertEqual(job["manager"], manager)
                self.assertEqual(request["bearer"], "synthetic-" + manager)
                self.assertEqual(request["grant"]["mode"], "bearer")
                source, package, url, version = {
                    "npm": ("npm", "demo", npm, "1.1.0"),
                    "bundler": ("rubygems", "rake", gems, "13.2.1"),
                }[manager]
                self.assertEqual((job["datasource"], job["package"]), (source, package))
                self.assertEqual(calls.read_bytes(), b"")
                seen.append((manager, endpoint))
                if endpoint == url:
                    calls.write_bytes(b"x" if failure == "partial" else b"x+")
                    data = ["wrong"] if failure == "response" else [version]
                    return subprocess.CompletedProcess(args, 0, json.dumps(data).encode(), b"")
                if failure == "late":
                    calls.write_bytes(b"x")
                err = b"marker" if failure == "details" else b"renovo: paired metadata lookup failed\n"
                return subprocess.CompletedProcess(args, 1, b"", err)

            with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
                rehearsal.registry_pairs()
            return seen

        self.assertEqual(exercise(), [
            ("npm", npm), ("npm", gems), ("npm", "https://registry.npmjs.org/sibling"),
            ("bundler", gems), ("bundler", npm),
            ("bundler", "https://rubygems.org/api/v1/versions/sibling.json"),
        ])
        for failure in ("partial", "response", "late", "details"):
            with self.subTest(failure=failure), self.assertRaises(ValueError):
                exercise(failure)
            self.assertFalse(fixture.exists() or calls.exists())

    def test_route_checks_fail_on_tool_start_or_ambiguous_diagnostics(self):
        marker = self.root / "inspecting"
        unexpected = self.root / "unexpected-tool"

        def exercise(failure=None):
            decisions = []

            def invoke(args, **options):
                self.assertTrue(marker.is_file())
                self.assertEqual(args, ["/renovo", "lookup", "--check-route"])
                self.assertEqual(options["env"], {})
                self.assertTrue(options["capture_output"] and options["close_fds"])
                message = json.loads(options["input"])
                allowed = message["job"] == message["grant"]["scope"] and "bearer" not in message
                decisions.append((message["job"]["manager"], message["grant"]["mode"], allowed))
                if failure == ("launch-success" if allowed else "launch-denied"):
                    unexpected.touch()
                if allowed:
                    out = b'{"routes_checked":1}'
                    if failure == "duplicate":
                        out = b'{"routes_checked":0,"routes_checked":1}'
                    return subprocess.CompletedProcess(args, 0, out, b"")
                err = b"marker" if failure == "diagnostic" else b"renovo: metadata route check failed\n"
                return subprocess.CompletedProcess(args, 1, b"", err)

            with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
                rehearsal.route_checks()
            return decisions

        self.assertEqual(exercise(), [("npm", "public", True), ("npm", "bearer", True),
                                      ("npm", "bearer", False), ("npm", "bearer", False),
                                      ("pep621", "bearer", True)])
        for failure in ("launch-success", "launch-denied", "duplicate", "diagnostic"):
            with self.subTest(failure=failure), self.assertRaises(ValueError):
                exercise(failure)
            self.assertFalse(marker.exists())
            unexpected.unlink(missing_ok=True)

    def test_paired_worker_contract_rejects_shared_or_incomplete_runs(self):
        _, body = rehearsal.workload()
        jobs = self.root / "worker-case"
        events = self.root / "worker-calls"
        markers = [self.root / "pair-npm", self.root / "pair-bundler"]

        def exercise(failure=None):
            seen = []

            def invoke(args, **options):
                mode = json.loads(jobs.read_bytes())["paired"]
                seen.append(mode)
                denied = mode in ("capacity", "image")
                command = "artifacts" if mode == "files" else "artifact-memory"
                self.assertEqual(args, ["/renovo", "artifact-stats" if denied else command])
                self.assertEqual(options["env"], {})
                batch = json.loads(options["input"])
                self.assertEqual(batch["files"], {
                    "apps/site/package.json": rehearsal.MANIFEST,
                    "apps/site/package-lock.json": "previous-npm",
                    "services/api/Gemfile": rehearsal.GEMFILE,
                    "services/api/Gemfile.lock": "previous-bundler",
                })
                self.assertEqual(batch["workers"], 2)
                self.assertEqual(batch["managers"]["npm"]["memory_mib"], 128)
                self.assertEqual(batch["managers"]["bundler"]["memory_mib"], 96)
                if denied:
                    capacity = mode == "capacity"
                    self.assertEqual(batch["capacity_mib"], 127 if capacity else 128)
                    self.assertEqual(batch["managers"]["npm"]["image"],
                                     rehearsal.IMAGES["npm"] if capacity else "fixture:latest")
                    self.assertEqual(batch["managers"]["bundler"]["image"], rehearsal.IMAGES["bundler"])
                    if failure == "early-" + mode:
                        events.write_bytes(b"i")
                    if failure == "marker":
                        markers[0].write_text("unused")
                    stats = dict(queued_jobs=int(failure == "admitted"), queued_mib=0, pending_jobs=0,
                                 pending_mib=0, peak_reserved_mib=0, peak_outstanding_jobs=0,
                                 budget_stalls=0, accepted_jobs=0, reserved_at_exit_mib=0)
                    report = dict(schema=1, success=False, stats=stats)
                    if failure == "details":
                        report["manager"] = "npm"
                    error = b"invalid artifact batch" if capacity else b"artifact batch failed"
                    return subprocess.CompletedProcess(args, 1, rehearsal.encode(report),
                                                       b"renovo: " + error + b"\n")
                serial = mode in ("serial", "excess")
                self.assertEqual(batch["capacity_mib"], 128 if serial else 224)
                prefix = "" if failure == "fixed" else mode
                markers[0].write_text(prefix + "first")
                markers[1].write_text(prefix + ("first" if failure == "reuse" else "second"))
                events.write_bytes(b"ir+ir+" if serial and failure != "overlap" else b"iirr++")
                if mode == "excess":
                    if failure == "incomplete":
                        events.write_bytes(b"ir+ir")
                    return subprocess.CompletedProcess(args, 1, b"partial" if failure == "leak" else b"",
                                                       b"renovo: artifact batch failed\n")
                if mode == "files":
                    result = {"apps/site/package-lock.json": rehearsal.LOCKS["package-lock.json"],
                              "services/api/Gemfile.lock": rehearsal.LOCKS["Gemfile.lock"]}
                    if failure == "cross":
                        result["apps/site/package-lock.json"] = result["services/api/Gemfile.lock"]
                else:
                    stats = dict(queued_jobs=2, queued_mib=224, pending_jobs=0, pending_mib=0,
                                 peak_reserved_mib=128 if serial else 224, accepted_jobs=2,
                                 peak_outstanding_jobs=1 if serial else 2, budget_stalls=int(serial),
                                 reserved_at_exit_mib=128 if failure == "reserved" else 0)
                    workers = [dict(maximum_bytes=100663296, peak_bytes=4096),
                               dict(maximum_bytes=134217728, peak_bytes=8192)]
                    if failure == "swap":
                        workers[0]["maximum_bytes"] = workers[1]["maximum_bytes"]
                    result = dict(schema=1, stats=stats, workers=workers, largest_worker_peak_bytes=8192)
                return subprocess.CompletedProcess(args, 0, rehearsal.encode(result), b"")

            with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
                rehearsal.paired_workers(body)
            return seen

        self.assertEqual(exercise(), ["files", "parallel", "serial", "excess", "capacity", "image"])
        for failure in ("reuse", "fixed", "overlap", "incomplete", "leak", "cross", "reserved", "swap",
                        "early-capacity", "early-image", "marker", "admitted", "details"):
            with self.subTest(failure=failure), self.assertRaises(ValueError):
                exercise(failure)
            self.assertFalse(any(path.exists() for path in [jobs, events, *markers]))

    def test_worker_source_checks_require_completed_resolver_output(self):
        _, body = rehearsal.workload()
        fixture = self.root / "worker-case"
        calls = self.root / "worker-calls"

        def exercise(failure=None):
            observed = []

            def invoke(args, **options):
                self.assertEqual(args, ["/renovo", "artifacts"])
                self.assertEqual(options["env"], {})
                case = json.loads(fixture.read_bytes())
                batch = json.loads(options["input"])
                self.assertEqual(list(batch["managers"]), [case["manager"]])
                reply = case["reply"]
                if case["manager"] == "npm":
                    lock = "package-lock.json"
                    prior = json.loads(batch["files"][lock])
                    self.assertEqual(case["prior"], batch["files"][lock])
                    self.assertEqual(prior["packages"][""]["dependencies"]["demo"], "1.0.0")
                    prior["packages"][""]["dependencies"]["demo"] = "1.1.0"
                    self.assertEqual(prior, json.loads(reply))
                    source = prior["packages"]["node_modules/demo"]["resolved"].split(":")[0]
                else:
                    lock = "Gemfile.lock"
                    self.assertEqual(list(batch["files"]), ["Gemfile"])
                    self.assertEqual(case["prior"], "")
                    source = reply.splitlines()[0]
                observed.append(source)
                valid = source in ("https", "GEM")
                calls.write_bytes(b"ir+" if valid or failure != "early" else b"ir")
                if valid or failure == "accepted":
                    return subprocess.CompletedProcess(args, 0, rehearsal.encode({lock: reply}), b"")
                return subprocess.CompletedProcess(args, 1, b"leak" if failure == "partial" else b"",
                                                   b"renovo: artifact batch failed\n")

            with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
                rehearsal.worker_sources(body)
            return observed

        self.assertEqual(exercise(), ["https", "file", "GEM", "PATH", "GIT", "PLUGIN SOURCE"])
        for failure in ("early", "accepted", "partial"):
            with self.subTest(failure=failure), self.assertRaises(ValueError):
                exercise(failure)
            self.assertFalse(fixture.exists())
            self.assertFalse(calls.exists())

    def test_child_evidence_requires_unique_fields_and_exact_json_types(self):
        expected = dict(schema=1, stats=dict(success=True))
        rehearsal.expect_record(b'{"stats":{"success":true},"schema":1}', expected)
        for data in (b'{"schema":1,"stats":{"success":1}}',
                     b'{"schema":true,"stats":{"success":true}}',
                     b'{"schema":1.0,"stats":{"success":true}}',
                     b'{"schema":1,"stats":{"success":false,"success":true}}',
                     b'{"schema":1,"stats":{"success":true}}' + b' ' * 4096):
            with self.subTest(data=data[:60]), self.assertRaises(ValueError):
                rehearsal.expect_record(data, expected)

    def test_child_tools_require_only_standard_inheritable_descriptors(self):
        with patch.object(rehearsal.os, "listdir", return_value=["0", "1", "2", "3", "4"]), \
                patch.object(rehearsal.os, "get_inheritable") as flag:
            flag.side_effect = [False, OSError(9, "enumerator closed")]
            rehearsal.check_descriptors()
            self.assertEqual([item.args[0] for item in flag.call_args_list], [3, 4])
            for value in (True, OSError(13, "inaccessible")):
                flag.side_effect = [value]
                with self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                    rehearsal.check_descriptors()

    def test_switch_uses_same_state_for_each_selection_and_stops_on_replay(self):
        seen = set()
        selections = []
        versions = {}

        def invoke(args, **options):
            control = json.loads(options["input"].split(b"\n", 1)[0])
            self.assertEqual(control["state"], self.control["state"])
            pin = control["policy_sha256"]
            fresh = pin not in seen
            seen.add(pin)
            if fresh:
                (self.root / "state" / ("used-" + pin)).touch(mode=0o600, exist_ok=False)
            if args[0] != "/renovo":
                selected = os.readlink(args[0])
                if selected == "/previous":
                    self.assertEqual(control["schema"], 1)
                    self.assertIs(control["scoped_credentials"], True)
                else:
                    self.assertEqual(selected, "/renovo")
                    self.assertEqual(control["schema"], 2)
                    self.assertNotIn("scoped_credentials", control)
                grant = Path(control["policy"]).read_bytes()
                self.assertEqual(json.loads(grant)["schema"], 3)
                self.assertEqual(rehearsal.sha256(grant).hexdigest(), pin)
                versions.setdefault(pin, []).append(control["schema"])
                selections.append((selected, fresh))
                if not fresh and accept_replay:
                    fresh = True
            if fresh and self.binding.read_bytes() == b"bundler" and "--check-scopes" in args:
                return subprocess.CompletedProcess(args, 0, b'{"schema":1,"offline":true,"scopes_checked":2}', b"")
            return subprocess.CompletedProcess(args, 1, b"", b"renovo: private artifact batch failed\n")

        accept_replay = False
        self.assertEqual(self.exercise(invoke, switch=True)["switch"], dict(selections=3, replay_denials=3))
        self.assertEqual(selections, [("/previous", True), ("/renovo", False), ("/renovo", True),
                                      ("/previous", False), ("/previous", False), ("/previous", True)])
        self.assertEqual(list(versions.values()), [[1, 2, 1], [2, 1], [1]])
        for marker in (self.root / "state").iterdir():
            marker.unlink()
        seen.clear()
        selections.clear()
        versions.clear()
        accept_replay = True
        with self.assertRaises(ValueError):
            self.exercise(invoke, switch=True)
        self.assertEqual(len(selections), 2)

    def test_repaired_binding_requires_a_fresh_pin(self):
        seen = set()
        calls = []

        def invoke(args, **options):
            self.assertTrue((self.root / "inspecting").exists())
            self.assertEqual(options["env"], {})
            self.assertTrue(options["capture_output"])
            control, batch = options["input"].split(b"\n", 1)
            self.assertEqual(batch, b"batch")
            control = json.loads(control)
            data = Path(control["policy"]).read_bytes()
            self.assertEqual(json.loads(data)["schema"], 3)
            self.assertEqual(rehearsal.sha256(data).hexdigest(), control["policy_sha256"])
            fresh = data not in seen
            seen.add(data)
            if fresh:
                (self.root / "state" / ("used-" + control["policy_sha256"])).touch(mode=0o600, exist_ok=False)
            correct = self.binding.read_bytes() == b"bundler"
            check_only = args[2:] == ["--check-scopes"]
            calls.append((fresh, correct, check_only))
            if fresh and correct and check_only:
                return subprocess.CompletedProcess(args, 0, b'{"schema":1,"offline":true,"scopes_checked":2}', b"")
            return subprocess.CompletedProcess(args, 1, b"", b"renovo: private artifact batch failed\n")

        self.assertEqual(self.exercise(invoke), dict(scopes_checked=2, stale_denials=1,
                                                    replay_denials=1, dispatch_denials=1))
        self.assertEqual(calls, [(True, False, True), (False, True, True),
                                 (True, True, True), (True, True, False)])
        self.assertFalse((self.root / "inspecting").exists())

    def test_generic_denial_without_a_stable_replay_marker_is_insufficient(self):
        for failure in ("missing", "replaced", "nonempty", "linked"):
            calls = []

            def invoke(args, **options):
                pin = json.loads(options["input"].split(b"\n", 1)[0])["policy_sha256"]
                marker = self.root / "state" / ("used-" + pin)
                calls.append(pin)
                if marker.exists():
                    marker.rename(self.root / "old")
                if failure != "missing":
                    marker.touch(mode=0o600, exist_ok=False)
                if failure == "nonempty":
                    marker.write_bytes(b"x")
                if failure == "linked":
                    (self.root / "link").hardlink_to(marker)
                return subprocess.CompletedProcess(args, 1, b"", b"renovo: private artifact batch failed\n")

            with self.subTest(failure=failure), self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                self.exercise(invoke)
            self.assertEqual(len(calls), 2 if failure == "replaced" else 1)
            for marker in (self.root / "state").iterdir():
                marker.unlink()

    def test_busy_ledger_rejects_claim_before_approval_is_consumed(self):
        import fcntl
        request = dict(self.control, policy_sha256="a"*64)
        pin = self.root / "state" / ("used-" + request["policy_sha256"])
        fd = os.open(request["launches"], os.O_RDONLY | os.O_DIRECTORY)
        self.addCleanup(os.close, fd)

        def invoke(args, **options):
            self.assertTrue(options["close_fds"])
            self.assertEqual(options["input"], rehearsal.encode(request) + b"\nbatch")
            with self.assertRaises(BlockingIOError):
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            if spent:
                pin.touch(exist_ok=False)
            out = b""
            if args[-1] == "--stats":
                stats = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                             peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                             accepted_jobs=0, reserved_at_exit_mib=0)
                out = rehearsal.encode(dict(schema=1, success=False, stats=stats, artifacts=None))
            return subprocess.CompletedProcess(args, 1, out, b"renovo: private artifact batch failed\n")

        with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
            spent = False
            self.assertEqual(rehearsal.reject_busy_ledger(request, b"batch"), 2)
            spent = True
            with self.assertRaises(ValueError):
                rehearsal.reject_busy_ledger(request, b"batch")
        self.assertFalse((self.root / "inspecting").exists())
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_invalid_worker_inputs_are_reapproved_and_denied_before_launch(self):
        routes, body = rehearsal.workload()
        base = rehearsal.encode(dict(routes=routes))
        self.control["repository"] = "example/fixture"
        variants = []
        seen = set()

        def invoke(args, **options):
            header, batch = options["input"].split(b"\n", 1)
            request = json.loads(header)
            grant = Path(request["policy"]).read_bytes()
            policy = json.loads(grant)
            pin = rehearsal.sha256(grant).hexdigest()
            self.assertEqual(pin, request["policy_sha256"])
            self.assertEqual(policy["batch_sha256"], rehearsal.sha256(batch).hexdigest())
            self.assertNotEqual(batch, body)
            request_body = json.loads(batch)
            if "pep621" in request_body["managers"]:
                route = policy["routes"][-1]
                self.assertEqual((route["manager"], route["workspace"], route["datasource"]),
                                 ("pep621", "tools", "pypi"))
                binding = dict(route, schema=1, repository=request["repository"])
                self.assertEqual((self.root / "secrets" / "only-pep621").read_bytes(),
                                 rehearsal.encode(binding) + b"\nsynthetic-pep621")
                variants.append("unsupported")
            elif request_body["managers"]["npm"]["memory_mib"] > request_body["capacity_mib"]:
                self.assertLessEqual(request_body["managers"]["bundler"]["memory_mib"],
                                     request_body["capacity_mib"])
                variants.append("oversized")
            else:
                variants.append("edits")
            self.assertNotIn(pin, seen)
            seen.add(pin)
            (self.root / "state" / ("used-" + pin)).touch(mode=0o600, exist_ok=False)
            if policy["schema"] == 2:
                self.assertEqual(args[-1], "--stats")
                stats = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                             peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                             accepted_jobs=0, reserved_at_exit_mib=0)
                output = rehearsal.encode(dict(schema=1, success=False, stats=stats, artifacts=None))
            else:
                self.assertEqual((policy["schema"], args[-1]), (3, "--check-scopes"))
                output = b""
            return subprocess.CompletedProcess(args, 1, output, b"renovo: private artifact batch failed\n")

        with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
            self.assertEqual(rehearsal.reject_invalid_edits(self.control, base, body), 8)
        self.assertEqual(len(seen), 8)
        self.assertEqual(variants, ["edits"]*4 + ["oversized"]*2 + ["unsupported"]*2)
        self.assertFalse((self.root / "secrets" / "only-pep621").exists())
        self.assertEqual({p.name for p in (self.root / "state").iterdir()}, {"used-" + pin for pin in seen})
        self.assertFalse((self.root / "inspecting").exists())

        with patch.object(rehearsal.subprocess, "run") as retry:
            with self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                rehearsal.reject_invalid_edits(self.control, base, body)
            retry.assert_not_called()
        self.assertFalse((self.root / "inspecting").exists())

    def test_dispatch_cannot_open_a_transport_on_legacy_bearer_fallback(self):
        def invoke(args, **options):
            self.assertTrue((self.root / "inspecting").exists())
            header, body = options["input"].split(b"\n", 1)
            request = json.loads(header)
            self.assertEqual(request["schema"], 2)
            self.assertNotIn("scoped_credentials", request)
            digest = request["policy_sha256"]
            grant = Path(request["policy"]).read_bytes()
            self.assertEqual(rehearsal.sha256(grant).hexdigest(), digest)
            (self.root / "state" / ("used-" + digest)).touch(mode=0o600, exist_ok=False)
            if Path(request["policy"]).name == "raw":
                self.assertEqual(json.loads(grant)["batch_sha256"], rehearsal.sha256(body).hexdigest())
                for manager in rehearsal.IMAGES:
                    path = Path(request["secrets"]) / ("only-" + manager)
                    self.assertEqual(path.read_bytes(), b"synthetic-" + manager.encode())
                (self.root / "unexpected-tool").touch()
            stats = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                         peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                         accepted_jobs=0, reserved_at_exit_mib=0)
            output = rehearsal.encode(dict(schema=1, success=False, stats=stats, artifacts=None))
            return subprocess.CompletedProcess(args, 1, output, b"renovo: private artifact batch failed\n")

        with tempfile.TemporaryDirectory() as directory, patch.object(rehearsal, "ROOT", Path(directory)), \
                patch.object(rehearsal.subprocess, "run", side_effect=invoke), patch.object(rehearsal.os, "umask"):
            self.root = Path(directory)
            with self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                rehearsal.exercise()
            self.assertTrue((self.root / "unexpected-tool").exists())
            self.assertFalse((self.root / "inspecting").exists())

    def test_unexpected_tool_or_private_output_stops_the_rehearsal(self):
        for failure in ("tool", "stdout", "stderr", "artifact", "launch"):
            def invoke(args, **options):
                pin = json.loads(options["input"].split(b"\n", 1)[0])["policy_sha256"]
                (self.root / "state" / ("used-" + pin)).touch(mode=0o600, exist_ok=False)
                if failure == "tool":
                    (self.root / "unexpected-tool").touch()
                if failure in ("artifact", "launch"):
                    (self.root / ("output" if failure == "artifact" else "launches") / "marker").touch()
                return subprocess.CompletedProcess(args, 1, b"private" if failure == "stdout" else b"",
                    b"private" if failure == "stderr" else b"renovo: private artifact batch failed\n")

            with self.subTest(failure=failure), self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                self.exercise(invoke)
            self.assertEqual(self.binding.read_bytes(), b"bundler")
            self.assertFalse((self.root / "inspecting").exists())
            for marker in (self.root / "state").iterdir():
                marker.unlink()
            for path in ("inspect-0", "unexpected-tool", "output/marker", "launches/marker"):
                (self.root / path).unlink(missing_ok=True)
