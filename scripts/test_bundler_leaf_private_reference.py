"""Fixed normal Podman content image identity spelling checks (no runtime)."""
import json
import unittest
from unittest.mock import patch

import bundler_leaf_private_reference as oracle


class BundlerImageIdentity(unittest.TestCase):
    def test_exact_full_id_spelling_compatibility(self):
        expected="sha256:"+"a"*64
        for spelling in ("a"*64,expected):
            oracle.check_inspected_image(0,json.dumps([{"Id":spelling}]).encode(),expected)
        for raw,reason in [
            ([{"Id":"b"*64}],"image_inspect_identity_mismatch"),
            ([{"Id":"sha256:"+"b"*64}],"image_inspect_identity_mismatch"),
            ([{"Id":"a"*63}],"image_inspect_identity_shape"),
            ([{"Id":"A"*64}],"image_inspect_identity_shape"),
            ([{"Id":"sha512:"+"a"*64}],"image_inspect_identity_shape"),
            ([{"Id":"a"*64},{"Id":"a"*64}],"image_inspect_identity_shape"),
            ([{}],"image_inspect_identity_shape"),
        ]:
            with self.assertRaises(oracle.FixtureFailure) as err:
                oracle.check_inspected_image(0,json.dumps(raw).encode(),expected)
            self.assertEqual(err.exception.report["fixture_failure_reason"],reason)
        with self.assertRaises(oracle.FixtureFailure) as err:
            oracle.check_inspected_image(125,b"",expected)
        self.assertEqual(err.exception.report["fixture_failure_reason"],"image_inspect_command_failed")
        self.assertEqual(err.exception.report["fixture_failure_status"],125)

    def test_both_local_inspections_still_required_and_exact(self):
        expected="sha256:"+"a"*64
        info=json.dumps({"host":{"security":{"rootless":True},"cgroupVersion":"v2"}}).encode()
        def row(value):
            return json.dumps([{"Id":value}]).encode()
        env={"PATH":"/usr/bin:/bin"}
        wanted=[([oracle.PODMAN,"info","--format","json"],env),
                ([oracle.PODMAN,"image","inspect",expected],env),
                ([oracle.PODMAN,"image","inspect",oracle.PIN],env)]
        with patch.object(oracle.os,"getuid",return_value=1000), patch.object(oracle,"bounded") as bounded:
            for second in ("a"*64,expected):
                bounded.reset_mock()
                bounded.side_effect=[(0,info,b""),(0,row("a"*64),b""),(0,row(second),b"")]
                oracle.verify_image(expected,env)
                self.assertEqual([call.args for call in bounded.call_args_list],[tuple(x) for x in wanted])
            bounded.reset_mock()
            bounded.side_effect=[(0,info,b""),(0,row("a"*64),b""),(0,row("b"*64),b"")]
            with self.assertRaises(oracle.FixtureFailure) as err:
                oracle.verify_image(expected,env)
            self.assertEqual(err.exception.report["fixture_failure_stage"],"fixed_digest_inspect")
            self.assertEqual(err.exception.report["fixture_failure_reason"],"image_inspect_identity_mismatch")
            self.assertEqual([call.args for call in bounded.call_args_list],[tuple(x) for x in wanted])
