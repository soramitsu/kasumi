import json
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch

import installed_observation as installed
import run_installed_observability as runner
import run_observability_probes as obs
import verify_release_acceptance as acceptance


def response(identifier, body, *, status=200, cache="no-store"):
    return (obs.PREFIX["http"] + json.dumps({"id": identifier, "status": status, "cache_control": cache,
            "content_type": "text/plain" if isinstance(body, str) else "application/json",
            "body": body if isinstance(body, str) else json.dumps(body)}) + "\n").encode()


def native(identifier, fields):
    return (obs.PREFIX["native"] + json.dumps({"id": identifier, "fields": fields}) + "\n").encode()


class Observability(unittest.TestCase):
    epoch = {"topology_version": 17, "installed_routes": 128, "actual_membership": 0}

    def ready(self, healthy, **change):
        return {"ready": True, "groups": [{"tenant": f"tenant-{index}", "quorum": True} for index in range(128)],
                "readiness_coverage": {"membership_epoch": self.epoch, "covered_epoch": self.epoch, "complete": True,
                "fresh": True, "expected_groups": 129, "examined_groups": 129, "healthy_groups": healthy,
                "detail_limit": 128, "oldest_probe_age_seconds": 0.5, **change}}

    def installed_metrics(self, epoch):
        value = self.ready(129, membership_epoch=epoch, covered_epoch=epoch)
        value["lifecycle"] = "serving"
        for group in value["groups"]:
            group.update(store_available=True, routed=True, authority_required=True, authority_remaining_seconds=4.5)
        metrics = {"ready": 1, "local_group_details": 128}
        for key in ("healthy", "examined", "expected"):
            metrics["readiness_groups_" + key] = 129
        for key, count in epoch.items():
            metrics["readiness_epoch_" + key] = metrics["readiness_covered_epoch_" + key] = count
        for n, disk in enumerate(("persistent_disk", "scratch_disk"), 1):
            value[disk] = {"charged_bytes": 10, "max_bytes": n * 100}
            metrics[disk + "_max_bytes"] = n * 100
            metrics[disk + "_charged_bytes"] = 11
        text = "".join(f"kasumi_{key} {v}\n" for key, v in metrics.items())
        return value, text

    def test_installed_metrics_bind_two_disk_budgets_and_the_actual_authority(self):
        value, text = self.installed_metrics(self.epoch)
        self.assertEqual(installed.measurements(value, text, 129, "tenant-7"), self.epoch)
        for bad in (text.replace("scratch_disk_max_bytes 200", "scratch_disk_max_bytes 100"),
                    text.replace("readiness_epoch_actual_membership 0", "readiness_epoch_actual_membership 1")):
            with self.assertRaises(ValueError):
                installed.measurements(value, bad, 129, "tenant-7")
        value["groups"][7]["authority_remaining_seconds"] = 0
        with self.assertRaises(ValueError):
            installed.measurements(value, text, 129, "tenant-7")

    def test_installed_readiness_total_survives_backup_metric_checks(self):
        tenant, total = "tenant-7", 129
        plan = {role + "_profile": role for role in runner.ROLES}
        plan.update(destination="backup", recovery_request="recovery.json")
        request = {"operation_id": str(uuid.uuid4()), "source_incarnation": str(uuid.uuid4())}
        leader = {"node_id": 1, "leader": 1, "control_leader": 4, "raft_voters": [1, 2, 3], "raft_applied_index": 5}
        prior, _ = self.installed_metrics(self.epoch)
        latest, metrics = self.installed_metrics(dict(self.epoch, actual_membership=1))
        latest["groups"][7].update(retention={"archive_backlog_bytes": 0}, audit_maintenance={})
        before = {"completed": 2, "aborted": 0, "claimed_without_terminal": 1, "last_binding_revision": 7}
        session, digest = str(uuid.uuid4()), "b" * 64
        intent = {"session_id": session, "tenant": tenant, "revision": 5,
                  "source_incarnation": request["source_incarnation"]}
        checkpoint = {**intent, "backup_id": session, "key_lineage_digest": digest,
                      "manifest_ciphertext_sha256": digest, "resident_sha256": digest}
        outcome = {"outcome": "complete", "checkpoint": checkpoint, "intent_ciphertext_sha256": digest}
        replies = {
            "installed-health": {"lifecycle": "serving"},
            "tenant-denied": {"error": "protected node observation unavailable", "reason": "forbidden"},
            "installed-before": prior, "installed-after": latest,
            "data-leader": leader, "committed-membership": dict(leader, raft_membership_index=6),
            "data-membership": {"changed": True, "publish_control_route_required": True},
            "installed-metrics": metrics.encode() + b"kasumi_service_audit_archive_backlog_bytes 0\n",
            "control-backup-before": {"backup_sessions": before},
            "backup-create": {"checkpoint": "checkpoint.json", "session_id": session},
            "backup-status": {"intent": intent, "outcome": outcome, "source_purpose_sha256": digest},
            "backup-verify": checkpoint,
            "control-backup-metrics": b'kasumi_control_backup_sessions{state="completed"} 3\n'
                                      b'kasumi_control_backup_sessions{state="aborted"} 0\n'
                                      b'kasumi_control_backup_sessions{state="claimed_without_terminal"} 1\n',
        }
        for i, phase in enumerate(("prepare", "activate", "finished")):
            record = {"request": request, "phase": phase, "pending_phase": None,
                      "created_revision": 1, "updated_revision": i + 1}
            replies["recovery-start" if not i else f"advance-recovery-{i - 1:03d}"] = record
            replies[f"recovery-status-{i:03d}"] = record
            replies[f"protected-recovery-{i:03d}"] = {
                "operation_id": request["operation_id"], "phase": phase, "phase_pending": False,
                "terminal": phase == "finished", "updated_revision": i + 1}

        def command(step, *_):
            value = replies[step]
            return value if isinstance(value, bytes) else json.dumps(value).encode()

        def settled(step, args, predicate):
            if step == "membership-ready":
                value = latest
            else:
                self.assertFalse(predicate({"backup_sessions": before}))
                value = {"backup_sessions": dict(before, completed=3, last_binding_revision=8)}
            self.assertTrue(predicate(value))
            return value

        with patch.object(runner.owned, "read", return_value=checkpoint):
            result = runner.live({"kasumictl": "ctl", "kasumid": "server"}, plan, request,
                                 Path("."), Path("."), (tenant, [1, 2, 3], total, [4]), command, settled)
        self.assertEqual(runner.gate_details(result, {})["groups"], total)

    def test_installed_protected_phase_requires_the_same_private_record(self):
        req = {"operation_id": str(uuid.uuid4()), "source_incarnation": str(uuid.uuid4())}
        record = {"request": req, "phase": "finished", "pending_phase": None,
                  "created_revision": 8, "updated_revision": 19}
        observed = {"operation_id": req["operation_id"], "phase": "finished", "terminal": True,
                    "phase_pending": False, "updated_revision": 19}
        installed.recovery(req, record, record, observed)
        for changed in ({"updated_revision": 18}, {"operation_id": str(uuid.uuid4())}, {"terminal": False}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                installed.recovery(req, record, record, {**observed, **changed})

    def test_each_epoch_component_must_be_an_exact_integer_and_match(self):
        for key in self.epoch:
            changed = {**self.epoch, key: self.epoch[key] + 1}
            with self.subTest(component=key), self.assertRaises(ValueError):
                obs.installed_coverage(self.ready(129, covered_epoch=changed), 129)
        for invalid in (17, None, {}, {**self.epoch, "extra": 0}, {**self.epoch, "installed_routes": True}):
            with self.subTest(epoch=invalid), self.assertRaises(ValueError):
                acceptance.check_readiness_epoch(invalid)

    def test_129_groups_requires_raw_metric_and_fresh_negative_probe(self):
        metrics = {"ready": 1, "local_group_details": 128, "readiness_groups_expected": 129,
                   "readiness_groups_examined": 129, "readiness_groups_healthy": 129}
        for key, value in self.epoch.items():
            metrics["readiness_epoch_" + key] = value
            metrics["readiness_covered_epoch_" + key] = value
        text = "".join(f"kasumi_{key} {value}\n" for key, value in metrics.items())
        prefix = response("healthy-129", self.ready(129)) + response("after-rejected-membership", self.ready(129))
        data = prefix + response("negative-group-129", self.ready(128)) + response("metrics-129", text)
        self.assertEqual(obs.verified("readiness", data)["covered_epoch"], self.epoch)
        for changed in ({"examined_groups": 128}, {"healthy_groups": 129}, {"fresh": False},
                        {"oldest_probe_age_seconds": 30}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                obs.verified("readiness", prefix + response("metrics-129", text)
                             + response("negative-group-129", self.ready(128, **changed)))
        with self.assertRaises(ValueError):
            obs.verified("readiness", data.replace(b"readiness_epoch_actual_membership 0", b"readiness_epoch_actual_membership 1"))

    def test_recovery_needs_matching_protected_and_native_committed_read(self):
        fields = {"operation_id": str(uuid.uuid4()), "phase": "prepare", "updated_revision": 51,
                  "phase_pending": False, "terminal": False}
        self.assertEqual(obs.verified("recovery", response("recovery-status", fields)
            + native("recovery-status", fields)), fields)
        for change in ({"operation_id": str(uuid.uuid4())}, {"updated_revision": 52}, {"phase": "finished"}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                obs.verified("recovery", response("recovery-status", fields) + native("recovery-status", {**fields, **change}))

    def test_capture_rejects_a_wrong_http_status_private_cache_or_substituted_log(self):
        for log in (response("x", {}, status=503), response("x", {}, cache="private"),
                    response("x", {}) + response("x", {})):
            with self.assertRaises(ValueError):
                obs.rows(log)
        with self.assertRaisesRegex(ValueError, "exact observations"):
            obs.verified("backup", b"all sessions completed\n")

    def test_point_read_does_not_project_an_aggregate(self):
        identifier = str(uuid.uuid4())
        row = {"session_id": identifier, "backup_id": identifier, "revision": 9, "checkpoint_revision": 9,
               "source_incarnation": "registered", "checkpoint_incarnation": "registered",
               "source_purpose_sha256": "a" * 64, "intent_ciphertext_sha256": "b" * 64,
               "manifest_ciphertext_sha256": "c" * 64}
        self.assertEqual(obs.verified("backup", native("completed-session-status", row)), row)
        with self.assertRaises(ValueError):
            obs.verified("backup", native("completed-session-status", {**row, "checkpoint_revision": 10}))

    def test_authority_records_actual_quorum_and_persisted_voter_replacement(self):
        original, final = [1, 2, 3], [1, 3, 4]
        data = {}
        for i, step in enumerate(("issuer-capacity", "issuer-enroll", "issuer-replace", "issuer-revoke")):
            data[step] = {"operation_id": str(uuid.uuid4()), "command_sha256": f"{i:064x}",
                          "admitted_revision": i * 3 + 1, "progress_revision": i * 3 + 2,
                          "observer": 1, "leader": 1, "term": 2,
                          "voters_before": final if i == 3 else original, "effective_voters": final if i >= 2 else original,
                          "phase": {"kind": "draining" if i == 3 else "completed"},
                          "requested_voters": final if i == 2 else None, "target": {1: 4, 3: 2}.get(i)}
        data["issuer-peer-denial"] = {"removed": 2, "remaining_refusals": 3}
        self.assertEqual(obs.issuer_maintenance(data)["replaced_voters"], final)
        for key, change in (("issuer-replace", {"effective_voters": original}), ("issuer-revoke", {"phase": {"kind": "completed"}}),
                            ("issuer-revoke", {"admitted_revision": 2}), ("issuer-enroll", {"leader": None}),
                            ("issuer-peer-denial", {"remaining_refusals": 1})):
            with self.subTest(key=key, change=change), self.assertRaises(ValueError):
                obs.issuer_maintenance({**data, key: {**data[key], **change}})

    def test_structured_events_preserve_failure_class_and_exclude_sensitive_fields(self):
        events = [{"fields": {"event": "tls_reload_failed"}}, {"fields": {"event": "engine_warning"}},
                  {"fields": {"event": "original_engine_open_failed", "failure_class": "io_storage_full"}}]
        self.assertEqual(len(obs.verified("logs", native("structured-events", events))["events"]), 3)
        events[0]["fields"]["token"] = "secret-span-token"
        with self.assertRaisesRegex(ValueError, "disclosed"):
            obs.verified("logs", native("structured-events", events))

    def test_archive_metrics_must_match_due_bytes_and_failed_worker(self):
        value = {"groups": [{"tenant": "tenant-a", "retention": {"archive_backlog_bytes": 40, "hot_bytes": 90,
                 "hot_budget_bytes": 100}, "audit_maintenance": {"failures": 1, "committed_segments": 0}}],
                 "service_audit": {"retention": {"archive_backlog_bytes": 0}}}
        text = 'kasumi_local_group_audit_archive_backlog_bytes{tenant="tenant-a"} 40\nkasumi_service_audit_archive_backlog_bytes 0\n'
        prefix = response("archive-outage", value)
        self.assertEqual(obs.verified("backlog", prefix + response("archive-outage-metrics", text))["archive_backlog_bytes"], 40)
        with self.assertRaises(ValueError):
            obs.verified("backlog", prefix + response("archive-outage-metrics", text.replace("40", "30")))


if __name__ == "__main__":
    unittest.main()
