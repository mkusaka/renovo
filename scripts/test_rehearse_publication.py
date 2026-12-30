"""Unit checks for publication rehearsal evidence. No executables are launched."""
import contextlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import rehearse_publication as rehearsal


class Publication(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.state = Path(temp.name) / "exchange"
        self.output = io.StringIO()

    def call(self, role, path, body, *, credential=None, cwd="/", env=None, pending=True, lost=False):
        response = None if lost else {"id": 101}
        steps = [[path, body, response]] if pending else []
        self.state.write_text(json.dumps(dict(role=role, pending=steps, posts=[], calls=[])))
        header = f'header = "Authorization: Bearer synthetic-{credential or role}"\n'
        if body is not None:
            header += "data-binary = " + json.dumps(json.dumps(body)) + "\n"
        argv = ["curl", *rehearsal.OPTIONS, f"https://api.github.com/repos/{rehearsal.REPO}{path}"]
        with patch.object(rehearsal, "STATE", self.state), patch.object(os, "getcwd", return_value=cwd), \
                patch.dict(os.environ, env or {}, clear=True), patch.object(rehearsal.sys, "argv", argv), \
                patch.object(rehearsal.sys, "stdin", io.StringIO(header)), contextlib.redirect_stdout(self.output):
            rehearsal.transport()

    def evidence(self, paths):
        raw = self.state.read_text()
        self.assertNotIn("Bearer", raw)
        self.assertNotIn("synthetic-", raw)
        data = json.loads(raw)
        self.assertEqual(data["calls"], [[os.getppid(), os.getpid()]])
        self.assertEqual(data["posts"], paths)
        return data

    def test_actor_is_a_positive_u64_without_coercion(self):
        for actor in (1, 4, (1 << 64) - 1):
            self.assertTrue(rehearsal.valid_actor(actor))
        for actor in (0, -1, 1 << 64, True, False, "4", 4.0, None):
            self.assertFalse(rehearsal.valid_actor(actor))

    def test_exact_report_types_and_no_duplicate_fields(self):
        expected = {"pull_request": {"number": 1, "draft": True}}
        rehearsal.verify_json(b'{"pull_request":{"draft":true,"number":1}}', expected)
        for raw in (b'{"pull_request":{"number":1,"draft":1}}',
                    b'{"pull_request":{"number":true,"draft":true}}',
                    b'{"pull_request":{"number":2,"number":1,"draft":true}}'):
            with self.assertRaises(ValueError):
                rehearsal.verify_json(raw, expected)

    def test_failed_namespace_or_transport_checks_cannot_look_like_preflight(self):
        for options in (dict(cwd="/other"), dict(env={"UNEXPECTED": "marker"}),
                        dict(credential="stage"), dict(pending=False)):
            with self.subTest(options=options), self.assertRaises(ValueError):
                self.call("status", "", None, **options)
            self.evidence([])
            self.assertEqual(self.output.getvalue(), "")
            self.assertNotIn("marker", self.state.read_text())

    def test_roles_reject_other_write_endpoints_and_unapproved_paths(self):
        for role, path in (("status", "/pulls"), ("status", "/git/trees"), ("draft", "/git/refs"),
                           ("stage", "/pulls"), ("stage", "/unexpected"), ("unknown", "/git/trees")):
            with self.subTest(role=role, path=path), self.assertRaises(ValueError):
                self.call(role, path, {"draft": True})
            self.evidence([])
            self.assertEqual(self.output.getvalue(), "")

    def test_lost_write_still_counts_once_and_read_only_role_can_observe(self):
        with self.assertRaises(SystemExit) as lost:
            self.call("draft", "/pulls", {"draft": True}, lost=True)
        self.assertEqual(lost.exception.code, 28)
        self.assertEqual(self.evidence(["/pulls"])["pending"], [])
        self.assertEqual(self.output.getvalue(), "")
        self.call("status", "/pulls?state=all", None, env={"LC_CTYPE": "C.UTF-8"})
        self.assertEqual(self.evidence([])["pending"], [])
        self.assertEqual(self.output.getvalue(), '{"id": 101}200')
