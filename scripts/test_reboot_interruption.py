"""Host restart counterexamples use only synthetic admissions in fresh directories."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import attempt_index as index
import interrupted_functional_fixture as fixture
import verify_release_acceptance as acceptance


class RebootInterruptionTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.run_dir = fixture.make_interrupted(self.root)
        self.anchor = index.head(self.root)
        self.boot = {"source": "kern.boottime", "seconds": fixture.BOOT_TIME, "microseconds": 0}
        self.journal = self.root / "attempts/index.jsonl"

    def close(self, *, check_only=False, boot=None, anchor=None):
        with patch.object(index, "read_boot_observation", return_value=boot or self.boot):
            return index.interrupt_after_reboot(self.root, self.run_dir.name, anchor or self.anchor,
                                                check_only=check_only)

    def test_dry_run_leaves_admission_open_and_terminal_records_only_failure(self):
        before = self.journal.read_bytes()
        self.assertEqual(self.close(check_only=True)["status"], "interrupted")
        self.assertEqual(index.head(self.root), self.anchor)
        self.assertFalse((self.run_dir / "outcome.json").exists())
        with self.assertRaisesRegex(ValueError, "unfinished admission"):
            index.replay(self.root)
        row = self.close()
        self.assertEqual(self.journal.read_bytes(), before + index.canonical(row))
        self.assertEqual(row["previous_sha256"], self.anchor["sha256"])
        receipt = index.json_ref(self.root, row["receipt"])
        outcome = index.json_ref(self.root, receipt["evidence"])
        self.assertEqual(receipt["status"], "interrupted")
        self.assertEqual(outcome["host_restart"]["classification"], "failed")
        self.assertEqual(outcome["host_restart"]["exit_and_cleanup"], "unknown")
        self.assertEqual(outcome["host_restart"]["active_gate"], "workspace")
        self.assertEqual(outcome["products"], [])
        evidence = index.json_ref(self.run_dir, outcome["build_evidence"])
        self.assertEqual(evidence["status"], "running")
        self.assertEqual([g["name"] for g in evidence["gates"] if g["exit_code"]], ["python"])
        for path in ("runner/process.json", "workspace-process.json"):
            original = json.loads((self.run_dir / path).read_text())
            self.assertEqual(original["status"], "running")
            for field in ("cleanup", "exit_code", "process_exit_code"):
                self.assertIsNone(original[field])
        current = index.head(self.root)
        with self.assertRaisesRegex(ValueError, "no open admission"):
            self.close(anchor=current)
        self.assertEqual(current, index.head(self.root))

    def test_wrong_anchor_native_target_boot_or_time_never_writes_an_outcome(self):
        with self.assertRaisesRegex(ValueError, "anchor"):
            self.close(anchor={**self.anchor, "sha256": "1" * 64})
        with patch.object(index.sys, "platform", "linux"), self.assertRaisesRegex(ValueError, "native host"):
            index.interrupt_after_reboot(self.root, self.run_dir.name, self.anchor)
        for change in ({"seconds": fixture.BOOT_TIME - 301}, {"seconds": fixture.BOOT_TIME - 299},
                       {"seconds": 253402300799}, {"source": "/proc/stat:btime"}, {"seconds": True},
                       {"microseconds": -1}, {"microseconds": 1000000}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.close(boot={**self.boot, **change})
        self.assertEqual(index.head(self.root), self.anchor)
        self.assertFalse((self.run_dir / "outcome.json").exists())

    def test_linux_boot_checks_the_utc_gate_sample_not_the_tick_counter(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            index.create(root, "linux", "guest", "aarch64-unknown-linux-gnu")
            output = fixture.make_interrupted(root)
            gate = output / "workspace-process.json"
            process = json.loads(gate.read_text())
            process["leader_birth"] = "linux:9876543210"
            gate.write_bytes(index.canonical(process))
            head = index.head(root)
            boot = {**self.boot, "source": "/proc/stat:btime"}
            with patch.object(index, "read_boot_observation", return_value={**boot, "seconds": fixture.BOOT_TIME - 290}):
                with self.assertRaisesRegex(ValueError, "pre-reboot"):
                    index.interrupt_after_reboot(root, output.name, head)
            with patch.object(index, "read_boot_observation", return_value=boot):
                index.interrupt_after_reboot(root, output.name, head)
            self.assertIsNotNone(index.replay(root)[output.name]["terminal"])

    def test_no_fabricated_process_observation_or_lost_completed_gate(self):
        for name, change in (("runner/process.json", {"exit_code": 0}),
                             ("workspace-process.json", {"process_exit_code": 0}),
                             ("runner/process.json", {"cleanup": {"drained": True}}),
                             ("runner/process.json", {"outputs_stable": True}),
                             ("workspace-process.json", {"leader_birth": f"darwin:{fixture.BOOT_TIME}:1"}),
                             ("workspace-resources.json", {"after": {}}),
                             ("evidence.json", {"dispatch_started": False}),
                             ("evidence.json", {"status": "passed"})):
            path = self.run_dir / name
            data = path.read_bytes()
            with self.subTest(name=name, change=change):
                path.write_bytes(index.canonical({**json.loads(data), **change}))
                with self.assertRaises(ValueError):
                    self.close()
                path.write_bytes(data)
        path = self.run_dir / "evidence.json"
        original = json.loads(path.read_bytes())
        original["gates"].reverse()
        path.write_bytes(index.canonical(original))
        with self.assertRaisesRegex(ValueError, "runner log"):
            self.close()
        self.assertFalse((self.run_dir / "outcome.json").exists())
        self.assertEqual(index.head(self.root), self.anchor)

    def test_attempt_cannot_supply_its_own_boot_or_overwrite_an_outcome(self):
        with self.assertRaisesRegex(ValueError, "observed local boot"):
            index.finish_outcome(self.root, self.run_dir.name, "interrupted", fixture.STARTED_AT,
                                 products={}, processes=[], dispatch_started=True,
                                 facts={"host_restart": {"boot": self.boot}})
        path = self.run_dir / "outcome.json"
        path.write_bytes(b"prior bytes")
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.close()
        self.assertEqual(path.read_bytes(), b"prior bytes")
        self.assertEqual(index.head(self.root), self.anchor)

    def test_replay_rechecks_boot_and_status_even_with_rehashed_outcome(self):
        row = self.close()
        receipt = index.json_ref(self.root, row["receipt"])
        outcome = index.json_ref(self.root, receipt["evidence"])
        begin = index.replay(self.root)[self.run_dir.name]["begin"]
        identity = index.check_identity(self.anchor)
        restart = outcome["host_restart"]
        for change in ({"status": "passed"}, {"status": "failed"},
                       {"host_restart": {k: v for k, v in restart.items() if k != "boot"}},
                       {"host_restart": {**restart, "classification": "passed"}},
                       {"host_restart": {**restart, "files": []}},
                       {"host_restart": {**restart, "boot": {**self.boot, "seconds": 1}}}):
            with self.subTest(fields=list(change)):
                replaced = {**outcome, **change}
                path = self.run_dir / "outcome.json"
                path.write_bytes(index.canonical(replaced))
                altered = {**receipt, "evidence": index.file_ref(self.root, path), "status": replaced["status"]}
                with self.assertRaises(ValueError):
                    index.check_receipt(self.root, identity, begin, altered)

    def test_acceptance_seals_the_original_records_and_rejects_changed_bytes(self):
        row = self.close()
        attempts = [{"id": row["id"], "receipt": row["receipt"]}]
        observations = {}
        token = acceptance.OBSERVATIONS.set(observations)
        try:
            acceptance.verify_attempts(self.root, attempts, {}, head=index.head(self.root))
        finally:
            acceptance.OBSERVATIONS.reset(token)
        for name in ("runner/process.json", "runner/output.log", "tools/python", "workspace-process.json",
                     "workspace.log", "workspace-resources.json", "python.log", "evidence.json"):
            path = self.run_dir / name
            self.assertIn(str(path), observations)
            original = path.read_bytes()
            with self.subTest(path=name):
                path.write_bytes(original + b" ")
                with self.assertRaises(ValueError):
                    index.replay(self.root)
                path.write_bytes(original)
