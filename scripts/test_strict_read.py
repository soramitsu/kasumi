import importlib.util
from pathlib import Path
import unittest


SOURCE = Path(__file__).resolve().parents[1] / "benchmarks/strict-read/run.py"
SPEC = importlib.util.spec_from_file_location("strict_read_run", SOURCE)
run = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(run)


def line(commits, reads):
    return (f"kasumi-sync-trace elapsed_s=1.0 commits={commits} syncs={commits * 6} sync_ms=3"
            f" segment_read=1/100B/0ms directory_read={reads}/{reads * 16384}B/2ms"
            f" segment_write=3/2048B/0ms directory_write=4/32768B/1ms")


class StrictReadBenchmarkTests(unittest.TestCase):
    def test_a_trace_sums_its_intervals_and_ignores_other_lines(self):
        trace = run.parse_trace([line(2, 10), "a commits=9 log line", line(3, 5)])
        self.assertEqual(trace["intervals"], 2)
        self.assertEqual(trace["commits"], 5)
        self.assertEqual(trace["syncs"], 30)
        self.assertEqual(trace["directory_read_calls"], 15)
        self.assertEqual(trace["directory_read_bytes"], 15 * 16384)
        self.assertEqual(trace["segment_write_bytes"], 4096)
        self.assertIsNone(run.parse_trace(["nothing traced"]))

    def test_figures_are_per_command(self):
        entry = {"commands": 5, "trace": run.parse_trace([line(2, 10), line(3, 5)]),
                 "server": {"cpu_seconds": 0.5, "user_seconds": 0.25, "logical_bytes_written": 10240}}
        figures = run.per_command(entry)
        self.assertEqual(figures["commits"], 1)
        self.assertEqual(figures["syncs"], 6)
        self.assertEqual(figures["directory_pages_read"], 3)
        self.assertEqual(figures["cpu_ms"], 100)
        self.assertEqual(figures["written_kib"], 2)
        # A server built without the trace still has its own counters.
        self.assertEqual(set(run.per_command({**entry, "trace": None})), {"cpu_ms", "user_ms", "written_kib"})

    def test_the_topology_version_is_found_at_any_depth(self):
        self.assertEqual(run.topology_version({"a": [{"b": {"control_topology_version": 7}}]}), 7)
        self.assertIsNone(run.topology_version({"a": [1, "control_topology_version"]}))

    def test_two_labels_are_compared_pair_by_pair(self):
        def entry(label, p50, commits, workload="point-read"):
            return {"label": label, "workload": workload, "clients": 1, "load_average_before": [3.0, 2, 1],
                    "p50_microseconds": p50, "p90_microseconds": None, "throughput_ops_per_second": 10,
                    "per_command": {"commits": commits}}
        rows = {row["figure"]: row for row in run.pairs(
            [entry("a", 8000, 2), entry("b", 2000, 1), entry("other", 1, 1), entry("a", 40000, 2),
             entry("b", 20000, 1), entry("a", 6000, 2), entry("b", 1500, 1), entry("a", 9000, 2),
             entry("a", 9000, 2, "idle")], "a", "b")}
        self.assertEqual(rows["p50_ms"], {
            "workload": "point-read", "clients": 1, "figure": "p50_ms", "pairs": 3, "before": 8, "after": 2,
            "ratio": 0.25, "ratio_range": [0.25, 0.5]})
        self.assertEqual(rows["commits"]["ratio"], 0.5)
        self.assertEqual(rows["load"]["before"], 3)
        self.assertNotIn("ratio", rows["load"])

    def test_unknown_workloads_are_refused(self):
        required = ["measure", "--kasumi-bin", "b", "--driver", "d", "--work", "w", "--output", "o"]
        self.assertEqual(run.parse(required).measured_tenants, 1)
        with self.assertRaises(SystemExit):
            run.parse([*required, "--workloads", "point-read,nothing"])


if __name__ == "__main__":
    unittest.main()
