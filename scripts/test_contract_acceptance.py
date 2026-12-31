import json
import unittest
from contract_acceptance import consume, expected_plan

class ContractAcceptance(unittest.TestCase):
    def test_independent_fixed_schema(self):
        self.assertEqual(len(consume(json.dumps(expected_plan()).encode())), 2)

    def test_bad_schema_and_identity_are_not_consumer_evidence(self):
        for change in (
            lambda v: v.update(schema=2),
            lambda v: v.update(schema=True),
            lambda v: v.update(dependencies=2.0),
            lambda v: v['groups'][0]['checked_files'].append('other'),
            lambda v: v['groups'][0]['jobs'][0]['updates'][0]['dep'].update(name='other'),
            lambda v: v['groups'][0]['jobs'][1]['updates'][0].update(next='not-a-version'),
        ):
            value=expected_plan()
            change(value)
            with self.assertRaises(ValueError):
                consume(json.dumps(value).encode())
