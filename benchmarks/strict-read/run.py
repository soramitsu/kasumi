#!/usr/bin/env python3
"""Cost of audited reads and writes on one node of many tenants. See benchmarks/STRICT-READ.md.

  run.py prepare --kasumi-bin DIR --driver PATH --work DIR [options]
  run.py measure --kasumi-bin DIR --driver PATH --work DIR --output DIR [options]
  run.py compare --output DIR --before LABEL --after LABEL

`prepare` installs a standalone node under --work, enrolls --tenants tenants on
it, creates --collections audited collections in each and loads --keys
documents into the first one. It leaves the node stopped. `measure` starts that
node, with any build of kasumid, drives --measured-tenants of its tenants
through the native authenticated interface while the others stay idle, and
stops it. It can run again and again on one prepared node, so the audit history
grows from case to case; copy the directory aside to measure two builds on the
same store.

Every case records latency percentiles, the server's CPU time, bytes written,
the machine's load average and, from a kasumid built with the `sync-trace`
feature of kasumi-store, the commits, synchronizations and the directory pages
and log bytes read and written. Counts per command do not depend on how busy the
machine is; latencies do. `compare` pairs the runs of two labels in the order
they were recorded and prints how the second changed each figure, with the
spread over the pairs.

Results: one JSON line per case in OUTPUT/results.jsonl and a table on stdout.
Nothing written there contains credentials or document bodies.
"""
from __future__ import annotations

import argparse
import contextlib
import json
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys
import time
import uuid

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "redis-comparison"))
sys.path.insert(0, str(HERE.parent.parent / "scripts"))
import dev_standalone  # noqa: E402
import procstat  # noqa: E402

STATE = "strict-read.json"
WORKLOADS = ("idle", "point-read", "batch-read", "range-scan", "point-write", "mixed", "sequence")
TRACE_SECONDS = 1
TRANSFERS = ("segment_read", "directory_read", "segment_write", "directory_write")
TRACE_LINE = re.compile(r"^kasumi-sync-trace elapsed_s=")
FIELD = re.compile(r" (commits|syncs|sync_ms|state_waits|state_wait_ms)=(\d+)(?= |$)")
TRANSFER = re.compile(r" (%s)=(\d+)/(\d+)B/(\d+)ms" % "|".join(TRANSFERS))


def fail(message, completed=None):
    detail = "" if completed is None else ": " + completed.stderr.decode(errors="replace")[-3000:]
    raise RuntimeError(message + detail)


def parse_trace(lines):
    """Sum the per-interval deltas of the sync-trace lines, or None without any."""
    total, seen = {}, 0
    for line in lines:
        if not TRACE_LINE.match(line):
            continue
        seen += 1
        for name, value in FIELD.findall(line):
            total[name] = total.get(name, 0) + int(value)
        for name, calls, size, spent in TRANSFER.findall(line):
            for suffix, value in (("calls", calls), ("bytes", size), ("ms", spent)):
                key = f"{name}_{suffix}"
                total[key] = total.get(key, 0) + int(value)
    return {**total, "intervals": seen} if seen else None


