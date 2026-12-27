"""Admission of the full audit-retention cohort, before any service dispatch."""
import copy
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import attempt_index
import probe_session_floor_filesystem as filesystem
import repeatable_assembly as owned
import run_audit_retention as runner


class SessionProfileAdmission(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        output = self.root / "probe"

        def measured(_, count, unit):
            self.assertEqual(count, 100_009)
            return unit, [dict(logical=n, allocated=(n + unit - 1) // unit * unit, excess=0)
                          for n in filesystem.FILE_SIZES]

        self.fs = SimpleNamespace(f_frsize=4096, f_bavail=1 << 29, f_files=0, f_favail=0,
                                  f_blocks=1 << 30, f_bfree=1 << 29)
        argv = ["probe", "--output", str(output), "--complete-interval", "193"]
        with patch.object(sys, "argv", argv), patch.object(filesystem, "measure", measured), \
                patch.object(filesystem.os, "statvfs", return_value=self.fs):
            filesystem.main()
        self.profile_path = output / "session-profile.json"
        self.probe_path = output / "filesystem-probe.json"
        self.profile = owned.read(self.profile_path)
        self.probe = owned.read(self.probe_path)

    def report(self):
        return {"invocation": {"parameters": {"session_profile_sha256": owned.sha256(self.profile_path)}},
                "configurations": [{"id": key, "file": owned.ref(self.root, path)}
                                   for key, path in (("session-profile", self.profile_path),
                                                     ("session-filesystem-probe", self.probe_path))]}

    def save_inputs(self):
        filesystem.write(self.probe_path, self.probe)
        self.profile["probe_sha256"] = owned.sha256(self.probe_path)
        filesystem.write(self.profile_path, self.profile)

    def test_admits_generated_profile_with_either_workload_and_dynamic_inodes(self):
        for interval in (None, 2, 193, 256):
            self.profile["complete_interval"] = interval
            filesystem.write(self.profile_path, self.profile)
            with self.subTest(interval=interval), patch.object(filesystem.os, "statvfs", return_value=self.fs):
                self.assertEqual(runner.session_inputs(self.report(), self.root, live=True), self.profile)

    def test_rejects_missing_or_inconsistent_measurements_and_insufficient_limits(self):
        for key, value in (("max_persistent_subdirectories", 200_008), ("max_persistent_files", 200_007),
                           ("complete_interval", True), ("complete_interval", 1), ("complete_interval", 257)):
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                filesystem.check_profile({**self.profile, key: value}, self.probe)
        for key, value in (("status", "failed"), ("namespace_entries", 100_001), ("device", True),
                           ("max_observed_directory", 1 << 24), ("files", self.probe["files"][:-1]),
                           ("max_observed_file_extra", 1), ("fixture_file_policy", {})):
            with self.subTest(key=key), self.assertRaises(ValueError):
                filesystem.check_profile(self.profile, {**self.probe, key: value})
        self.profile["directory_policy"]["max_entries"] = 32_768
        self.probe["fixture_directory_policy"] = self.profile["directory_policy"]
        with self.assertRaisesRegex(ValueError, "measured directory"):
            filesystem.check_profile(self.profile, self.probe)

    def test_checks_live_device_unit_space_and_fixed_inode_limit_only_on_launch(self):
        report = self.report()
        for key, value in (("f_bavail", 1), ("f_files", 1_000_000), ("f_frsize", self.fs.f_frsize * 2)):
            fs = copy.copy(self.fs)
            setattr(fs, key, value)
            with self.subTest(key=key), patch.object(filesystem.os, "statvfs", return_value=fs), \
                    self.assertRaises(ValueError):
                runner.session_inputs(report, self.root, live=True)
        self.profile["device"] = self.probe["device"] = self.probe["device"] + 1
        self.save_inputs()
        with self.assertRaisesRegex(ValueError, "hosting"):
            runner.session_inputs(self.report(), self.root, live=True)
        with patch.object(filesystem.os, "statvfs", side_effect=AssertionError):
            self.assertEqual(runner.session_inputs(self.report(), self.root), self.profile)

    def test_replay_checks_both_input_hashes_and_original_workload(self):
        parameters = self.report()["invocation"]
        self.profile["complete_interval"] = 192
        filesystem.write(self.profile_path, self.profile)
        with self.assertRaisesRegex(ValueError, "changed"):
            runner.session_inputs({**self.report(), "invocation": parameters}, self.root)
        filesystem.write(self.probe_path, {**self.probe, "seconds": 1})
        with self.assertRaisesRegex(ValueError, "changed"):
            runner.session_inputs(self.report(), self.root)
        witness = {"plan": {"profile": {**self.profile, "complete_interval": 193}}}
        with patch.object(runner, "session_installation", return_value=(self.root, witness)), \
                self.assertRaisesRegex(ValueError, "applied backup-session profile"):
            runner.verify_session(None, None, None, None, None, None, None, None, self.profile)

    def test_domain_replay_rejects_overbudget_profile_before_replaying_services(self):
        # A single directory per session fits. Its permanent objects/ child
        # takes this filesystem over the actual foreground budget.
        self.probe["max_observed_directory"] = 768 << 10
        self.profile["directory_policy"]["extent_bytes"] = 1536 << 10
        self.probe["fixture_directory_policy"] = self.profile["directory_policy"]
        self.save_inputs()
        report = {**self.report(), "details": {"installation": {}, "native": {}, "session": {}},
                  "target": runner.acceptance.REFERENCE, "topology": []}
        facts = {"report": report, "custody": self.root}
        with patch.object(runner.domain_run, "verify_run", return_value=facts), \
                self.assertRaisesRegex(ValueError, "foreground"):
            runner.verify_domain(self.root, {"artifacts": {}, "topology": []}, {}, {}, {}, {})

    def invoke(self, name, options):
        attempt_index.create(self.root, "session-unit", "unit-host", runner.acceptance.REFERENCE)
        (self.root / "evidence").mkdir(exist_ok=True)
        argv = ["audit", "--journal", str(self.root), "--output", str(self.root / name), "--attempt-id", name,
                "--evidence", str(self.root / "evidence"), "--plan", "unused", "--topology", "unused", *options]
        with patch.object(sys, "argv", argv):
            runner.main()

    def test_failed_admissions_are_terminal_journal_entries_without_any_processes(self):
        self.profile["file_allocation_policy"]["maximum_extra_extent_bytes"] = 1 << 20
        self.probe["fixture_file_policy"] = self.profile["file_allocation_policy"]
        self.save_inputs()
        for name, options, error in (("absent", [], "--session-profile"),
                                     ("oversized", ["--session-profile", str(self.profile_path)], "foreground")):
            with patch.object(runner.audit, "collect") as collect:
                with self.assertRaisesRegex(ValueError, error):
                    self.invoke(name, options)
                collect.assert_not_called()
            report = owned.read(self.root / name / "report.json")
            self.assertEqual(report["status"], "failed")
            self.assertFalse(report["dispatch_started"])
            self.assertEqual(report["processes"], [])
            self.assertIn(name, attempt_index.replay(self.root))

    def test_rechecks_free_space_after_the_installed_and_native_audit_stages(self):
        def collect(run, _plan, _topology):
            filesystem.write(run.evidence / "evidence.json", {})
            self.fs.f_bavail = 0
            return {}

        with patch.object(filesystem.os, "statvfs", return_value=self.fs), \
                patch.object(runner.audit, "collect", side_effect=collect) as measured, \
                patch.object(runner, "session_command", return_value=([], "", 0)), \
                patch.object(runner.domain_run.Run, "command") as command:
            with self.assertRaisesRegex(ValueError, "available bytes"):
                self.invoke("full", ["--session-profile", str(self.profile_path)])
            measured.assert_called_once()
            command.assert_not_called()
