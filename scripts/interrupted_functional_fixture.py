"""Synthetic functional admission interrupted by a reboot during the workspace gate."""
import datetime as dt
import hashlib
from pathlib import Path
import tarfile
from unittest.mock import patch

import attempt_index
import release_gate

TARGET = "aarch64-apple-darwin"
HOST = "fixture-mac"
STARTED_AT = "2025-01-01T00:00:00+00:00"
_START = int(dt.datetime.fromisoformat(STARTED_AT).timestamp())
BOOT_TIME = _START + 300


def make_interrupted(root, attempt_id="interrupted"):
    """Stage the 15 completed gates and the two still-running process records in a test journal."""
    root = Path(root).resolve(strict=True)
    if not (root / "attempts").exists():
        attempt_index.create(root, "fixture-journal", HOST, TARGET)
    head = attempt_index.head(root)
    output = root / attempt_id
    attempt_index.begin(root, attempt_id, "functional", output, STARTED_AT)
    source = output / "source"
    runner = output / "runner"
    (source / "scripts").mkdir(parents=True)
    runner.mkdir()
    (output / "tools").mkdir()
    (output / "tools/python").write_bytes(b"synthetic interpreter\n")
    python = {"path": "/fixture/bin/python3", "sha256": release_gate.sha256(output / "tools/python")}
    # Small stand-ins keep transport tests independent of actual compilers and source archives.
    for name in ("Cargo.lock", "scripts/release_gate.py", "scripts/gate_process.py", "scripts/attempt_index.py"):
        (source / name).write_text("# synthetic " + name + "\n")
    files = release_gate.inventory(source)
    release_gate.write_json(output / "source-files.json", files)
    with tarfile.open(output / "source.tar", "w") as archive:
        for name in files:
            archive.add(source / name, arcname=name)
    attempt = {key: head[key] for key in ("journal_id", "host", "target")}
    attempt.update(id=attempt_id, kind="functional", custody_root=str(root), output=attempt_id)
    evidence = {
        "schema": 1, "attempt": attempt, "status": "running", "dispatch_started": True,
        "started_at": STARTED_AT, "jobs": 2, "gate_timeout_seconds": 86400, "gates": [],
        "execution_description": "synthetic interrupted functional run",
        "scope": "functional gates only; not final production release acceptance",
        "source_commit": "1" * 40, "source_tree": "2" * 40,
        "source_archive_sha256": release_gate.sha256(output / "source.tar"),
        "source_files_sha256": release_gate.sha256(output / "source-files.json"),
        "lockfile_sha256": files["Cargo.lock"]["sha256"],
        "toolchain": release_gate.TOOLCHAIN, "python_version": "3.12.0 (synthetic)",
        "python_executable": {**python, "artifact": "tools/python"},
        "runner_inputs": {name: files[name]["sha256"] for name in
                          ("scripts/release_gate.py", "scripts/gate_process.py")},
        "journal_inputs": {"scripts/attempt_index.py": files["scripts/attempt_index.py"]["sha256"]},
        "build_environment": {release_gate.AWS_LC_USE_SYSTEM: "0", "SOURCE_DATE_EPOCH": str(_START - 1)},
    }

    def running(command, ordinal):
        executable = python if command[0] == python["path"] else {
            "path": "/fixture/bin/" + command[0], "sha256": hashlib.sha256(command[0].encode()).hexdigest()}
        birth = (f"darwin:{_START + ordinal * 2 + 1}:123456" if head["target"] == TARGET
                 else f"linux:{10000 + ordinal * 200}")
        return {
            "status": "running", "command": command, "working_directory": str(source),
            "executable": executable, "process_group": 8000 + ordinal, "leader_birth": birth,
            "timeout_seconds": 86400, "timed_out": False, "received_signals": [],
            "cleanup": None, "error": None, "exit_code": None, "process_exit_code": None,
        }

    command = [python["path"], "-B", "-S", str(source / "scripts/release_gate.py"),
               release_gate.PREPARED_COMMAND, "--output", str(output)]
    release_gate.write_json(runner / "process.json", running(command, 0))
    progress = []
    for ordinal, (name, command) in enumerate(release_gate.functional_gates(2, python["path"]), 1):
        progress.append(f"Running {name} ({output / (name + '.log')})\n")
        process = running(command, ordinal)
        observed = dt.datetime.fromtimestamp(_START + ordinal * 2, dt.timezone.utc)
        before = {"observed_at": observed.isoformat(), "available": False, "cgroups": {}, "errors": []}
        if name == "workspace":
            release_gate.write_json(output / "workspace-process.json", process)
            release_gate.write_json(output / "workspace-resources.json", {"before": before, "after": None})
            (output / "workspace.log").write_bytes(b"unfinished workspace output\n")
            break
        code = int(name == "python")
        cleanup = {"group": process["process_group"], "before": [], "after": [], "drained": True,
                   "errors": [], "signals": [], "process_returncode": code}
        process.update(status="failed" if code else "passed", duration_seconds=0.1, cleanup=cleanup,
                       exit_code=code, process_exit_code=code)
        after = {**before, "observed_at": (observed + dt.timedelta(seconds=2)).isoformat()}
        # Use the real gate result writer and its process, log and resource digests.
        with patch.object(release_gate.gate_process, "run", return_value=process), \
                patch.object(release_gate, "memory_observation", side_effect=[before, after]):
            gate = release_gate.run_gate(name, command, source, output, {}, evidence["gate_timeout_seconds"])
        evidence["gates"].append({**gate, "generated_outputs": []})
    (runner / "output.log").write_text("".join(progress))
    release_gate.write_json(output / "evidence.json", evidence)
    return output
