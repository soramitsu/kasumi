"""Round-trip a synthetic interrupted functional run through native custody transport."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import attempt_index
import interrupted_functional_fixture as fixture
import transport_attempt_journal as custody
import verify_release_acceptance as acceptance


class RebootTransportTests(unittest.TestCase):
    def test_relocated_reboot_failure_preserves_process_records_and_cannot_be_selected(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory).resolve()
            root = base / "native"
            root.mkdir()
            run = fixture.make_interrupted(root)
            # Another admission closed normally before the older interruption was recorded.
            other = root / "preflight"
            attempt_index.begin(root, other.name, "installed", other, "2025-01-01T00:10:00+00:00")
            other.mkdir()
            attempt_index.finish_outcome(root, other.name, "failed", "2025-01-01T00:10:01+00:00",
                                         products={}, processes=[], dispatch_started=False)
            journal = root / "attempts/index.jsonl"
            prefix = journal.read_bytes()
            originals = {path.relative_to(root): path.read_bytes() for path in root.rglob("*")
                         if path.is_file() and path != journal and not path.is_relative_to(run / "source")}

            boot = {"source": "kern.boottime", "seconds": fixture.BOOT_TIME, "microseconds": 0}
            with patch.object(attempt_index, "read_boot_observation", return_value=boot):
                attempt_index.interrupt_after_reboot(root, run.name, attempt_index.head(root))
            head = attempt_index.head(root)
            self.assertTrue(journal.read_bytes().startswith(prefix))
            self.assertEqual(head["sequence"], 5)
            originals[journal.relative_to(root)] = journal.read_bytes()

            archive, producer = base / "attempts.tar", base / "producer.json"
            anchors = base / "heads.json"
            anchors.write_text(json.dumps([{"head": head, "original_root": str(root)}]))
            destination = base / "bundle/native-attempts" / head["journal_id"]
            destination.parent.mkdir(parents=True)
            cap = 8 << 20
            with patch.object(attempt_index, "read_boot_observation", side_effect=AssertionError("live replay")):
                transfer = custody.produce(root, archive, producer, cap)
                # Neither the producer's original paths nor its current boot exist on a collector.
                root.rename(base / "offline")
                receipt = custody.admit(archive, producer, transfer["producer_sha256"], anchors,
                                        cap, destination, base / "admission")
                self.assertEqual(receipt["status"], "admitted")
                self.assertEqual({row["id"]: (row["status"], row["selectable"]) for row in receipt["attempts"]},
                                 {run.name: ("interrupted", False), other.name: ("failed", False)})
                for relative, data in originals.items():
                    self.assertEqual((destination / relative).read_bytes(), data, str(relative))

                anchor = {"head": head, "original_root": str(root)}
                entries = attempt_index.replay(destination, **anchor)
                retained = [{"id": name, "receipt": entry["terminal"]["receipt"]}
                            for name, entry in entries.items()]
                acceptance.verify_attempts(destination, retained, {}, **anchor)
                for selected in ({run.name + "/evidence.json": "functional"},
                                 {other.name + "/outcome.json": "installed"}):
                    with self.subTest(selected=selected), self.assertRaisesRegex(ValueError, "selected attempt failed"):
                        acceptance.verify_attempts(destination, retained, selected, **anchor)

                # The interrupted gate still carries no exit code. Substitution must invalidate replay.
                gate = destination / run.name / "workspace-process.json"
                record = json.loads(gate.read_bytes())
                self.assertIsNone(record["exit_code"])
                gate.write_text(json.dumps({**record, "exit_code": 0}))
                with self.assertRaises(ValueError):
                    acceptance.verify_attempts(destination, retained, {}, **anchor)
