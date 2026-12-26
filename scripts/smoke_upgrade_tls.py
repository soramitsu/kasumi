#!/usr/bin/env python3
"""Exercise a stopped ECDSA to ML-DSA standalone upgrade on disposable loopback state.

Run with --old-bin-dir pointing to the old ECDSA kasumid and kasumictl,
and --bin-dir pointing to the migration kasumid. With --upstream-bin-dir,
all upgraded starts use the separate, unmodified kasumid and kasumictl pair.
Otherwise --bin-dir supplies those binaries as well. This utility creates
its own private fixture and cannot target an existing installation.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import uuid

import dev_standalone as dev
from smoke_dev_standalone import SmokeFailure, free_base_port, require, stopped


def files(root):
    for path in sorted(root.rglob("*")):
        require(not path.is_symlink() and (path.is_file() or path.is_dir()),
                "unexpected fixture file type")
        yield path, path.relative_to(root)


def fingerprint(root):
    result = {}
    for path, name in files(root):
        if path.is_file():
            with path.open("rb") as source:
                result[name] = hashlib.file_digest(source, "sha256").digest()
    return result


def enrolled_files(installation):
    locks = list(installation.rglob("installation.lock"))
    require(len(locks) == 1, "missing or duplicate enrolled installation lock")
    data = locks[0].parent
    marker = data / "installation.json"
    initialization = data / "initialization.json"
    entries = (installation, data, locks[0], marker, initialization)
    return [(record.st_dev, record.st_ino) for record in (path.stat() for path in entries)]


def restore_fixture(installation, before):
    """Only this private test fixture. Preserve enrolled inodes during rollback."""
    extra = installation.parent / "after-upgrade"
    extra.mkdir(mode=0o700)
    for path, name in list(files(installation)):
        if path.exists() and not (before / name).exists():
            destination = extra / name
            destination.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            path.rename(destination)
    for path, name in files(before):
        to = installation / name
        if path.is_dir():
            to.mkdir(mode=0o700, exist_ok=True)
            continue
        # Do not replace the original installation lock, disk roots or database.
        with path.open("rb") as source, to.open("wb") as target:
            shutil.copyfileobj(source, target, 4 << 20)
            target.flush()
            os.fsync(target.fileno())
        shutil.copystat(path, to)
    require(fingerprint(installation) == fingerprint(before), "rollback bytes differ")


def exercise(old, migration, new, root, checks, legacy):
    directory = root / "database"
    installation = directory / "installation"
    config = installation / "kasumi.json"
    profiles = installation / "profiles"
    application = profiles / "default.json"
    control = profiles / "control.json"
    collection_name = "pending"
    collection = root / "collection.json"
    dev.private_write(collection, {
        "name": collection_name, "write_mode": "mutable", "retention_class": "operational",
        "schema": {"type": "object", "required": ["status"],
                   "properties": {"status": {"type": "string"}}},
        "indexes": [],
    })
    env = dev.children(directory)

    def call(binary, *args):
        process = dev.run([binary / "kasumid", *args], env=env)
        if process.returncode != 0:
            dev.private_write(root / "command-failure.json", {
                "operation": f"{args[0]} {args[1]}", "status": process.returncode,
                "stderr": process.stderr.decode(errors="replace")[-4000:],
            })
            raise SmokeFailure(f"{args[0]} {args[1]} failed")
        return json.loads(process.stdout)

    def data(binary, profile, *command):
        status, document = dev.data(binary, profile, *command, env=env)
        require(status == 0 and document and document.get("ok"), f"{command[0]} failed")
        return document["result"]

    def register(binary, name, source_profile):
        source = dev.read_json(source_profile)
        request = root / f"{name}-request.json"
        family = str(uuid.uuid4())
        dev.private_write(request, {
            "family_id": family, "tenant": source["tenant"], "principal": source["principal"],
            "resource": source["resource"], "scopes": ["read", "write"],
            "lifetime_seconds": 3600,
        })
        target = profiles / f"{name}.json"
        issued = call(binary, "credential", "create", control, request, target,
                      source["identity"]["certificate"], source["identity"]["private_key"])
        require(issued["family_id"] == family, "issued another family")
        require(call(binary, "credential", "renew", target)["family_id"] == family,
                "renewed another family")
        data(binary, target, "collections")
        return target

    @contextlib.contextmanager
    def running(binary):
        dev.resume(SimpleNamespace(directory=str(directory), bin_dir=str(binary), allow_sleep=True))
        try:
            until = time.monotonic() + 120
            while time.monotonic() < until:
                status, value = dev.data(binary, application, "collections", env=env)
                if status == 0 and value and value.get("ok"):
                    yield
                    return
                time.sleep(0.25)
            raise SmokeFailure("authenticated read timed out")
        finally:
            stopped(directory, remove=False)

    def refuse_old_clients(service, journal, rebound):
        # The same old reader worked immediately before conversion. Test it
        # against a ready stock server with the now-current profile.
        data(new, service, "collections")
        status, result = dev.data(old, service, "collections", env=env)
        require(status > 0 and not (result and result.get("ok")),
                "old reader unexpectedly accepted the upgraded listener")
        checks.append("old_reader_refused")
        # Never retain the child's stderr. Either the old watcher refuses
        # immediately or it explicitly defers renewal with the same identity.
        # A quiet timeout or a process killed by a signal is not evidence.
        pending = journal.read_bytes()
        with tempfile.TemporaryFile(dir=root) as log:
            watch = subprocess.Popen(
                [old / "kasumid", "credential", "watch", service],
                env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=log,
            )
            deferred = False
            try:
                end = time.monotonic() + 30
                while watch.poll() is None and time.monotonic() < end:
                    if b"credential renewal unavailable" in os.pread(log.fileno(), 65536, 0):
                        deferred = True
                        break
                    time.sleep(.1)
                require(deferred or (watch.poll() is not None and watch.returncode > 0),
                        "old watcher did not refuse or explicitly defer renewal")
            finally:
                if watch.poll() is None:
                    watch.send_signal(signal.SIGINT)
                try:
                    watch.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    watch.kill()
                    watch.wait()
                    raise SmokeFailure("old watcher failed to stop")
        require(journal.exists() and journal.read_bytes() == pending
                and service.with_suffix(".token").read_bytes() == rebound,
                "old watcher changed the pending renewal or the token")
        checks.append("old_watcher_deferred" if deferred else "old_watcher_refused")

    def stage_shared_clients():
        # Only this script's private empty fixture. Simulate the old profile
        # layout using families issued by the original server. No ledger, key
        # or bearer bytes are manufactured here.
        original = dev.read_json(application)
        admin = dev.read_json(profiles / "operator.json")
        initial = dev.read_json(control)
        legacy_config = dev.read_json(config)
        legacy_config["auth"]["require_certificate_binding"] = False
        staged_config = root / "fixture-config.json"
        dev.private_write(staged_config, legacy_config)
        staged_config.replace(config)
        staging = root / "legacy-profiles"
        staging.mkdir(mode=0o700)
        roles = {"control": (initial, ["read", "write", "admin", "audit"]),
                 "default": (admin, ["read", "write", "admin", "audit"]),
                 "admin": (admin, ["admin"]),
                 "service": (original, ["read", "write"])}
        with running(old):
            for name, (profile, scopes) in roles.items():
                request = root / f"{name}-legacy-request.json"
                dev.private_write(request, {
                    "family_id": str(uuid.uuid4()), "tenant": profile["tenant"],
                    "principal": profile["principal"], "resource": profile["resource"],
                    "scopes": scopes, "lifetime_seconds": 3600,
                })
                call(old, "credential", "create", control, request, staging / f"{name}.json")
        archived = root / "initial-profiles"
        archived.mkdir(mode=0o700)
        for path in sorted(profiles.iterdir()):
            if path.suffix in (".json", ".token") or path.name.startswith(("operator-client", "control-client")):
                path.rename(archived / path.name)
        for name in roles:
            profile = dev.read_json(staging / f"{name}.json")
            profile["identity"] = original["identity"]
            token = profiles / f"{name}.token"
            (staging / token.name).rename(token)
            profile["bearer_file"] = str(token)
            dev.private_write(profiles / f"{name}.json", profile)
        dev.update_state(directory, {"operator_profile": None, "mcp_profile": None})
        require(not (profiles / "operator.json").exists(), "legacy operator profile present")
        checks.append("legacy_unbound_shared_identity")

    def identity(profile):
        return {k: v for k, v in dev.read_json(profile).items()
                if k not in {"identity", "native_certificate_pin", "administrative_members"}}

    write = ("put", collection_name, "invoice", json.dumps({"status": "pending"}),
             "--if", "absent", "--key", "tls-upgrade-pending")
    dev.start(SimpleNamespace(directory=str(directory), bin_dir=str(old), collection=[str(collection)],
                              base_port=free_base_port(), ready_timeout=120, allow_sleep=True))
    try:
        refused = dev.run([migration / "kasumid", "maintenance", "upgrade-tls", config], env=env)
        require(refused.returncode != 0, "upgrade accepted a running installation")
        checks.append("active_installation_refused")
    finally:
        stopped(directory, remove=False)
    if legacy:
        stage_shared_clients()
    with running(old):
        service = profiles / "service.json" if legacy else register(old, "service", application)
        first = data(old, service, *write)
        require(first["receipt"]["revision"] > 0, "old write has no committed revision")
        # Simulate a lost reply after durable issuance. The exact renewal ID
        # stays pending until the upgraded client consumes its journal.
        journal = service.with_suffix(".renewal.json")
        renewal = {"family_id": dev.read_json(service)["family_id"], "renewal_id": str(uuid.uuid4())}
        dev.private_write(journal, renewal)
        previous_issuance = call(old, "credential", "renew", service)
        dev.private_write(journal, renewal)
        checks.append("old_create_renew_write")
    identities = {path: identity(path) for path in profiles.glob("*.json")
                  if not path.name.endswith(".renewal.json")}
    original_bearer = service.with_suffix(".token").read_bytes()
    enrolled = enrolled_files(installation)
    before = root / "snapshot"
    shutil.copytree(installation, before)
    require(fingerprint(installation) == fingerprint(before), "snapshot bytes differ")
    for replay in (False, True):
        report = call(migration, "maintenance", "upgrade-tls", config)
        require(call(migration, "maintenance", "upgrade-tls", config) == report, "retry changed result")
        require(set(report["client_identities"]) == {"client", "control-client", "operator-client"},
                "wrong TLS role inventory")
        for path, original in identities.items():
            require(identity(path) == original, "changed credential identity")
            profile = dev.read_json(path)
            require(profile["native_certificate_pin"] == report["native_certificate_pin"]
                    and profile["administrative_members"]["1"]["certificate_pins"]
                    == [report["admin_certificate_pin"]], "stale listener pins")
        if legacy:
            require(not dev.read_json(config)["auth"].get("require_certificate_binding", False)
                    and not (profiles / "operator.json").exists(), "legacy binding policy changed")
            for filename, role in [("default", "operator-client"), ("admin", "operator-client"),
                                   ("control", "control-client"), ("service", "client")]:
                require(dev.read_json(profiles / f"{filename}.json")["identity"]
                        == report["client_identities"][role], "incorrect legacy client role")
        rebound = service.with_suffix(".token").read_bytes()
        require((original_bearer == rebound) == legacy, "unexpected bearer replacement")
        require(dev.read_json(journal) == renewal, "pending renewal journal changed")
        checks.append("retried_upgrade" if replay else "initial_upgrade")
        with running(new):
            refuse_old_clients(service, journal, rebound)
            require(call(new, "credential", "renew", service) == previous_issuance
                    and service.with_suffix(".token").read_bytes() == rebound
                    and not journal.exists(), "stock renewal replay did not reuse the issuance")
            checks.append("pending_renewal_replayed")
            require(data(new, service, *write) == first, "new binary lost the committed receipt")
            require(data(new, service, "get", collection_name, "invoice")["document"]["body"]
                    == {"status": "pending"}, "pending record differs")
            if replay:
                register(new, "post-upgrade", service)
                checks.append("new_create_renew")
            checks.append("new_read_and_receipt_replay")
        if replay:
            break
        restore_fixture(installation, before)
        require(enrolled_files(installation) == enrolled, "enrolled physical identity changed")
        with running(old):
            require(data(old, service, *write) == first, "rollback lost the committed receipt")
            require(data(old, service, "get", collection_name, "invoice")["document"]["body"]
                    == {"status": "pending"}, "rollback lost the pending record")
            require(dev.read_json(journal) == renewal, "rollback lost the original renewal")
            checks.append("rollback_original_inodes_and_old_authenticated_replay")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--old-bin-dir", type=Path, required=True)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--upstream-bin-dir", type=Path,
                        help="use this server and client after each stopped migration")
    args = parser.parse_args()
    os.umask(0o077)
    root = Path(tempfile.mkdtemp(prefix="kasumi-standalone-tls-")).resolve()
    checks = []
    old = args.old_bin_dir.resolve()
    migration = args.bin_dir.resolve()
    new = (args.upstream_bin_dir or args.bin_dir).resolve()
    digests = {}
    try:
        for role, binary in [("old_server", old / "kasumid"), ("old_client", old / "kasumictl"),
                             ("migration", migration / "kasumid"), ("new_server", new / "kasumid"),
                             ("new_client", new / "kasumictl")]:
            require(os.access(binary, os.X_OK), f"missing executable for {role}")
            with binary.open("rb") as source:
                digests[role] = hashlib.file_digest(source, "sha256").hexdigest()
        if args.upstream_bin_dir:
            require(digests["migration"] != digests["new_server"],
                    "upstream and migration server executables are identical")
            checks.append("distinct_migration_and_serving_binaries")
        for layout in ("split", "legacy"):
            directory = root / layout
            directory.mkdir(mode=0o700)
            checks.append(layout)
            exercise(old, migration, new, directory, checks, legacy=layout == "legacy")
        shutil.rmtree(root)
    except BaseException as error:
        # No raw CLI output, profiles or credentials go into this report.
        dev.private_write(root / "failure.json", {"error": str(error), "checks": checks})
        print(json.dumps({"status": "failed", "checks": checks,
                          "error": str(error) if isinstance(error, SmokeFailure) else type(error).__name__,
                          "private_diagnostics": str(root)}))
        return 1
    print(json.dumps({"status": "ok", "checks": checks, "sha256": digests}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
