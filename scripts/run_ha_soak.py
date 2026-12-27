#!/usr/bin/env python3
"""Run the nine-process HA soak: a full measured day between startup and drain.

The measured interval is 86,400 seconds of continuous authenticated workload.
Starting the nine installed daemons and stopping them again each have their
own budget outside that interval. The workload is an owned candidate
``kasumictl session`` fed one write and one read-back per cycle; every reply is
retained and each heartbeat is a count over those raw rows. An authenticated
read proves issuer-managed credential renewal before every session rotation.
Archival, backup and membership
maintenance run from the operator's plan while the workload continues.

``--rehearsal-seconds`` runs the same code over a short interval. A rehearsal
is labelled non-qualifying in its report and journal outcome, and the
acceptance adapter rejects it.
"""
from __future__ import annotations

import sys
if __name__ == "__main__" and not (sys.flags.isolated and sys.flags.no_site
                                  and sys.flags.dont_write_bytecode):
    raise SystemExit("HA soak runner requires native Python -I -S -B")

import argparse
import hashlib
from itertools import zip_longest
import json
import os
from pathlib import Path
import re
import threading
import time
import uuid

if __name__ == "__main__":
    _scripts = Path(__file__).resolve(strict=True).parent
    if sys.pycache_prefix is not None or "PYTHONPYCACHEPREFIX" in os.environ:
        raise SystemExit("HA soak runner forbids a redirected Python bytecode cache")
    if ((_scripts / "__pycache__").exists() or (_scripts / "__pycache__").is_symlink()
            or any(path.suffix in {".pyc", ".pyo"} or
                   (path.suffix == ".py" and path.is_symlink())
                   for path in _scripts.rglob("*"))):
        raise SystemExit("HA soak runner requires source-only Python imports")
    sys.path.insert(0, str(_scripts))

import domain_run
from domain_run import require
import process_ha_topology as topology
import repeatable_assembly as owned
import run_backup_cleanup
import verify_release_acceptance as acceptance

KIND = "ha-soak"
RUNNER = "scripts/run_ha_soak.py"
MODULES = ("scripts/run_backup_cleanup.py", *run_backup_cleanup.MODULES)
PLAN_SCHEMA = "kasumi-ha-soak-plan-v1"
# The qualifying contract. A run with any other value is a rehearsal.
QUALIFYING = {"duration_seconds": 86400, "heartbeat_seconds": 60, "session_seconds": 1500,
              "startup_seconds": 3600, "drain_seconds": 3600}
# The client reloads its operator-owned credential for each request. Retain
# a separately authenticated renewal observation before opening each session.
KEYS = 1024
REPLY_SECONDS = 60
COMMAND_SECONDS = 3600
# Each maintenance kind runs when this fraction of the measured interval has
# passed, and may only use its own product command family.
MAINTENANCE = {
    "archival": (0.25, {("kasumid", ("audit",))}),
    "backup": (0.5, {("kasumid", ("backup",))}),
    "membership-maintenance": (0.75, {("kasumictl", ("manage",)),
                                      ("kasumictl", ("authority-maintenance",))}),
}
RENEWAL = "credential-renewal"


def credential_observation(value, profile_sha256, previous=None):
    owned.exact(value, {"profile_sha256", "bearer_sha256", "expires_at_ms"},
                "authenticated soak credential")
    require(value["profile_sha256"] == profile_sha256
            and isinstance(value["bearer_sha256"], str)
            and re.fullmatch(r"[0-9a-f]{64}", value["bearer_sha256"])
            and type(value["expires_at_ms"]) is int and value["expires_at_ms"] > 0,
            "observed credential differs from the installed soak profile")
    if previous is not None:
        require(value["bearer_sha256"] != previous["bearer_sha256"]
                and value["expires_at_ms"] > previous["expires_at_ms"],
                "external issuer has not advanced the authenticated soak credential")
    return value


def archive_position(response):
    position = response["position"]
    stream = uuid.UUID(position["stream_id"])
    through = position["pruned_before"]
    require(stream.int > 0 and type(through) is int and through >= 0
            and response["persistence_failed"] is False, "invalid soak audit stream position")
    head = position["archive_head"]
    if head is None:
        require(through == 0, "soak audit position has no archive head")
    else:
        require(head["stream_id"] == position["stream_id"]
                and head["object"]["next_sequence"] == through
                and 0 <= head["object"]["first_sequence"] < through
                and re.fullmatch(r"[0-9a-f]{64}", head["object"]["ciphertext_sha256"]),
                "soak archive head differs from the stream position")
    return stream, through


def archive_progress(before, after):
    stream, start = archive_position(before)
    current, end = archive_position(after)
    require(current == stream and end > start, "no new records archived on the original soak stream")


def archive_observer(commands):
    first = commands["archival"][0]
    require(len(first) >= 4, "soak archival command requires a service audit profile")
    return [first[0], "audit", "status", first[3]]