class Node:
    """The one node under --work: its files, its server process and its watchers."""

    def __init__(self, arguments):
        self.binaries = Path(arguments.kasumi_bin).resolve()
        self.driver = str(Path(arguments.driver).resolve())
        self.directory = Path(arguments.work).resolve()
        self.installation = self.directory / "installation"
        self.configuration = self.installation / "kasumi.json"
        self.log = self.directory / "server.log"
        self.environment = dev_standalone.children(self.directory)
        self.server = None
        self.watchers = []

    def profile(self, tenant, role="application"):
        name = {"application": "default", "operator": "operator", "control": "control"}[role]
        name = name if tenant in ("default", None) else f"{tenant}-{name}"
        return self.installation / "profiles" / f"{name}.json"

    def command(self, *command, check=True):
        completed = dev_standalone.run(command, env=self.environment)
        if check and completed.returncode != 0:
            fail(f"{Path(command[0]).name} {command[1]} failed", completed)
        return completed

    def client(self, name, profile):
        """The administrative client configuration of PROFILE, created once."""
        path = self.directory / f"{name}-client.json"
        if not path.exists():
            dev_standalone.private_write(path, dev_standalone.admin_client(dev_standalone.read_json(profile)))
        return path

    def manage(self, operation):
        path = self.directory / "operation.json"
        with contextlib.suppress(FileNotFoundError):
            path.unlink()
        dev_standalone.private_write(path, operation)
        control = self.client("control", self.profile(None, "control"))
        completed = self.command(self.binaries / "kasumictl", "--config", control, "manage", path)
        return json.loads(completed.stdout)

    def metrics(self):
        control = self.client("control", self.profile(None, "control"))
        completed = self.command(self.binaries / "kasumictl", "--config", control, "metrics", check=False)
        figures = {}
        for line in completed.stdout.decode(errors="replace").splitlines():
            name, _, value = line.rpartition(" ")
            if line.startswith("kasumi_storage_"):
                with contextlib.suppress(ValueError):
                    figures[name.removeprefix("kasumi_storage_")] = float(value)
        return figures

    def start(self, trace=False, watched=()):
        environment = dict(self.environment)
        if trace:
            environment["KASUMI_SYNC_TRACE_SECS"] = str(TRACE_SECONDS)
        with self.log.open("ab") as log:
            self.server = subprocess.Popen(
                [str(self.binaries / "kasumid"), "serve", str(self.configuration)],
                stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=environment, start_new_session=True)
        # A credential that expired while the node was stopped is recovered by
        # its watcher, so the watchers start before the first authenticated call.
        with (self.directory / "credential.log").open("ab") as log:
            for profile in (self.profile(None, "control"), *watched):
                self.watchers.append(subprocess.Popen(
                    [str(self.binaries / "kasumid"), "credential", "watch", str(profile)],
                    stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=self.environment,
                    start_new_session=True))
        started = time.monotonic()
        while True:
            if self.server.poll() is not None:
                fail(f"kasumid serve exited; see {self.log}")
            status, document = dev_standalone.data(
                self.binaries, self.profile("default"), "collections", env=self.environment)
            if status == 0 and document and document.get("ok"):
                return time.monotonic() - started
            if time.monotonic() - started > 1800:
                fail(f"kasumid is not ready: {document}")
            time.sleep(0.25)

    def stop(self):
        for watcher in self.watchers:
            dev_standalone.stop_child(watcher, "watcher", 10)
        self.watchers = []
        outcome = dev_standalone.stop_child(self.server, "server", 600)
        self.server = None
        if outcome == "killed":
            fail("kasumid did not stop within 600 s")

    def drive(self, tenants, workload, clients, options):
        output = self.directory / f"driver-{time.monotonic_ns()}.json"
        command = [self.driver, "--system", "kasumi", "--workload", workload, "--clients", clients,
                   "--profile", ",".join(str(self.profile(tenant)) for tenant in tenants),
                   "--collection", "bench0", "--output", output,
                   *(part for name, value in options.items() for part in (f"--{name}", value))]
        for attempt in range(5):
            completed = subprocess.run([str(part) for part in command], stdin=subprocess.DEVNULL, capture_output=True)
            if completed.returncode == 0:
                break
            # A connection has a deadline that an overloaded machine can miss
            # before the driver sent anything; every other failure counts.
            if attempt == 4 or not completed.stderr.startswith(b"Error: connect Kasumi"):
                fail(f"driver {workload} failed", completed)
            time.sleep(2)
        report = json.loads(output.read_text())
        output.unlink()
        if report["errors"]:
            fail(f"{workload} reported {report['errors']} errors: {report['first_error']}")
        return report


def tenant_name(index):
    return "default" if index == 0 else f"tenant{index:03}"


def definition(name):
    return {
        "name": name, "write_mode": "mutable", "retention_class": "operational", "strict_read_audit": True,
        "schema": {"type": "object", "properties": {"n": {"type": "integer"}, "v": {"type": "integer"},
                                                     "pad": {"type": "string"}}},
        "indexes": [{"name": "n", "fields": [{"path": "/n", "kind": "number"}]}],
    }


def install(node, arguments, port):
    inputs = {
        "directory-policy": {"extent_bytes": 10485760, "max_entries": 32768},
        "file-allocation-policy": {"maximum_extra_extent_bytes": 1048576},
        "network": dev_standalone.network(dev_standalone.ports(port)),
        "tenant-audit-placements": {"__kasumi_control": {"kind": "local_replica_only"},
                                    "default": {"kind": "local_replica_only"}},
    }
    for name, value in inputs.items():
        dev_standalone.private_write(node.directory / f"{name}.json", value)
    node.command(node.binaries / "kasumid", "init", "--mode", "standalone", node.installation,
                 *[part for name in inputs for part in (f"--{name}", node.directory / f"{name}.json")],
                 "--tenant", "default")
    return set_cache(node, arguments.cache_bytes)["tenants"][0]


