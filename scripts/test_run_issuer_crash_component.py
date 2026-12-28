"""A slow verification RPC must not count toward the successor's drain."""

import unittest
from unittest.mock import Mock, patch

import run_issuer_crash_component as component


class SuccessorDrainTests(unittest.TestCase):
    def setUp(self):
        self.run_fixture = Mock(plan={"drain_ms": 8000})
        self.successor = object()
        self.reference = {"command_id": "stop"}
        self.pending = {
            "ok": False,
            "error": "database reported UNAVAILABLE: exact fence drain has not completed; retry the same identity",
        }

    def begin(self, call):
        return component.Run.begin_successor_drain(
            self.run_fixture, call, self.successor, self.reference
        )

    def test_slow_request_does_not_shorten_grace(self):
        clock = Mock(return_value=10.0)

        def verify(op, member, key, reference):
            self.assertEqual(
                (op, member, key, reference), ("verify", self.successor, "reference", self.reference)
            )
            clock.return_value += 0.318
            return self.pending

        with patch.object(component.time, "monotonic", clock):
            deadline = self.begin(verify)
        self.assertAlmostEqual(deadline, 18.318)
        self.run_fixture.record.assert_called_once_with("successor-fresh-grace-refusal", self.pending)

    def test_success_and_unrelated_refusals_cannot_start_a_drain(self):
        for reply in ({"ok": True}, {"ok": False, "error": "issuer drain term changed"}):
            with self.subTest(reply=reply), self.assertRaises(AssertionError):
                self.begin(Mock(return_value=reply))