def backup_creation(commands):
    creates = [command for command in commands["backup"] if command[1:3] == ["backup", "create"]]
    require(len(creates) == 1 and len(creates[0]) == 6,
            "soak backup needs one original checkpoint creation")
    command = creates[0]
    require(Path(command[3]).is_absolute() and Path(command[5]).is_absolute(),
            "soak backup must specify its installed profile and checkpoint path")
    return command


def backup_readback(command, created):
    path = Path(command[5])
    owned.exact(created, {"session_id", "checkpoint"}, "soak backup creation")
    session = created["session_id"]
    require(uuid.UUID(session).int > 0 and created["checkpoint"] == str(path),
            "soak backup returned another checkpoint")
    return {operation: [command[0], "backup", operation, command[3], command[4], session]
            for operation in ("status", "verify")}


def check_completed_backup(command, created, checkpoint, outputs, profile):
    path = Path(command[5])
    require(profile["resource"]["kind"] == "database"
            and checkpoint["source_incarnation"] == profile["resource"]["incarnation"],
            "soak backup differs from the workload database incarnation")
    run_backup_cleanup.validate_checkpoints(created, checkpoint, outputs["status"], outputs["verify"],
                                            path.parent, tenant=profile["tenant"], checkpoint_name=path.name)


def membership_commands(commands, retain):
    """Execute the same typed request bytes that will be replayed from custody."""
    bound, requests = [], []
    for index, command in enumerate(commands):
        require(len(command) == 5 and command[1] in ("--config", "--profile"),
                "soak membership requires an installed administrative client and one request")
        original_path, request = retain(f"membership-request-{index}", command[4])
        bound.append([*command[:4], str(original_path)])
        requests.append(request)
    return bound, requests


def membership_completed(commands, requests, replies):
    issued = set()
    in_progress = set()
    for command, request, reply in zip(commands, requests, replies, strict=True):
        if command[3] == "manage":
            action = request.get("operation")
            if action == "add_learner" and type(reply.get("caught_up")) is int and (
                    reply["caught_up"] == request["node_id"] > 0):
                return
            if action == "change_membership" and reply.get("changed") is True:
                return
            if action in ("publish_membership", "publish_data_membership") and reply.get("published") is True:
                return
        elif reply.get("kind") == "operation":
            status = reply["status"]
            committed = status["command"]
            if committed["action"]["kind"] not in ("enroll_learner", "replace_voters", "revoke_member"):
                continue
            op = committed["operation_id"]
            if request["kind"] == "start" and request["command"] == committed:
                issued.add(op)
            elif request["kind"] in ("resume", "status") and request["operation_id"] == op:
                if request["kind"] == "resume" and op in in_progress:
                    issued.add(op)
            else:
                continue
            if status["phase"].get("kind") in ("prepared", "dispatched", "draining"):
                in_progress.add(op)
                if request["kind"] == "resume":
                    issued.add(op)
            if op in issued and status["phase"] == {"kind": "completed"}:
                return
    raise ValueError("soak membership maintenance did not complete a membership operation")


def absolute(value, label, installed):
    require(isinstance(value, str) and Path(value).is_absolute() and os.path.normpath(value) == value,
            label + " is not a canonical path")
    if installed:
        require(Path(value).resolve(strict=True) == Path(value), label + " is not a canonical path")
    return value


def plan_command(binaries, kind, step):
    """One plan step as an exact candidate command of the kind's own family."""
    owned.exact(step, {"binary", "arguments"}, "soak maintenance step")
    binary, arguments = step["binary"], step["arguments"]
    require(binary in binaries and isinstance(arguments, list) and arguments
            and all(isinstance(argument, str) for argument in arguments),
            "soak maintenance step is malformed")
    # kasumictl names its client file before the operation.
    words = arguments[2:] if binary == "kasumictl" and arguments[0] in ("--config", "--profile") else arguments
    require(any(binary == family and tuple(words[:len(prefix)]) == prefix
                for family, prefix in MAINTENANCE[kind][1]),
            "soak " + kind + " step is outside its product command family")
    return [binaries[binary], *arguments]


def check_plan(plan, binaries, *, installed=True):
    owned.exact(plan, {"schema", "profile", "collection", "readiness", "maintenance"}, "soak plan")
    require(plan["schema"] == PLAN_SCHEMA, "unsupported soak plan")
    absolute(plan["profile"], "soak client profile", installed)
    require(isinstance(plan["collection"], str) and plan["collection"], "soak collection is absent")
    require(isinstance(plan["readiness"], list) and plan["readiness"]
            and len(set(plan["readiness"])) == len(plan["readiness"]),
            "soak readiness clients are absent or repeated")
    for client in plan["readiness"]:
        absolute(client, "soak readiness client", installed)
    owned.exact(plan["maintenance"], set(MAINTENANCE), "soak maintenance")
    commands = {}
    for kind, steps in plan["maintenance"].items():
        require(isinstance(steps, list) and steps, "soak maintenance kind is empty: " + kind)
        commands[kind] = [plan_command(binaries, kind, step) for step in steps]
    return commands


