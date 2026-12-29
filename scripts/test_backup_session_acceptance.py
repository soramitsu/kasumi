"""Adversarial unit fixtures for independent native session evidence replay."""
import copy
from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
import uuid

import backup_session_acceptance as sessions


class SessionEvidenceTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.nonce = str(uuid.uuid4())
        self.digest = "7a" * 32

    def file(self, name, raw):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        return hashlib.sha256(raw).hexdigest()

    def journal(self, name, rows):
        return self.file(name, b"".join(sessions.canonical(row) + b"\n" for row in rows))

    def originals(self, count, aborted):
        rows = []
        for ordinal in range(count):
            resolved = ordinal >= count - 2
            failed = ordinal in aborted
            rows.append(dict(ordinal=ordinal, session_id=sessions.session_id(self.nonce, ordinal),
                             request_id=f"floor-{ordinal:06d}", kind="aborted" if failed else "complete",
                             stage="resolve" if resolved else "populate", seconds=0.25,
                             checkpoint=None if failed else {}, outcome={} if failed else None,
                             resolution={"ordinal": ordinal} if resolved else None))
        return rows

    def index(self, plan, rows, minimum_failed=1):
        digest = self.journal("original.jsonl", rows)
        report = dict(original_journal_sha256=digest, originals=len(rows),
                      original_failed=sum(row["kind"] == "aborted" for row in rows))
        with closing(sqlite3.connect(":memory:")) as db:
            return sessions.index_originals(db, self.root, plan, report, minimum_failed)

    def test_default_profile_checks_the_original_stride_even_when_counts_match(self):
        plan = dict(cohort="full", sessions=781, kill_reserve=2, failure_stride=389,
                    nonce=self.nonce, profile={"complete_interval": None})
        # Two stride boundaries and a killed checkpoint which resolved as aborted.
        aborted = {388, 777, 779, 780}
        self.assertEqual(self.index(plan, self.originals(781, aborted)),
                         (4, {779: {"ordinal": 779}, 780: {"ordinal": 780}}))
        for old, new in ((388, 387), (388, 389), (777, 778)):
            with self.subTest(old=old, new=new), self.assertRaisesRegex(ValueError, "prospective workload"):
                self.index(plan, self.originals(781, aborted - {old} | {new}))

    def test_unprofiled_population_cannot_move_a_result_to_the_resolve_stage(self):
        plan = dict(cohort="regression", sessions=24, kill_reserve=2, failure_stride=3, nonce=self.nonce)
        rows = self.originals(24, {2, 5, 8, 11, 14, 17, 20, 23})
        self.assertEqual(self.index(plan, rows)[0], 8)
        rows[2]["stage"] = "resolve"
        with self.assertRaisesRegex(ValueError, "prospective workload"):
            self.index(plan, rows)

    def test_default_stride_must_match_the_original_native_cohort(self):
        rows = self.originals(6, {1, 3, 5})
        plan = dict(cohort="full", sessions=6, kill_reserve=2, nonce=self.nonce, profile={"complete_interval": None})
        for stride in (None, False, 0, 1, 2, 389.0):
            with self.subTest(stride=stride), self.assertRaisesRegex(ValueError, "failure stride"):
                self.index({**plan, "failure_stride": stride}, rows)

    def test_profile_cannot_substitute_an_abort_for_a_planned_complete_checkpoint(self):
        plan = dict(cohort="full", sessions=10, kill_reserve=2, failure_stride=389,
                    nonce=self.nonce, profile={"complete_interval": 3})
        # Explicit intervals count from zero and take precedence over the default stride.
        self.assertEqual(self.index(plan, self.originals(10, {1, 2, 4, 5, 7, 9}))[0], 6)
        with self.assertRaisesRegex(ValueError, "prospective workload"):
            self.index(plan, self.originals(10, {1, 2, 3, 5, 7, 9}))

    def test_killed_checkpoint_can_resolve_to_a_durable_abort(self):
        plan = {"sessions": 4, "nonce": self.nonce, "kill_reserve": 2, "profile": {"complete_interval": 2}}
        self.assertEqual(self.index(plan, self.originals(4, {1, 2, 3})),
                         (3, {2: {"ordinal": 2}, 3: {"ordinal": 3}}))

    def test_originals_require_distinct_planned_requests_and_permanent_failure_cohort(self):
        # A page-cohort prefix with exactly the minimum 257 failed outcomes.
        plan = dict(cohort="page", sessions=514, kill_reserve=2, failure_stride=2, nonce=self.nonce)
        rows = self.originals(514, range(1, 514, 2))
        self.assertEqual(self.index(plan, rows, minimum_failed=257),
                         (257, {512: {"ordinal": 512}, 513: {"ordinal": 513}}))
        for mutation in ("duplicate", "missing", "wrong-id", "short-failure-cohort", "unplanned-resolution",
                         "resumed-population-resolution"):
            with self.subTest(mutation=mutation):
                current = copy.deepcopy(rows)
                if mutation == "duplicate":
                    current[-1] = current[0]
                elif mutation == "missing":
                    current.pop()
                elif mutation == "wrong-id":
                    current[9]["session_id"] = current[10]["session_id"]
                elif mutation == "unplanned-resolution":
                    current[7].update(stage="resolve", resolution={})
                elif mutation == "resumed-population-resolution":
                    # A resumed population records its reopened abort in the populate stage.
                    current[7].update(resolution={"before": {}, "after": {}})
                elif mutation == "short-failure-cohort":
                    current[-1].update(kind="complete", checkpoint={}, outcome=None)
                with self.assertRaises((ValueError, sqlite3.IntegrityError)):
                    self.index(plan, current, minimum_failed=257)

    def test_full_cohort_binds_the_original_admitted_population(self):
        total, reserve = 100_001, 2
        population = {"resumed": False, "written": total - reserve}
        sessions.check_full_cohort(total, reserve, population)
        for report in ({"resumed": True, "written": total - reserve},
                       {"resumed": True, "written": total - reserve - 25_090},
                       {**population, "written": total - reserve - 1},
                       {**population, "resumed": 0},
                       {**population, "written": float(total - reserve)}):
            with self.subTest(report=report), self.assertRaises(ValueError):
                sessions.check_full_cohort(total, reserve, report)

    def test_destination_hashes_selected_files_and_sorts_original_names(self):
        target = sessions.session_id(self.nonce, 0)
        prefix = "sessions/" + target + "/"
        leaves = {prefix + "outcome.kasumi": b"terminal", prefix + "objects/body": b"old object",
                  prefix + "intent.kasumi": b"selected intent"}
        lines = []
        total_size = 0
        for relative, raw in leaves.items():
            if relative.endswith(".kasumi"):
                tag = 1 if relative.endswith("intent.kasumi") else 2
                raw = (b"KSMSES01" + bytes([tag]) + bytes(7) + uuid.UUID(target).bytes
                       + len(raw).to_bytes(8, "little") + hashlib.sha256(raw).digest()
                       + raw + bytes(sessions.SLOT_CAPACITY - len(raw)))
            total_size += len(raw)
            digest = self.file("persistent/destination/" + relative, raw)
            lines.append(f"{relative}\t{len(raw)}\t{digest if relative.endswith('.kasumi') else '-'}\n")
        census = sessions.index_destination(self.db, self.root)
        self.assertEqual(census, {"files": 3, "bytes": total_size, "intents": 1,
                                  "outcomes": 1, "session_objects": 1,
                                  "sha256": hashlib.sha256("".join(sorted(lines)).encode()).hexdigest()})
        raw = leaves[prefix + "intent.kasumi"]
        digest = hashlib.sha256(raw).hexdigest()
        sessions.check_ciphertext(self.db, target, "intent", len(raw), digest)
        for kind, size, hashed in (("intent", len(raw) + 1, digest), ("intent", len(raw), self.digest),
                                   ("outcome", len(raw), digest)):
            with self.subTest(kind=kind, size=size), self.assertRaises(ValueError):
                sessions.check_ciphertext(self.db, target, kind, size, hashed)

    def test_destination_rejects_symlink_without_following_it(self):
        self.file("external/file", b"unowned")
        dest = self.root / "persistent/destination"
        dest.mkdir(parents=True)
        (dest / "session").symlink_to(self.root / "external", target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "unowned"):
            sessions.index_destination(self.db, self.root)

    def test_terminal_extent_and_ciphertext_across_compaction_and_interrupted_rename(self):
        target = uuid.uuid4()
        payload = b"original encrypted outcome"
        fields = (bytes([2]) + bytes(7) + target.bytes + len(payload).to_bytes(8, "little")
                  + hashlib.sha256(payload).digest() + payload)
        padding = bytes(sessions.SLOT_CAPACITY - len(payload))
        for version, tail, valid in ((1, padding, True), (1, b"", False), (2, padding, True),
                                     (2, b"", True), (2, b"\x00", False),
                                     (2, padding[:-1] + b"X", False)):
            with self.subTest(version=version, extent=len(tail), valid=valid):
                record = f"KSMSES0{version}".encode() + fields + tail
                path = self.root / "outcome.kasumi"
                path.write_bytes(record)
                if valid:
                    self.assertEqual(sessions.terminal_digests(path, str(target), "outcome"),
                                     (hashlib.sha256(record).hexdigest(), len(payload),
                                      hashlib.sha256(payload).hexdigest()))
                else:
                    with self.assertRaises(ValueError):
                        sessions.terminal_digests(path, str(target), "outcome")

    def test_bounded_page_chain_resolves_claim_and_terminal_ordinals(self):
        self.db.execute("CREATE TABLE position(ord INTEGER PRIMARY KEY, claim INTEGER, id TEXT, digest TEXT)")
        ids = [sessions.session_id(self.nonce, i // 2) for i in range(4)]
        for i, identifier in enumerate(ids):
            self.db.execute("INSERT INTO position VALUES(?,?,?,?)", (i + 1, int(i % 2 == 0), identifier, self.digest))
        first = dict(index=0, scanned_from=1, scanned_through=2, entries=1, first_session=ids[0],
                     last_session=ids[0], next={"after_ordinal": 2, "after_row_sha256": self.digest})
        second = dict(index=1, scanned_from=3, scanned_through=4, entries=1, first_session=ids[2],
                      last_session=ids[2], next=None)
        obs = dict(pages=[first, second], head={"count": 4, "last_applied_revision": 8}, sessions=2,
                   completed=1, aborted=1, pending=0, max_page_entries=1,
                   aggregate=dict(last_binding_revision=8, completed=1, aborted=1, claimed_without_terminal=0))
        sessions.check_pages(self.db, obs, 2, 1)
        for index, change in ((0, {"next": {"after_ordinal": 2, "after_row_sha256": "00" * 32}}),
                               (1, {"scanned_from": 2}), (1, {"entries": 257}), (0, {"first_session": ids[2]})):
            altered = copy.deepcopy(obs)
            altered["pages"][index].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                sessions.check_pages(self.db, altered, 2, 1)

    def test_kill_requires_barrier_in_original_stdout_between_dispatch_and_completion(self):
        marker = "KASUMI_FLOOR_WRITE_OUTSTANDING"
        payload = {"process_id": 22, "ordinal": 3}
        process = dict(stage="kill", signal=9, exit_code=None, process_id=22,
                       stdout="logs/kill.stdout", stderr="logs/kill.stderr", argv=["test-bin", "--exact", "suite"])
        receipt = dict(process, target=3, marker=marker, seconds_from_marker_to_reap=0.02,
                       marker_payload=payload, operation_returned=False)
        dispatch = b"test suite ... KASUMI_FLOOR_DISPATCH 3\n"
        barrier = marker.encode() + b" " + json.dumps(payload).encode() + b"\n"
        for label, output in (("passed", dispatch + barrier), ("no-barrier", dispatch),
                              ("duplicate", dispatch + barrier * 2), ("returned", dispatch + barrier +
                              b"KASUMI_FLOOR_WRITTEN 3\n"), ("wrong-order", barrier + dispatch),
                              ("wrong-request", dispatch.replace(b"3", b"9") + barrier)):
            self.file(process["stdout"], output)
            with self.subTest(label=label):
                if label == "passed":
                    self.assertEqual(sessions.original_kill(self.root, receipt, process, "kill", 3, marker), payload)
                else:
                    with self.assertRaises(ValueError):
                        sessions.original_kill(self.root, receipt, process, "kill", 3, marker)


if __name__ == "__main__":
    unittest.main()