def set_cache(node, size):
    """Limit the native cache of the stopped node; returns its settings."""
    settings = dev_standalone.read_json(node.configuration)
    settings["persistent_disk"]["native_storage"]["byte_limit"] = size
    replacement = node.installation / "kasumi-strict-read.json"
    dev_standalone.private_write(replacement, settings)
    replacement.replace(node.configuration)
    return settings


def stage(node, template, tenants):
    """Record each later tenant while the node is stopped; returns its incarnation."""
    incarnations = {}
    for tenant in tenants:
        incarnations[tenant] = str(uuid.uuid4())
        request = node.directory / f"stage-{tenant}.json"
        dev_standalone.private_write(request, {
            "operation_id": str(uuid.uuid4()), "tenant": tenant, "incarnation": incarnations[tenant],
            "initial_policy": template["initial_policy"], "initial_limits": template["initial_limits"],
            "audit_placement": {"kind": "local_replica_only"}})
        node.command(node.binaries / "kasumid", "tenant", "stage", node.configuration, request)
    return incarnations


def topology_version(document):
    """The committed Control topology version anywhere in a status document."""
    if isinstance(document, dict):
        if isinstance(document.get("control_topology_version"), int):
            return document["control_topology_version"]
        document = document.values()
    elif not isinstance(document, list):
        return None
    return next((version for item in document if (version := topology_version(item)) is not None), None)


def activate(node, tenant, incarnation):
    for operation in ("approve_tenant", "prepare_tenant", "initialize_tenant"):
        node.manage({"operation": operation, "tenant": tenant})
    version = topology_version(node.manage({"operation": "status"}))
    if version is None:
        fail("the Control status has no topology version")
    node.manage({"operation": "activate_tenant", "tenant": tenant, "expected_topology_version": version})
    # The staged tenant has the installation's policy, so the same principals
    # and client certificates serve it.
    for role, principal, scopes in (("application", "application", ["read", "write"]),
                                    ("operator", "administrator", None)):
        original = dev_standalone.read_json(node.profile("default", role))
        if scopes is None:
            policy = dev_standalone.read_json(node.configuration)["tenants"][0]["initial_policy"]
            scopes = sorted({action for grant in policy["grants"] if grant["principal"] == principal
                             for action in grant["actions"]})
        request = node.directory / f"credential-{tenant}-{role}.json"
        dev_standalone.private_write(request, {
            "family_id": str(uuid.uuid4()), "principal": principal, "tenant": tenant,
            "resource": {"kind": "database", "incarnation": incarnation}, "scopes": scopes,
            "lifetime_seconds": 3600})
        deadline = time.monotonic() + 60
        while True:
            completed = node.command(
                node.binaries / "kasumid", "credential", "create", node.profile(None, "control"), request,
                node.profile(tenant, role), original["identity"]["certificate"],
                original["identity"]["private_key"], check=False)
            if completed.returncode == 0:
                break
            if time.monotonic() > deadline:
                fail(f"no credential for {tenant}", completed)
            time.sleep(0.5)


def prepare(arguments):
    directory = Path(arguments.work).resolve()
    directory.mkdir(mode=0o700, parents=True)
    (directory / "tmp").mkdir(mode=0o700)
    node = Node(arguments)
    tenants = [tenant_name(index) for index in range(arguments.tenants)]
    template = install(node, arguments, arguments.base_port)
    incarnations = stage(node, template, tenants[1:])
    started = time.monotonic()
    try:
        node.start()
        for tenant in tenants[1:]:
            activate(node, tenant, incarnations[tenant])
            print(f"enrolled {tenant} after {time.monotonic() - started:.0f} s", flush=True)
        for tenant in tenants:
            operator = node.client(f"operator-{tenant}", node.profile(tenant, "operator"))
            for index in range(arguments.collections):
                path = directory / f"bench{index}.collection.json"
                if not path.exists():
                    dev_standalone.private_write(path, definition(f"bench{index}"))
                node.command(node.binaries / "kasumictl", "--config", operator, "create-collection", path)
            node.drive([tenant], "load", 4, {"keys": arguments.keys, "value-bytes": arguments.value_bytes})
            print(f"loaded {tenant} after {time.monotonic() - started:.0f} s", flush=True)
        figures = node.metrics()
    finally:
        node.stop()
    dev_standalone.private_write(directory / STATE, {
        "tenants": tenants, "keys": arguments.keys, "value_bytes": arguments.value_bytes,
        "collections": arguments.collections, "cache_bytes": arguments.cache_bytes, "commands": 0})
    print(json.dumps({"prepared": str(directory), "storage": figures}, sort_keys=True))


