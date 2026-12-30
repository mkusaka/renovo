"""Independent v1 admission tests for the offline requirements example."""
import itertools
import json
from pathlib import Path
import runpy
import tempfile
import unittest

from wire import exchange, verify_boundaries

SOURCE = Path(__file__).resolve().parents[1] / "examples/provider_requirements.py"
PEER = runpy.run_path(str(SOURCE))
DEP = dict(file="requirements.txt", manager="pip_requirements", datasource="pypi",
           name="widget", current="1.0.0")


def frame(request):
    return json.dumps(dict(min_schema=2, max_schema=2, id=1, request=request)).encode()


class RequirementsPeer(unittest.TestCase):
    def test_named_txt_profiles_are_file_bound_and_never_rewrite_hashes(self):
        text = "widget[cli]==1.0.0 # keep 1.0.0\r\n"
        for path in ("requirements-dev.txt", "ci/requirements.test.txt", "ci/requirements_py312.txt"):
            dep = dict(DEP, file=path)
            request = dict(op="extract", file=path, contents=text)
            self.assertEqual(PEER["answer"](request)["dependencies"], [dep])
            update = dict(op="edit", contents=text, update=dict(dep=dep, next="1.1.0"))
            self.assertEqual(PEER["answer"](update)["contents"], "widget[cli]==1.1.0 # keep 1.0.0\r\n")
            for prefix in ("# --hash=sha256:example\n", "# --require-hashes\n"):
                for operation in (request, update):
                    with self.assertRaises(ValueError):
                        PEER["answer"](dict(operation, contents=prefix + text))
        for name in ("requirements-.txt", "requirements-dev.in", "requirements.ci.old.txt",
                     "requirements.pip", "requirements.txt.lock", "constraints.txt"):
            with self.assertRaises(ValueError):
                PEER["answer"](dict(op="extract", file=name, contents=text))

    def test_invalid_pypi_metadata_cannot_hide_behind_available_files(self):
        def inventory(metadata):
            return PEER["releases"]('{"releases":{"1.2.3":[{},{"metadata":' + metadata + '}]}}')

        for metadata in ("NaN", "Infinity", "-Infinity", "1e999", r'"\ud800"', r'{"\udc00":1}',
                         r'{"x":1,"\u0078":2}', "[" * 124 + "0" + "]" * 124):
            with self.assertRaises(ValueError):
                inventory(metadata)
        for metadata in ("-1.25", r'"\ud800\udc00"', "[" * 123 + "0" + "]" * 123):
            self.assertEqual(inventory(metadata), ["1.2.3"])

    def test_exact_fields_before_negotiation(self):
        fields = dict(file=DEP["file"], contents="widget==1.0.0\n", update=dict(dep=DEP, next="1.1.0"),
                      datasource="pypi", body="{}")
        shapes = dict(describe=set(), extract={"file", "contents"}, edit={"contents", "update"},
                      releases={"datasource", "body"})
        for op, required in shapes.items():
            for flags in itertools.product((False, True), repeat=len(fields)):
                present = {k: v for (k, v), use in zip(fields.items(), flags, strict=True) if use}
                request = dict(present, op=op)
                with self.subTest(op=op, fields=tuple(present)):
                    if present.keys() == required:
                        self.assertEqual(PEER["decode"](frame(request))["request"], request)
                    else:
                        with self.assertRaises(ValueError):
                            PEER["decode"](frame(request))

    def test_invalid_relation_and_path_precedence(self):
        edit = dict(op="edit", contents="widget==1.0.0\n", update=dict(dep=DEP, next="1.1.0"))
        for update in [
            dict(edit["update"], extra=True), dict(edit["update"], next=None),
            dict(edit["update"], dep=dict(DEP, extra=True)), dict(edit["update"], dep=dict(DEP, name=1)),
            dict(edit["update"], dep=dict(DEP, name="\ud800")),
        ]:
            with self.assertRaises(ValueError):
                PEER["decode"](frame(dict(edit, update=update)))
        for path in ["", "a//b", "./b", ".GIT. /b", "a:b", "a\\b", "a\x85b"]:
            self.assertFalse(PEER["valid_path"](dict(op="extract", file=path)))
            self.assertFalse(PEER["valid_path"](dict(edit, update=dict(dep=dict(DEP, file=path)))))
        self.assertTrue(PEER["valid_path"](edit))
        self.assertEqual(PEER["answer"](edit), dict(op="edit", contents="widget==1.1.0\n"))

    @unittest.skipUnless(Path("/usr/bin/python3").exists(), "requires the Linux launcher")
    def test_real_process_boundaries_and_unsigned_fields(self):
        with tempfile.TemporaryDirectory() as directory:
            peer = Path(directory) / "requirements"
            peer.write_bytes(SOURCE.read_bytes())
            peer.chmod(0o500)
            self.assertEqual(verify_boundaries(peer), 16)
            base = b'{"id":0,"min_schema":0,"max_schema":0,"request":{"op":"describe"}}'
            for key in (b"id", b"min_schema", b"max_schema"):
                raw = base.replace(b'"' + key + b'":0', b'"' + key + b'":-0')
                result = exchange(peer, directory, raw)
                self.assertEqual((result.returncode, result.stdout, result.stderr), (1, b"", b""))
            request = dict(op="edit", contents="", update=dict(dep=dict(DEP, file="../x"), next="2.0.0"))
            raw = json.dumps(dict(id=2**64 - 1, min_schema=0, max_schema=65535, request=request)).encode()
            reply = exchange(peer, directory, raw)
            self.assertEqual((reply.returncode, reply.stderr), (0, b""))
            self.assertEqual(json.loads(reply.stdout), dict(schema=1, id=2**64 - 1, result={"Err": "invalid_path"}))
