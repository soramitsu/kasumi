"""Standalone initialization shared by the release qualification runners."""
import json
from pathlib import Path
import socket
import time

import domain_run
from domain_run import require


TENANT = "smoke"
POLICIES = {"directory-policy": {"extent_bytes": 10485760, "max_entries": 32768},
            "file-allocation-policy": {"maximum_extra_extent_bytes": 1048576},
            "tenant-audit-placements": {"__kasumi_control": {"kind": "local_replica_only"},
                                        TENANT: {"kind": "local_replica_only"}}}


def init_inputs(port):
    return {**POLICIES, "network": {
        "mcp_listen": f"127.0.0.1:{port}", "mcp_public_url": f"https://localhost:{port}/mcp",
        "native_listen": f"127.0.0.1:{port + 1}", "admin_listen": f"127.0.0.1:{port + 2}"}}


def init_args(installation, paths):
    args = ["init", "--mode", "standalone", str(installation)]
    for name, path in sorted(paths.items()):
        args.extend(["--" + name, path])
    return [*args, "--tenant", TENANT]


def retain_inputs(run, port, *, durable):
    """Retain the exact JSON bytes used by each standalone runner."""
    paths = {}
    for name, value in sorted(init_inputs(port).items()):
        path = run.output / (name + ".json")
        if durable:
            domain_run.durable_json(path, value)
        else:
            with path.open("x") as stream:
                json.dump(value, stream, sort_keys=True)
        paths[name] = str(run.configuration(name, path))
    return paths


def replay_inputs(facts, label):
    """Read retained settings here and rebuild command paths on the original host."""
    import verify_release_acceptance as acceptance

    report = facts["report"]
    expected = init_inputs(report["invocation"]["parameters"]["base_port"])
    entries = report["configurations"]
    require([entry["id"] for entry in entries] == sorted(expected),
            label + " configuration roster differs")
    original = Path(report["custody_root"])
    paths = {}
    for entry in entries:
        name, ref = entry["id"], entry["file"]
        require(acceptance.json_reference(facts["custody"], ref) == expected[name],
                label + " configuration changed: " + name)
        paths[name] = str(original / ref["path"])
    return paths


def wait_for_listeners(port, count):
    """Wait for loopback listeners. Subsequent native and MCP calls authenticate both peers."""
    deadline = time.monotonic() + 90
    ports = list(range(port, port + count))
    for selected in ports:
        while True:
            try:
                with socket.create_connection(("127.0.0.1", selected), timeout=.5):
                    break
            except OSError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(.1)
    return {"listeners": ports}
