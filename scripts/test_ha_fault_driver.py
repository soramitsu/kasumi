"""A command refusal and a supervisor timeout must stay distinct during HA qualification."""
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock

import ha_fault_driver as driver
import repeatable_assembly as owned


class AttemptTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.source = self.root / "source"
        self.source.mkdir()
        self.output = self.root / "run"
        self.output.mkdir()
        self.python = str(Path(sys.executable).resolve())
        self.details = {}
        run = SimpleNamespace(source=self.source, output=self.output, environment=os.environ.copy(),
                              save=Mock(), dispatch=Mock())
        self.live = driver.Live(run, self.details)
        self.addCleanup(self.live.close)

    def replay(self):
        self.live.close()
        binary = Path(self.python).name
        report = {"custody_root": str(self.output), "evidence_root": str(self.root),
                  "binaries": {binary: owned.sha256(Path(self.python))},
                  "processes": [], "details": self.details}
        return driver.Replay({"report": report, "custody": self.output}, {binary: self.python})

    def test_application_can_return_124(self):
        argv = [self.python, "-I", "-S", "-c", "raise SystemExit(124)"]
        for runner in (lambda: self.live, self.replay):
            self.assertEqual(runner().attempt("probe", argv, 15), (124, b""))

    def test_125_from_an_application_leaving_a_child_requires_cleanup(self):
        script = ("import subprocess, sys; "
                  "subprocess.Popen([sys.executable, '-I', '-S', '-c', 'import time; time.sleep(30)']); "
                  "raise SystemExit(125)")
        argv = [self.python, "-I", "-S", "-c", script]
        for runner in (lambda: self.live, self.replay):
            with self.assertRaisesRegex(ValueError, "a0001-probe.*left a process"):
                runner().attempt("probe", argv, 15)
        item, = self.details["attempts"]
        receipt = owned.read(owned.check_ref(self.output, item["receipt"]))
        self.assertEqual(receipt["exit_code"], receipt["process_exit_code"])
        self.assertEqual(receipt["process_exit_code"], 125)
        self.assertTrue(receipt["cleanup"]["drained"])

    def test_runner_timeout_is_retained_and_rejected_by_producer_and_replay(self):
        argv = [self.python, "-I", "-S", "-c", "import time; time.sleep(30)"]
        for runner in (lambda: self.live, self.replay):
            with self.assertRaisesRegex(ValueError, "a0001-probe.*timed out"):
                runner().attempt("probe", argv, .1)
        item, = self.details["attempts"]
        receipt = owned.read(owned.check_ref(self.output, item["receipt"]))
        self.assertTrue(receipt["timed_out"])
        self.assertEqual(receipt["exit_code"], 124)
        ledger = owned.check_ref(self.output, self.details["ledger"])
        self.assertEqual(json.loads(ledger.read_bytes())["exit_code"], 124)