def cycle_body(attempt_id, cycle):
    digest = hashlib.sha256(f"kasumi-ha-soak:{attempt_id}:{cycle}".encode()).hexdigest()
    return {"cycle": cycle, "sha256": digest}


def cycle_requests(attempt_id, collection, cycle):
    """The two requests of one cycle; request ids are consecutive from zero."""
    document = "soak-" + str(cycle % KEYS)
    body = json.dumps(cycle_body(attempt_id, cycle), sort_keys=True, separators=(",", ":"))
    return [{"id": cycle * 2, "argv": ["put", collection, document, body, "--if", "any"],
             "timeout_ms": REPLY_SECONDS * 500},
            {"id": cycle * 2 + 1, "argv": ["get", collection, document],
             "timeout_ms": REPLY_SECONDS * 500}]


def judge(attempt_id, request, reply):
    """Classify one reply from its raw bytes: success, error or integrity mismatch."""
    try:
        value = acceptance.decode(reply)
    except ValueError:
        return "error"
    return verdict(attempt_id, request, value)


def verdict(attempt_id, request, value):
    document = value.get("document") if isinstance(value, dict) else None
    if (not isinstance(value, dict) or type(value.get("id")) is not int or value["id"] != request["id"]
            or type(value.get("status")) is not int or value["status"] != 0
            or not isinstance(document, dict) or document.get("ok") is not True):
        return "error"
    result = document.get("result")
    if not isinstance(result, dict):
        return "error"
    if request["argv"][0] == "get":
        observed = result.get("document")
        if (not isinstance(observed, dict)
                or not acceptance.strict_equal(observed.get("body"), cycle_body(attempt_id, request["id"] // 2))):
            return "mismatch"
    else:
        receipt = result.get("receipt")
        if not isinstance(receipt, dict) or type(receipt.get("revision")) is not int or receipt["revision"] <= 0:
            return "error"
    return "ok"


def workload_summary(rows, duration, interval):
    """Retain only the fixed heartbeat census while consuming every reply.

    The last write/read pair may finish after the final heartbeat. Such replies
    cannot count toward measured progress, but their verdicts still bind the run.
    """
    beats = []
    counts = {"ok": 0, "error": 0, "mismatch": 0}

    def emit_until(second):
        while len(beats) * interval <= second:
            beats.append({"elapsed_seconds": len(beats) * interval, "successful_operations": counts["ok"],
                          "unexpected_errors": counts["error"], "integrity_mismatches": counts["mismatch"]})

    for row in rows:
        emit_until(min(duration, row["received_elapsed_seconds"]))
        counts[row["verdict"]] += 1
    emit_until(duration)
    return beats, counts["error"] == counts["mismatch"] == 0


def replay_workload(rows, sessions, attempt_id, collection, duration):
    """Match consecutive rows to each original session in dispatch order."""
    rows = iter(rows)
    sequence, previous = 0, 0.0
    for identifier, opened, stopped, replies in sessions:
        require(previous <= opened <= stopped, "overlapping soak workload sessions")
        count = 0
        for line, reply in enumerate(replies):
            row = next(rows, None)
            require(row is not None, "soak session replies are not all accounted for")
            owned.exact(row, {"sequence", "session", "line", "sent_elapsed_seconds",
                              "received_elapsed_seconds", "verdict"}, "soak workload row")
            sent = acceptance.number(row["sent_elapsed_seconds"], "soak request time")
            received = acceptance.number(row["received_elapsed_seconds"], "soak reply time")
            if sequence % 2 == 0:
                require(sent < duration, "new soak cycle started outside the measured interval")
                requests = cycle_requests(attempt_id, collection, sequence // 2)
            require(type(row["sequence"]) is int and row["sequence"] == sequence
                    and row["session"] == identifier and type(row["line"]) is int and row["line"] == line
                    and max(previous, opened) <= sent <= received <= stopped
                    and row["verdict"] == verdict(attempt_id, requests[sequence % 2], reply),
                    "soak workload row differs from its original session reply")
            sequence += 1
            count += 1
            previous = received
            yield row
        require(count > 0 and count % 2 == 0, "soak session lacks complete write/read cycles")
        previous = stopped
    end = object()
    require(next(rows, end) is end, "soak session replies are not all accounted for")


def next_action(now, pending, rotation, duration, interval):
    """A delayed scheduler must not let a later backup overtake a due renewal."""
    renewal_due = rotation <= now < duration - interval
    if pending and pending[0][0] <= now and (not renewal_due or pending[0][0] < rotation):
        return pending.pop(0)[1]
    return RENEWAL if renewal_due else None


class Workload:
    """One writer thread; the main thread owns every process and the schedule."""

    def __init__(self, run, plan, measured_start, duration):
        self.run, self.plan, self.measured_start = run, plan, measured_start
        self.duration = duration
        self.rows = (run.output / "workload.jsonl").open("ab")
        self.lock = threading.Lock()
        self.active = threading.Event()
        self.idle = threading.Event()
        self.idle.set()
        self.stopping = False
        self.error = None
        self.session = self.name = self.log = None
        self.cycle = self.line = self.offset = 0
        self.thread = threading.Thread(target=self.loop, name="soak-workload", daemon=True)
        self.thread.start()

    def elapsed(self):
        return self.run.services.elapsed() - self.measured_start

    def attach(self, name, identifier):
        """Select a freshly spawned session; its reply log starts empty."""
        self.session, self.name = identifier, name
        self.log = self.run.output / "services" / (identifier + ".log")
        self.line = self.offset = 0
        self.active.set()

    def pause(self):
        """Finish the cycle in flight, then hold the writer between cycles."""
        # Pair this with the writer's claim below. An active.wait() that
        # already returned cannot start a cycle after we have observed idle.
        with self.lock:
            self.active.clear()
        require(self.idle.wait(REPLY_SECONDS * 3), "soak workload did not reach a cycle boundary")
        require(self.error is None, "soak workload failed: " + repr(self.error))

    def reply(self):
        until = time.monotonic() + REPLY_SECONDS
        while time.monotonic() < until:
            with self.log.open("rb") as stream:
                stream.seek(self.offset)
                line = stream.readline((1 << 20) + 1)
            require(len(line) <= 1 << 20, "oversized soak session reply")
            if line.endswith(b"\n"):
                self.offset += len(line)
                return line
            time.sleep(.005)
        raise ValueError("soak session did not reply in time")

    def loop(self):
        try:
            while not self.stopping:
                if not self.active.wait(.05):
                    continue
                requests = cycle_requests(self.run.attempt_id, self.plan["collection"], self.cycle)
                with self.lock:
                    if not self.active.is_set():
                        continue
                    sent = self.elapsed()
                    if sent >= self.duration:
                        self.active.clear()
                        continue
                    self.idle.clear()
                for request in requests:
                    self.run.services.send(self.name, (json.dumps(
                        request, sort_keys=True, separators=(",", ":")) + "\n").encode())
                    reply = self.reply()
                    row = {"sequence": request["id"], "session": self.session,
                           "line": self.line, "sent_elapsed_seconds": sent,
                           "received_elapsed_seconds": self.elapsed(),
                           "verdict": judge(self.run.attempt_id, request, reply)}
                    self.line += 1
                    with self.lock:
                        self.rows.write((json.dumps(row, sort_keys=True,
                                                    separators=(",", ":")) + "\n").encode())
                        self.rows.flush()
                    sent = self.elapsed()
                self.cycle += 1
                self.idle.set()
        except BaseException as error:
            self.error = error
            self.active.clear()
            self.idle.set()

    def close(self):
        self.stopping = True
        self.active.clear()
        self.thread.join(REPLY_SECONDS * 3)
        with self.lock:
            self.rows.flush()
            os.fsync(self.rows.fileno())
            self.rows.close()
        require(not self.thread.is_alive(), "soak workload thread did not stop")


def execute(run, parameters, topology_path, plan_path, pause):
    target = run.bind()
    require(target == "aarch64-unknown-linux-gnu" or run.report["qualification"]
            != domain_run.QUALIFYING, "the qualifying HA soak runs on the Linux ARM64 reference")
    binaries = run.binary_paths
    plan_file = run.configuration("soak-plan", plan_path)
    topology_file = run.configuration("ha-topology", topology_path)
    plan = owned.read(plan_file)
    maintenance = check_plan(plan, binaries)
    create = backup_creation(maintenance)

    def retain_request(name, path):
        retained = run.configuration(name, path)
        return retained, owned.read(retained)

    membership = "membership-maintenance"
    maintenance[membership], member_requests = membership_commands(maintenance[membership], retain_request)
    profile = run.configuration("soak-profile", plan["profile"])
    profile_sha256 = hashlib.sha256(profile.read_bytes()).hexdigest()
    admitted = topology.inspect(Path(topology_path).resolve(strict=True), run.environment)
    require(owned.read(topology_file) == owned.read(Path(topology_path)),
            "HA topology plan changed while it was retained")
    for name in ("kasumid", "kasumi-authority"):
        require(admitted["binaries"][name]["path"] == binaries[name]
                and admitted["binaries"][name]["sha256"] == run.report["binaries"][name],
                "HA topology does not install the qualified candidate: " + name)
    for node in admitted["nodes"]:
        run.configuration("node-" + node["id"], node["config"])
    duration, interval = parameters["duration_seconds"], parameters["heartbeat_seconds"]
    services = run.start_services(duration + interval, parameters["startup_seconds"],
                                  parameters["drain_seconds"])
    members = {}
    for node in admitted["nodes"]:
        members[node["id"]] = run.service(node["id"], [node["executable"]["path"], "serve",
                                                       node["config"]], node["executable"])
        run.report["topology"].append({
            "id": node["id"], "role": node["role"], "group": node["group"],
            "certificate_sha256": node["certificate"]["leaf_sha256"],
            "process_id": members[node["id"]]})
    domain_run.durable_json(run.output / "topology-admission.json", admitted)
    details = {"duration_seconds": duration, "heartbeat_seconds": interval, "phases": None,
               "admission": owned.ref(run.output, run.output / "topology-admission.json"),
               "startup_polls": [], "sessions": [], "maintenance": [], "heartbeats": None,
               "workload": None}
    run.report["details"] = details
    run.save()
    control = [binaries["kasumictl"], "--config"]
    for index, client in enumerate(plan["readiness"]):
        # A refused poll is an original candidate execution too: its receipt
        # stays in custody, outside the passing process roster.
        for poll in range(100000):
            services.assert_alive()
            step = f"ready-{index}-{poll:05d}"
            item = owned.run_owned(run.output, step, [*control, client, "ready"],
                                   str(run.source), run.environment, 60)
            if owned.read(owned.check_ref(run.output, item["receipt"]))["exit_code"] == 0:
                run.report["processes"].append({"id": step, "receipt": item["receipt"],
                                                "log": item["stdout"],
                                                "executable": item["executable"]})
                break
            details["startup_polls"].append(item["receipt"])
            run.save()
            time.sleep(pause)
    kasumictl = topology.gate_process.executable_identity(
        [binaries["kasumictl"]], run.source, run.environment)
    session_command = [binaries["kasumictl"], "--profile", plan["profile"], "session"]

    def open_session(workload):
        identifier = run.service("workload", session_command, kasumictl, interactive=True)
        details["sessions"].append(identifier)
        workload.attach("workload", identifier)

    topology.verify_unchanged(admitted, run.environment)
    observe = [binaries["kasumid"], "credential", "observe", plan["profile"]]
    previous_credential = credential_observation(
        owned.read(run.command("credential-baseline", observe, REPLY_SECONDS)), profile_sha256)
    archive_command = archive_observer(maintenance)
    measured_start = services.enter("measured")
    workload = Workload(run, plan, measured_start, duration)
    stopped = []
    try:
        open_session(workload)
        original_archive = owned.read(run.command("archive-baseline", archive_command, REPLY_SECONDS))
        archive_position(original_archive)
        pending = sorted((fraction * duration, kind) for kind, (fraction, _) in MAINTENANCE.items())
        rotation = parameters["session_seconds"]
        events = {}
        while workload.elapsed() < duration:
            services.assert_alive()
            require(workload.error is None, "soak workload failed: " + repr(workload.error))
            kind = next_action(workload.elapsed(), pending, rotation, duration, interval)
            if kind in MAINTENANCE:
                started = workload.elapsed()
                steps = []
                member_replies = []
                for index, command in enumerate(maintenance[kind]):
                    if command == create:
                        checkpoint = Path(create[5])
                        require(not checkpoint.exists()
                                and not checkpoint.with_suffix(".backup-attempt.json").exists(),
                                "soak backup checkpoint or its original journal already exists")
                    steps.append(f"{kind}-{index}")
                    output = run.command(steps[-1], command, COMMAND_SECONDS, scenario=kind)
                    if kind == membership:
                        member_replies.append(owned.read(output))
                    if command == create:
                        created = owned.read(output)
                        saved = run.configuration("soak-checkpoint", create[5])
                        verified = {op: owned.read(run.command("backup-proof-" + op, argv, COMMAND_SECONDS))
                                    for op, argv in backup_readback(create, created).items()}
                        check_completed_backup(create, created, owned.read(saved), verified, owned.read(profile))
                if kind == "archival":
                    result = run.command("archive-progress", archive_command, REPLY_SECONDS)
                    archive_progress(original_archive, owned.read(result))
                if kind == membership:
                    membership_completed(maintenance[kind], member_requests, member_replies)
                events[kind] = {"id": kind, "elapsed_seconds": started,
                                "finished_elapsed_seconds": workload.elapsed(), "steps": steps}
            elif kind == RENEWAL:
                # The installed external issuer rotates the private file.
                # The candidate proves the new bearer in a protected read.
                started = workload.elapsed()
                step = f"{RENEWAL}-{len(details['sessions']):04d}"
                observation = run.command(step, observe, REPLY_SECONDS, scenario=RENEWAL)
                previous_credential = credential_observation(owned.read(observation),
                                                             profile_sha256, previous_credential)
                workload.pause()
                stopped.append(services.end_input("workload"))
                open_session(workload)
                event = events.setdefault(RENEWAL, {"id": RENEWAL, "elapsed_seconds": started,
                                                    "steps": []})
                event["steps"].append(step)
                event["finished_elapsed_seconds"] = workload.elapsed()
                rotation += parameters["session_seconds"]
            else:
                time.sleep(pause)
        workload.pause()
    finally:
        workload.close()
    drain_start = services.enter("drain")
    stopped.append(services.end_input("workload"))
    topology.verify_unchanged(admitted, run.environment)
    for node in reversed(admitted["nodes"]):
        stopped.append(services.stop(node["id"]))
    workload_ref = owned.ref(run.output, run.output / "workload.jsonl")
    beats, successful = workload_summary(acceptance.rows(run.output, workload_ref), duration, interval)
    with (run.output / "heartbeats.jsonl").open("xb") as stream:
        stream.write(b"".join(json.dumps(row).encode() + b"\n" for row in beats))
        stream.flush()
        os.fsync(stream.fileno())
    # A failed run keeps the same raw facts as a passed one.
    details.update(phases={"measured": measured_start, "drain": drain_start},
                   maintenance=[events[kind] for kind in sorted(events)],
                   heartbeats=owned.ref(run.output, run.output / "heartbeats.jsonl"),
                   workload=workload_ref)
    run.save()
    for receipt in stopped:
        domain_run.service_disposition(receipt)
    require(successful
            and all(later["successful_operations"] > earlier["successful_operations"]
                    for earlier, later in zip(beats, beats[1:])),
            "soak workload had errors, mismatches or a stalled heartbeat")
    # Maintenance that finishes after the last measured second proves nothing
    # about the soak; the adapter applies the same bound to the same numbers.
    require(not pending and set(events) == {RENEWAL, *MAINTENANCE}
            and all(0 < event["elapsed_seconds"] <= event["finished_elapsed_seconds"] < duration
                    for event in events.values()),
            "soak ended before every maintenance kind ran inside the measured interval")
    run.passed(details)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--journal", type=Path, required=True)
    parser.add_argument("--attempt-id", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--topology", type=Path, required=True)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--rehearsal-seconds", type=int,
                        help="non-qualifying: measured seconds, a multiple of the heartbeat")
    parser.add_argument("--rehearsal-heartbeat-seconds", type=int, default=1)
    args = parser.parse_args(argv)
    parameters = dict(QUALIFYING)
    pause = 1.0
    if args.rehearsal_seconds is not None:
        beat = args.rehearsal_heartbeat_seconds
        require(1 <= beat <= 60 and 3 * beat <= args.rehearsal_seconds < QUALIFYING["duration_seconds"]
                and args.rehearsal_seconds % beat == 0, "invalid rehearsal interval")
        parameters.update(duration_seconds=args.rehearsal_seconds, heartbeat_seconds=beat,
                          session_seconds=max(beat, args.rehearsal_seconds // 3),
                          startup_seconds=120, drain_seconds=120)
        pause = .02
    qualification = (domain_run.QUALIFYING if parameters == QUALIFYING else domain_run.REHEARSAL)
    with domain_run.Run(KIND, RUNNER, MODULES, args.evidence, args.output, args.journal,
                        args.attempt_id, parameters, qualification) as run:
        execute(run, parameters, args.topology, args.plan, pause)
    label = "qualifying" if qualification == domain_run.QUALIFYING else "NON-QUALIFYING REHEARSAL"
    print("HA soak " + label + " retained: " + str(args.output))
    return 0


def gate_details(root, report_path):
    """The soak gate's details, lifted from a passed run's original report."""
    root = Path(root).resolve(strict=True)
    custody = Path(report_path).resolve(strict=True).parent
    report = owned.read(custody / "report.json")
    logs = {item["id"]: item["log"] for item in report["processes"]}
    lifted = lambda ref: owned.ref(root, owned.check_ref(custody, ref))
    return {"duration_seconds": report["details"]["duration_seconds"],
            "heartbeats": lifted(report["details"]["heartbeats"]),
            "maintenance": [{"id": event["id"], "elapsed_seconds": event["elapsed_seconds"],
                             "log": lifted(logs[event["steps"][0]])}
                            for event in report["details"]["maintenance"]],
            "report": owned.ref(root, custody / "report.json")}


# ---- Acceptance adapter: recompute the soak from retained raw evidence. ----

def verify_domain(root, domain, files, configs, artifacts, candidates):
    facts = domain_run.verify_run(root, domain, files, configs, KIND, RUNNER, MODULES)
    report, custody, receipts = facts["report"], facts["custody"], facts["receipts"]
    require(report["invocation"]["parameters"] == QUALIFYING,
            "soak parameters differ from the qualifying contract")
    details = report["details"]
    owned.exact(details, {"duration_seconds", "heartbeat_seconds", "phases", "admission",
                          "startup_polls", "sessions", "maintenance", "heartbeats", "workload"},
                "soak run details")
    duration, interval = QUALIFYING["duration_seconds"], QUALIFYING["heartbeat_seconds"]
    require(details["duration_seconds"] == duration and details["heartbeat_seconds"] == interval,
            "soak run details differ from its parameters")
    retained = {item["id"]: acceptance.reference(custody, item["file"])
                for item in report["configurations"]}
    admission = acceptance.json_reference(custody, details["admission"])
    nodes = admission["nodes"]
    plan = acceptance.read_json(retained["soak-plan"])
    request_ids = [f"membership-request-{i}" for i in range(len(plan["maintenance"]["membership-maintenance"]))]
    topology.verify_retained_control(nodes, retained)
    require(len(nodes) == 9 and set(retained) == {
                "soak-plan", "soak-profile", "soak-checkpoint", "ha-topology",
                *("node-" + node["id"] for node in nodes), *request_ids}
            and admission["plan_sha256"] == acceptance.sha256(retained["ha-topology"])
            and acceptance.read_json(retained["ha-topology"])["nodes"] == [
                {key: node[key] for key in ("id", "role", "group", "config")} for node in nodes],
            "soak run retained another topology or configuration roster")
    phases = details["phases"]
    owned.exact(phases, {"measured", "drain"}, "soak phases")
    measured = acceptance.number(phases["drain"], "drain start") - \
        acceptance.number(phases["measured"], "measured start")
    require(measured >= duration, "measured soak interval is shorter than the contract")
    # Nine daemons: one original execution each, alive across the whole
    # measured interval and stopped on request during the drain phase.
    names = [original["record"]["name"] for original in receipts.values() if original["service"]]
    paths, members = {}, []
    for node, member in zip(nodes, report["topology"]):
        original = receipts.get(member["process_id"])
        binary = "kasumi-authority" if node["role"] == "authority" else "kasumid"
        require(original is not None and original["disposition"] == "clean-stop"
                and names.count(node["id"]) == 1,
                "soak daemon was faulted, restarted or not stopped cleanly: " + node["id"])
        record = original["record"]
        require(record["name"] == node["id"]
                and record["command"] == [record["executable"]["path"], "serve", node["config"]]
                and record["executable"] == node["executable"]
                and record["executable"]["sha256"] == domain["binaries"][binary]
                and acceptance.sha256(retained["node-" + node["id"]]) == node["config_sha256"]
                and record["started_elapsed_seconds"] <= phases["measured"]
                and record["stop"]["elapsed_seconds"] >= phases["drain"]
                and record["phases"].get("measured") == phases["measured"]
                and record["phases"].get("drain") == phases["drain"],
                "soak daemon did not serve its installed configuration for the measured interval: "
                + node["id"])
        paths[binary] = record["executable"]["path"]
        members.append({"id": node["id"], "role": node["role"], "group": node["group"],
                        "certificate_sha256": node["certificate"]["leaf_sha256"],
                        "process_id": member["process_id"]})
    require(report["topology"] == members and domain["topology"] == members,
            "soak topology differs from the nine original daemons")
    # Sessions: candidate kasumictl, each ended by closing its input.
    logs = {item["id"]: item["log"] for item in report["processes"]}
    replies = {}
    for identifier in details["sessions"]:
        original = receipts.get(identifier)
        require(original is not None and identifier not in replies
                and original["disposition"] == "input-closed"
                and original["record"]["executable"]["sha256"] == domain["binaries"]["kasumictl"]
                and original["record"]["command"] == [original["record"]["executable"]["path"],
                                                      "--profile", plan["profile"], "session"],
                "soak workload session is not an original candidate kasumictl session")
        paths["kasumictl"] = original["record"]["executable"]["path"]
        record = original["record"]
        opened = acceptance.number(record["started_elapsed_seconds"], "session start") - phases["measured"]
        stopped = acceptance.number(record["stop"]["elapsed_seconds"], "session stop") - phases["measured"]
        replies[identifier] = (opened, min(stopped, measured), acceptance.rows(custody, logs[identifier]))
    require(len(replies) >= 2 and names.count("workload") == len(replies),
            "soak workload never rotated its session or ran an unlisted one")
    sessions = ((identifier, *session) for identifier, session in replies.items())
    rows = replay_workload(acceptance.rows(custody, details["workload"]), sessions,
                           report["attempt_id"], plan["collection"], duration)
    beats, successful = workload_summary(rows, duration, interval)
    require(successful, "soak workload had errors or integrity mismatches")
    observed_beats = acceptance.rows(custody, details["heartbeats"])
    require(all(acceptance.strict_equal(actual, expected) for actual, expected in
                zip_longest(observed_beats, beats, fillvalue=object())),
            "soak heartbeats differ from the recomputed raw workload")
    # Maintenance: the plan's exact candidate commands, inside the interval.
    commands = check_plan(plan, paths, installed=False)

    def original_request(name, _path):
        reference = next(item["file"] for item in report["configurations"] if item["id"] == name)
        return Path(report["custody_root"]) / reference["path"], owned.read(retained[name])

    membership = "membership-maintenance"
    commands[membership], member_requests = membership_commands(commands[membership], original_request)
    archive_command = archive_observer(commands)
    for step in ("archive-baseline", "archive-progress"):
        require(receipts[step]["exit_code"] == 0
                and receipts[step]["record"]["command"] == archive_command
                and receipts[step]["record"]["executable"]["sha256"] == domain["binaries"]["kasumid"],
                "soak archival observation differs from the planned audit stream")
    archive_progress(acceptance.json_reference(custody, logs["archive-baseline"]),
                     acceptance.json_reference(custody, logs["archive-progress"]))
    observe = [paths["kasumid"], "credential", "observe", plan["profile"]]
    baseline = receipts["credential-baseline"]
    require(baseline["exit_code"] == 0 and baseline["record"]["command"] == observe
            and baseline["record"]["executable"]["sha256"] == domain["binaries"]["kasumid"],
            "soak credential baseline differs from the candidate observation")
    profile_sha256 = acceptance.sha256(retained["soak-profile"])
    previous_credential = credential_observation(
        acceptance.json_reference(custody, logs["credential-baseline"]), profile_sha256)
    require([event["id"] for event in details["maintenance"]] == sorted([RENEWAL, *commands]),
            "soak maintenance roster differs")
    events = []
    for event in details["maintenance"]:
        owned.exact(event, {"id", "elapsed_seconds", "finished_elapsed_seconds", "steps"},
                    "soak maintenance event")
        kind = event["id"]
        observed = [row["step"] for row in facts["scenarios"][kind]]
        expected = commands[kind] if kind != RENEWAL else [observe] * len(observed)
        require(0 < event["elapsed_seconds"] <= event["finished_elapsed_seconds"] < duration
                and event["steps"] == observed and len(observed) == len(expected)
                and all(receipts[step]["record"]["command"] == command
                        and receipts[step]["exit_code"] == 0
                        and receipts[step]["record"]["executable"]["sha256"]
                        == domain["binaries"][Path(command[0]).name]
                        for step, command in zip(observed, expected)),
                "soak maintenance did not run its planned candidate commands in the interval: "
                + kind)
        if kind == RENEWAL:
            # The renewed sessions have their own process-owner timestamps.
            # Each must have opened during the reported renewal interval.
            for identifier in details["sessions"][1:]:
                opened = receipts[identifier]["record"]["started_elapsed_seconds"] - phases["measured"]
                require(event["elapsed_seconds"] <= opened <= event["finished_elapsed_seconds"],
                        "soak renewal interval omits a rotated session")
            for step in observed:
                previous_credential = credential_observation(
                    acceptance.json_reference(custody, logs[step]), profile_sha256,
                    previous_credential)
        if kind == "backup":
            create = backup_creation(commands)
            created = acceptance.json_reference(custody, logs[observed[expected.index(create)]])
            verified = {}
            for op, argv in backup_readback(create, created).items():
                step = "backup-proof-" + op
                require(receipts[step]["record"]["command"] == argv and receipts[step]["exit_code"] == 0
                        and receipts[step]["record"]["executable"]["sha256"] == domain["binaries"]["kasumid"],
                        "soak backup readback differs from the original session")
                verified[op] = acceptance.json_reference(custody, logs[step])
            check_completed_backup(create, created, owned.read(retained["soak-checkpoint"]), verified,
                                   owned.read(retained["soak-profile"]))
        if kind == membership:
            membership_completed(expected, member_requests,
                                 [acceptance.json_reference(custody, logs[step]) for step in observed])
        first = next(item for item in domain["processes"] if item["id"] == observed[0])
        events.append({"id": kind, "elapsed_seconds": event["elapsed_seconds"],
                       "log": first["log"]})
    require(len(facts["scenarios"][RENEWAL]) == len(replies) - 1,
            "a soak session rotated without a credential renewal")
    heartbeats = acceptance.reference(custody, details["heartbeats"])
    require(domain["details"] == {
                "duration_seconds": duration, "maintenance": events,
                "heartbeats": owned.ref(Path(root).resolve(strict=True), heartbeats),
                "report": domain["details"]["report"]},
            "soak gate details differ from the original run")
    return facts["evidence"]


if __name__ == "__main__":
    raise SystemExit(main())