def per_command(entry):
    """The figures of one case divided by its commands."""
    commands = entry["commands"] or 1
    trace, server = entry["trace"], entry["server"]
    figures = {"cpu_ms": server["cpu_seconds"] * 1e3 / commands,
               "user_ms": server["user_seconds"] * 1e3 / commands,
               "written_kib": server["logical_bytes_written"] / 1024 / commands}
    if "instructions" in server:
        figures["million_instructions"] = server["instructions"] / 1e6 / commands
    if trace:
        figures |= {
            "commits": trace.get("commits", 0) / commands, "syncs": trace.get("syncs", 0) / commands,
            "directory_pages_read": trace["directory_read_bytes"] / 16384 / commands,
            "directory_read_kib": trace["directory_read_bytes"] / 1024 / commands,
            "directory_written_kib": trace["directory_write_bytes"] / 1024 / commands,
            "log_written_kib": trace["segment_write_bytes"] / 1024 / commands,
        }
    return {name: round(value, 3) for name, value in figures.items()}


def measure(arguments):
    node = Node(arguments)
    state_path = node.directory / STATE
    state = dev_standalone.read_json(state_path)
    output = Path(arguments.output).resolve()
    output.mkdir(parents=True, exist_ok=True)
    tenants = state["tenants"][:arguments.measured_tenants]
    options = {"keys": state["keys"], "value-bytes": state["value_bytes"], "duration-seconds": arguments.duration,
               "warmup-seconds": arguments.warmup, "batch-size": arguments.batch_size,
               "snapshot-documents": arguments.snapshot_documents, "scan-limit": arguments.scan_limit}
    if arguments.cache_bytes not in (None, state["cache_bytes"]):
        set_cache(node, arguments.cache_bytes)
        state["cache_bytes"] = arguments.cache_bytes
    try:
        ready = node.start(trace=True, watched=[node.profile(tenant) for tenant in tenants])
        print(f"{arguments.label}: ready after {ready:.1f} s", flush=True)
        for workload in arguments.workloads.split(","):
            for clients in [0] if workload == "idle" else map(int, arguments.clients.split(",")):
                before_storage, load = node.metrics(), procstat.load_average()
                offset = node.log.stat().st_size
                before = procstat.sample(node.server.pid)
                sampled = None
                if arguments.profile_seconds and sys.platform == "darwin":
                    path = output / f"{arguments.label}-{workload}-{clients}.sample.txt"
                    sampled = subprocess.Popen(
                        ["/bin/sh", "-c", 'sleep "$1"; exec /usr/bin/sample "$2" "$3" -file "$4"', "sh",
                         str(arguments.warmup), str(node.server.pid), str(arguments.profile_seconds), str(path)],
                        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                if workload == "idle":
                    time.sleep(arguments.warmup + arguments.duration)
                    report = {"workload": workload, "clients": 0, "operations": 0, "warmup_seconds": arguments.warmup,
                              "elapsed_seconds": arguments.duration, "throughput_ops_per_second": 0}
                else:
                    report = node.drive(tenants, workload, clients, options)
                after = procstat.sample(node.server.pid)
                # The reporter writes each interval's line at its end.
                time.sleep(TRACE_SECONDS + 0.5)
                with node.log.open("rb") as log:
                    log.seek(offset)
                    trace = parse_trace(log.read().decode(errors="replace").splitlines())
                if sampled is not None:
                    sampled.wait()
                # Warm-up commands cost the server the same as measured ones.
                scale = (report["elapsed_seconds"] + report["warmup_seconds"]) / report["elapsed_seconds"]
                calls = 69 if workload == "sequence" else 1
                entry = {
                    **report, "label": arguments.label, "tenants": len(state["tenants"]),
                    "measured_tenants": len(tenants), "collections": state["collections"],
                    "cache_bytes": state["cache_bytes"], "commands_before": state["commands"],
                    "commands": report["operations"] * calls * scale, "ready_seconds": ready,
                    "server": procstat.delta(before, after), "rss_bytes": after["rss_bytes"], "trace": trace,
                    "storage_before": before_storage, "storage_after": node.metrics(),
                    "load_average_before": load, "load_average_after": procstat.load_average(),
                    "machine": platform.platform(),
                    "recorded_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                }
                entry["per_command"] = per_command(entry)
                state["commands"] += int(entry["commands"])
                with (output / "results.jsonl").open("a") as results:
                    results.write(json.dumps(entry, sort_keys=True) + "\n")
                print(json.dumps({
                    "label": arguments.label, "workload": workload, "clients": clients,
                    "ops_per_second": round(report["throughput_ops_per_second"], 1),
                    **{name: round((report.get(f"{name}_microseconds") or 0) / 1000, 2) for name in ("p50", "p90", "p99")},
                    **entry["per_command"], "load": load[0]}), flush=True)
    finally:
        node.stop()
        temporary = state_path.with_suffix(".pending")
        with contextlib.suppress(FileNotFoundError):
            temporary.unlink()
        dev_standalone.private_write(temporary, state)
        os.replace(temporary, state_path)


def pairs(entries, before, after):
    """Compare the runs of two labels, case by case, in the order recorded."""
    cases = {}
    for entry in entries:
        if entry["label"] in (before, after):
            case = cases.setdefault((entry["workload"], entry["clients"]), {before: [], after: []})
            latencies = {f"{name}_ms": entry[f"{name}_microseconds"] / 1000 for name in ("p50", "p90", "p99")
                         if entry.get(f"{name}_microseconds") is not None}
            case[entry["label"]].append({"load": entry["load_average_before"][0], **latencies,
                                         "ops_per_second": entry["throughput_ops_per_second"],
                                         **entry["per_command"]})
    for (workload, clients), case in cases.items():
        runs = list(zip(case[before], case[after]))
        for name in runs[0][0] if runs else ():
            if name not in runs[0][1]:
                continue
            old, new = ([run[side][name] for run in runs] for side in (0, 1))
            ratios = [b / a for a, b in zip(old, new) if a]
            yield {"workload": workload, "clients": clients, "figure": name, "pairs": len(runs),
                   "before": round(statistics.median(old), 3), "after": round(statistics.median(new), 3),
                   **({} if name == "load" or not ratios else {
                       "ratio": round(statistics.median(ratios), 3),
                       "ratio_range": [round(min(ratios), 3), round(max(ratios), 3)]})}


def compare(arguments):
    with (Path(arguments.output) / "results.jsonl").open() as results:
        for row in pairs(map(json.loads, results), arguments.before, arguments.after):
            print(json.dumps(row))


def parse(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    commands = parser.add_subparsers(dest="command", required=True)
    for name, action in (("prepare", prepare), ("measure", measure)):
        command = commands.add_parser(name)
        command.set_defaults(action=action)
        command.add_argument("--kasumi-bin", required=True, help="directory of kasumid and kasumictl")
        command.add_argument("--driver", required=True, help="kasumi-bench-compare")
        command.add_argument("--work", required=True, help="directory of the node")
        if name == "prepare":
            command.add_argument("--tenants", type=int, default=20)
            command.add_argument("--keys", type=int, default=5000, help="documents per tenant")
            command.add_argument("--value-bytes", type=int, default=1024)
            command.add_argument("--collections", type=int, default=1, help="audited collections per tenant")
            command.add_argument("--cache-bytes", type=int, default=16 << 20, help="native page and value cache")
            command.add_argument("--base-port", type=int, default=27500)
        else:
            command.add_argument("--output", required=True)
            command.add_argument("--label", default="kasumi")
            command.add_argument("--measured-tenants", type=int, default=1)
            command.add_argument("--cache-bytes", type=int, help="change the native cache of the node first")
            command.add_argument("--clients", default="1,8,32")
            command.add_argument("--workloads", default="point-read,point-write,sequence")
            command.add_argument("--duration", type=int, default=20)
            command.add_argument("--warmup", type=int, default=2)
            command.add_argument("--batch-size", type=int, default=10)
            command.add_argument("--snapshot-documents", type=int, default=32)
            command.add_argument("--scan-limit", type=int, default=50)
            command.add_argument("--profile-seconds", type=int, default=0,
                                 help="macOS: also run `sample` on the server for this long in every case")
    command = commands.add_parser("compare")
    command.set_defaults(action=compare)
    for name in ("--output", "--before", "--after"):
        command.add_argument(name, required=True)
    selected = parser.parse_args(arguments)
    if selected.command == "measure":
        unknown = set(selected.workloads.split(",")) - set(WORKLOADS)
        if unknown:
            parser.error(f"unknown workloads {sorted(unknown)}")
    return selected


if __name__ == "__main__":
    parsed = parse()
    parsed.action(parsed)
