#!/usr/bin/env python3
"""Verify complete first-release evidence, independently of candidate packaging.

Read-only: never creates passing evidence, drops failures, runs workloads, or
repairs a manifest. See docs/release-acceptance-manifest.md for the trust boundary
and the domain runner work that remains necessary to produce these receipts.
"""
from __future__ import annotations

import argparse
import contextvars
import datetime as dt
import hashlib
from importlib.machinery import BuiltinImporter, FrozenImporter, PathFinder
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import tempfile

_LOCAL_HELPERS = ("assembly_inputs", "attempt_index", "gate_process",
                  "package_release", "release_gate")
_CLEAN_SOURCE_EXECUTION = False


def check_clean_source_execution(scripts, *, flags, cache_prefix, environment,
                                 loaded, importers):
    """Reject every local bytecode route before importing acceptance helpers.

    This is the production CLI bootstrap. Unit tests can import this module to
    test validators, but an imported call cannot certify a final release.
    """
    if not (flags.isolated and flags.no_site and flags.dont_write_bytecode):
        raise ValueError("final acceptance requires Python -I -S -B")
    if cache_prefix is not None or "PYTHONPYCACHEPREFIX" in environment:
        raise ValueError("final acceptance forbids a redirected Python bytecode cache")
    if set(_LOCAL_HELPERS) & set(loaded):
        raise ValueError("local acceptance helper was imported before the cache check")
    if any(importer not in (BuiltinImporter, FrozenImporter, PathFinder)
           for importer in importers):
        raise ValueError("final acceptance has an untrusted Python importer")
    scripts = Path(scripts)
    for name in _LOCAL_HELPERS:
        source = scripts / (name + ".py")
        if source.is_symlink() or not source.is_file():
            raise ValueError("local acceptance helper source is absent or aliased: " + name)
    if (scripts / "__pycache__").exists() or (scripts / "__pycache__").is_symlink():
        raise ValueError("local Python bytecode cache is present")
    if any(path.suffix in {".pyc", ".pyo"} for path in scripts.rglob("*")):
        raise ValueError("local Python bytecode cache is present")


if __name__ == "__main__":
    _scripts = Path(__file__).resolve(strict=True).parent
    check_clean_source_execution(_scripts, flags=sys.flags,
                                 cache_prefix=sys.pycache_prefix,
                                 environment=os.environ, loaded=sys.modules,
                                 importers=sys.meta_path)
    sys.path.insert(0, str(_scripts))
    # Frozen domain adapters import this name. Keep their observed inputs in
    # the same verification context as the command that performs the final seal.
    sys.modules["verify_release_acceptance"] = sys.modules[__name__]
    _CLEAN_SOURCE_EXECUTION = True

import assembly_inputs
import attempt_index
import gate_process
import package_release as package
import release_gate
from release_gate import (FORBIDDEN_FIXTURE_FEATURES, TOOLCHAIN,
                          compiler_artifact_messages, compiler_executable_identity,
                          functional_gates, record_compiled_package, sha256)

SCHEMA = "kasumi-release-acceptance-v1"
SERVICE_SCHEMA = "kasumi-process-ha-owned-v2"
# Domains whose scenarios need the nine-process topology, and domains that may
# use it. Every other domain must not claim one.
TOPOLOGY_REQUIRED = frozenset({"ha-faults", "recovery", "capacity-ha", "ha-soak",
                               "audit-retention", "observability", "concurrency"})
TOPOLOGY_PERMITTED = frozenset({"backup-cleanup", "key-retention", "providers"})
OBSERVATIONS = contextvars.ContextVar("release_acceptance_observations", default=None)
PLATFORMS = tuple(sorted(package.TARGETS))
LINUX = tuple(target for target in PLATFORMS if "linux" in target)
REFERENCE = "aarch64-unknown-linux-gnu"
MIN_CORPUS = 3 << 30
SOAK_SECONDS = 86400
HEARTBEAT_SECONDS = 60
MAX_JSON_BYTES = 16 << 20
BACKUP_SESSION_FLOOR = 100_001
PERMANENT_HISTORY_LIMITS = {
    "commands": 4_096, "receipts": 100_000, "incarnations": 100_000, "lifecycle": 10_000,
}
MODES = ("raw", "local", "replicated", "text", "network")
TENANTS = (1, 100, 1000)
BASE_WORKLOADS = {
    "embedded_authorized_owned_point_get", "embedded_authorized_shared_point_get",
    "durable_single_document_write", "read_heavy_90_read_10_write",
    "balanced_50_read_50_write", "structured_indexed_equality",
}
NETWORK_WORKLOADS = {"authenticated_point_get", "durable_single_document_write",
                     "read_heavy_90_read_10_write", "balanced_50_read_50_write",
                     "authenticated_query_complete_pages"}
# An installed case loads its corpus under the client contract for an uncertain
# write: look up the receipt, then resend the identical batch under the same
# identity within bounds the plan declares before the run. Release evidence must
# declare bounds inside these ceilings. A recovered batch counts once toward the
# corpus; its first attempt still counts as a missed acknowledgement.
LOAD_LIMITS = {"attempts": (2, 8), "budget_milliseconds": (20_000, 900_000),
               "initial_backoff_milliseconds": (10, 60_000), "maximum_backoff_milliseconds": (10, 60_000),
               # About 1% of the roughly 4,000 batches of each million-document case.
               "maximum_affected_batches": (0, 40)}
LOAD_BATCH_DOCUMENTS = 256
LOAD_FIRST_ATTEMPT = "acknowledged on first attempt"
LOAD_FOUND_BEFORE_RESEND = "receipt found before resend"
LOAD_CONFIRMED_AFTER_RESEND = "commit confirmed after resend"
LOAD_DEADLINE_MISS = "write deadline exceeded"
LOAD_RECORD_FIELDS = {"sequence", "tenant", "first", "documents", "canonical_bytes", "idempotency_key",
                      "request_digest", "scope", "started_ns", "elapsed_ns", "steps", "resolution", "failure",
                      "revision", "receipt", "effects", "effects_elapsed_ns"}
LOAD_SUMMARY_FIELDS = {"bounds", "batches", "documents", "canonical_bytes", "first_attempt_deadline_misses",
                       "first_attempt_deadline_miss_rate", "affected_batches", "receipt_found_before_resend",
                       "commit_confirmed_after_resend", "resends", "lookups", "unresolved", "first_attempt_ns",
                       "end_to_end_ns", "wall_ns", "documents_per_second"}
ERROR_CODES = {"INVALID_ARGUMENT", "UNAUTHORIZED", "FORBIDDEN", "NOT_FOUND", "ALREADY_EXISTS", "CONFLICT",
               "SCHEMA_VIOLATION", "QUOTA_EXCEEDED", "RESOURCE_EXHAUSTED", "INDEX_REQUIRED", "CURSOR_EXPIRED",
               "UNAVAILABLE", "UNKNOWN_OUTCOME", "CORRUPTION", "SEALED", "AUDIT_UNAVAILABLE"}
UNCERTAIN_CODES = {"UNKNOWN_OUTCOME", "UNAVAILABLE"}
CAPACITY_OPERATIONS = {"snapshot", "compaction", "restart", "filesystem-backup",
                       "filesystem-restore", "s3-backup", "s3-restore", "retained-read-pressure"}
RECOVERY_PHASES = {"preparation", "materialization", "initialization", "source-fencing",
                   "activation", "confirmation", "route-publication"}
DELETION_PHASES = {"permanent-stop", "issuer-drain", "gate-closure", "worker-drain",
                   "storage-drain", "exact-deletion", "parent-sync", "durable-evidence"}
SCENARIOS = {
    "correctness": {"allocation-boundaries", "publication-boundaries", "transaction-rollback",
                    "owner-failure", "interrupted-repair", "interrupted-close",
                    "interrupted-compaction", "generation-publication", "pinned-reader-reclamation",
                    "cancellation", "child-panic", "response-revocation", "cleanup-sync-failure"},
    "installed": {"offline-initialize", "native-mtls", "mcp", "one-hour-jwt", "renewal",
                  "revocation", "wrapping-rotation", "signer-rotation", "certificate-rotation",
                  "invalid-tls-replacement", "restart", "backup", "restore",
                  "operator-key-backup", "exclusive-stopped-admin-recovery", "oauth-discovery"},
    "providers": {"real-openbao", "real-minio", "credential-refresh", "provider-restart"},
    "ha-faults": {"leader-loss", "partition", "lease-length-outage", "fresh-admission",
                  "learner-catchup", "voter-replacement-under-load", "endpoint-trust-rotation"},
    "recovery": {f"{phase}-{fault}" for phase in RECOVERY_PHASES | DELETION_PHASES
                 for fault in ("crash", "cancellation")} | {
                     "absent-source-quorum", "independent-source-target-authorization",
                     "single-activation-winner", "forward-after-activation", "physical-bindings",
                     "unrelated-file-isolation"},
    "audit-retention": {"hot-budget-crossing", "verified-contiguous-archives", "archive-outage",
                        "replica-dependency-before-prune", "replacement-dependencies",
                        "permanent-identity-lifetime-ceiling"},
    "backup-cleanup": {"completion-uncertainty", "abort-resolution", "repeated-namespace-cleanup",
                       "late-upload", "completed-backup-isolation", "archive-isolation",
                       "permanent-tombstones"},
    "key-retention": {"exact-historical-resolution", "recovery-provider-bindings", "paged-coverage",
                      "incomplete-dependency-rejection", "race-safe-retirement"},
    "observability": {"protected-health", "protected-readiness", "protected-metrics",
                      "structured-logs", "physical-capacity", "archive-backlog", "backup-outcomes",
                      "authority-health", "membership-maintenance", "recovery-phases",
                      "membership-epoch-coverage", "more-than-128-groups"},
    "concurrency": {"reads-writes", "backup-writes", "snapshot-writes", "membership-writes"},
    "ha-soak": {"credential-renewal", "archival", "backup", "membership-maintenance"},
    "package-smoke": {"fresh-install", "initialize", "native", "mcp", "restart", "clean-stop"},
    "oci-smoke": {"load-image", "fresh-install", "native", "mcp", "restart", "clean-stop"},
    "systemd-smoke": {"install-units", "start-data", "start-authority", "restart", "clean-stop"},
    "repeatable-assembly": {"assembly-a", "assembly-b"},
    "dependency-review": {"patch-upstream-tests", "memory-safety-regressions", "advisory-dispositions"},
    "capacity-standalone": CAPACITY_OPERATIONS,
    "capacity-ha": CAPACITY_OPERATIONS | {"follower-replacement"},
    "benchmark-matrix": {f"{mode}-{tenants}" for mode in MODES for tenants in TENANTS},
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def exact(value, fields, label):
    require(isinstance(value, dict) and set(value) == set(fields), label + " fields differ from contract")


def uint(value, label, minimum=0):
    require(type(value) is int and minimum <= value <= (1 << 64) - 1, label + " is not a bounded integer")
    return value


def number(value, label, minimum=0):
    require(type(value) in (int, float) and math.isfinite(value) and value >= minimum,
            label + " is not a finite number in range")
    return value


def checksum(value):
    require(isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value), "invalid SHA256")
    return value


def canonical_hash(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"),
                                     allow_nan=False).encode()).hexdigest()


def unique(items, field, label):
    require(isinstance(items, list), label + " must be a list")
    result = {}
    for item in items:
        require(isinstance(item, dict) and isinstance(item.get(field), str), label + " identifier missing")
        key = item[field]
        require(key and key not in result, label + " duplicate/empty identifier: " + key)
        result[key] = item
    return result


def object_pairs(pairs):
    value = {}
    for key, item in pairs:
        require(key not in value, "duplicate JSON key: " + key)
        value[key] = item
    return value


def decode(value):
    return json.loads(value, object_pairs_hook=object_pairs,
                      parse_constant=lambda value: (_ for _ in ()).throw(ValueError("nonfinite JSON: " + value)))


def read_json(path):
    with path.open("rb") as stream:
        data = stream.read(MAX_JSON_BYTES + 1)
    require(len(data) <= MAX_JSON_BYTES, "JSON exceeds work limit")
    observations = OBSERVATIONS.get()
    if observations is not None:
        observed = observations.get(str(path.absolute()))
        if observed is not None:
            require(hashlib.sha256(data).hexdigest() == observed[2]["sha256"]
                    and len(data) == observed[2]["bytes"], "JSON changed between verification and parsing")
    return decode(data)


def relative_path(value):
    require(isinstance(value, str) and value and "\\" not in value, "invalid relative path")
    path = PurePosixPath(value)
    require(not path.is_absolute() and ".." not in path.parts and path.as_posix() == value
            and value != ".", "unsafe or noncanonical file reference")
    return value


def reference(root, ref):
    exact(ref, {"path", "sha256", "bytes"}, "file reference")
    path = package.verify_file(root, relative_path(ref["path"]), checksum(ref["sha256"]))
    require(path.stat().st_size == uint(ref["bytes"], "file length"), "file length changed")
    observations = OBSERVATIONS.get()
    if observations is not None:
        key = str(path.absolute())
        previous = observations.get(key)
        # A domain runner and the bundle reference the same file from different roots.
        require(previous is None or (previous[2]["sha256"], previous[2]["bytes"]) ==
                (ref["sha256"], ref["bytes"]), "input identity changed during verification")
        if previous is None or len(ref["path"]) > len(previous[2]["path"]):
            observations[key] = (root, path, dict(ref))
    return path


def json_reference(root, ref):
    return read_json(reference(root, ref))


def rows(root, ref):
    with reference(root, ref).open("rb") as stream:
        while line := stream.readline((1 << 20) + 1):
            require(len(line) <= 1 << 20 and line.endswith(b"\n"), "oversized/truncated JSONL row")
            yield decode(line)


def check_lifetime_counts(root, records):
    counts = unique(records, "id", "permanent record lifetime counts")
    require(set(counts) == PERMANENT_HISTORY_LIMITS.keys() | {"sessions"},
            "permanent history lifetime coverage is incomplete")
    for category, historical in PERMANENT_HISTORY_LIMITS.items():
        entry = counts[category]
        exact(entry, {"id", "former_limit", "observed", "log"}, "lifetime crossing")
        require(uint(entry["former_limit"], "former ceiling") == historical and
                uint(entry["observed"], "observed records") > historical,
                category + " did not cross its historical ceiling")
        reference(root, entry["log"])
    sessions = counts["sessions"]
    exact(sessions, {"id", "acceptance_floor", "observed", "log"}, "permanent backup sessions")
    require(uint(sessions["acceptance_floor"], "backup session floor") == BACKUP_SESSION_FLOOR and
            uint(sessions["observed"], "distinct backup sessions") >= BACKUP_SESSION_FLOOR,
            "distinct backup sessions did not meet the adopted floor")
    reference(root, sessions["log"])


def required_gates():
    result = {(kind, REFERENCE) for kind in SCENARIOS
              if kind not in {"installed", "package-smoke", "oci-smoke", "systemd-smoke", "repeatable-assembly"}}
    result |= {(kind, target) for target in PLATFORMS
               for kind in ("installed", "package-smoke", "repeatable-assembly")}
    result |= {(kind, target) for target in LINUX for kind in ("oci-smoke", "systemd-smoke")}
    return {kind + ":" + target for kind, target in result}


def required_artifacts():
    result = {"source", "checksums", "license", "notice", "contribution", "security", "installation",
              "maintenance", "recovery", "operating-limits", "systemd-data", "systemd-authority"}
    result |= {kind + ":" + target for target in PLATFORMS
               for kind in ("package", "dependency-sbom", "third-party-notices")}
    result |= {kind + ":" + target for target in LINUX for kind in ("oci", "image-sbom")}
    return result


SOURCE_DELIVERABLES = {
    "license": "LICENSE",
    "notice": "NOTICE",
    "contribution": "CONTRIBUTING.md",
    "security": "SECURITY.md",
    "installation": "docs/standalone.md",
    "maintenance": "docs/operations.md",
    "recovery": "docs/administration.md",
    "systemd-data": "release/systemd/kasumid.service",
    "systemd-authority": "release/systemd/kasumi-authority.service",
}


def check_source_deliverables(source_files, artifacts):
    """Bind separately delivered release files to present frozen source bytes."""
    for artifact_id, source_name in SOURCE_DELIVERABLES.items():
        source = source_files.get(source_name)
        require(source is not None, "frozen source omits required deliverable: " + source_name)
        delivered = artifacts[artifact_id]["file"]
        require(delivered["sha256"] == source["sha256"]
                and delivered["bytes"] == source["bytes"],
                "delivered file differs from frozen source: " + artifact_id)


def timestamp(value):
    require(isinstance(value, str), "timestamp is missing")
    parsed = dt.datetime.fromisoformat(value)
    require(parsed.tzinfo is not None and parsed.utcoffset() == dt.timedelta(), "timestamp must use UTC")
    return parsed


def check_samples(root, measurement, minimum=1):
    exact(measurement, {"name", "requested_operations", "attempted_operations", "successful_operations",
                        "failed_operations", "unattempted_operations", "samples"}, "measurement")
    count = uint(measurement["requested_operations"], "requested operations", minimum)
    require(measurement["attempted_operations"] == count and measurement["successful_operations"] == count
            and type(measurement["attempted_operations"]) is int
            and type(measurement["successful_operations"]) is int
            and measurement["failed_operations"] == 0 and type(measurement["failed_operations"]) is int
            and measurement["unattempted_operations"] == 0 and type(measurement["unattempted_operations"]) is int,
            "failed, unattempted or missing workload samples")
    seen = 0
    for row in rows(root, measurement["samples"]):
        exact(row, {"sequence", "elapsed_ns", "status"}, "sample")
        require(type(row["sequence"]) is int and row["sequence"] == seen and row["status"] == "passed",
                "sample gap, duplicate, or failure")
        uint(row["elapsed_ns"], "sample duration", 1)
        seen += 1
        require(seen <= count, "extra workload samples")
    require(seen == count, "shortened workload sample stream")


def strict_equal(left, right):
    """JSON equality that also distinguishes 0, 0.0, False and None."""
    if type(left) is not type(right):
        return False
    if isinstance(left, dict):
        return left.keys() == right.keys() and all(strict_equal(left[key], right[key]) for key in left)
    if isinstance(left, list):
        return len(left) == len(right) and all(strict_equal(a, b) for a, b in zip(left, right))
    return left == right


def canonical_json(value):
    """Sorted-key compact JSON, as kasumi_types::CanonicalJsonValue encodes literal bodies."""
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()


def corpus_body(ordinal, tenants):
    """kasumi_bench::raw::document_body(ordinal, 0, tenants): one 1,024-byte corpus document."""
    local = ordinal // tenants
    token = local % 1000
    body = {"ordinal": ordinal, "version": 0, "padding": "",
            "text": f"searchable document token{token:04d} feature{token:04d} "
                    f"{'図書館' if local % 1000 == 0 else '動物'} revision0 "}
    body["padding"] = "x" * max(0, 1024 - len(canonical_json(body)))
    return body


def corpus_batch_digest(key, ordinals, tenants):
    """MutationBatch::digest of one corpus load batch, rebuilt from its identity."""
    digest = hashlib.sha256(b'{"idempotency_key":' + json.dumps(key).encode() + b',"operations":[')
    for n, ordinal in enumerate(ordinals):
        digest.update((b"," if n else b"") + b'{"op":"put","collection":"docs","id":'
                      + json.dumps(str(ordinal)).encode() + b',"body":'
                      + canonical_json(corpus_body(ordinal, tenants)) + b',"expected":"absent"}')
    digest.update(b"]}")
    return digest.hexdigest()


def load_bounds(bounds):
    exact(bounds, set(LOAD_LIMITS), "declared corpus load bounds")
    for key, (low, high) in LOAD_LIMITS.items():
        require(type(bounds[key]) is int and low <= bounds[key] <= high,
                "corpus load bound outside release limits: " + key)
    require(bounds["initial_backoff_milliseconds"] <= bounds["maximum_backoff_milliseconds"]
            < bounds["budget_milliseconds"], "corpus load backoff does not fit its budget")
    return bounds


def load_steps(steps, label, bounds):
    """Check one batch's recorded resolution protocol; return its sends, lookups and end.

    Each backoff must have slept at least its declared delay: the initial delay,
    doubled after every backoff and capped at the declared maximum.
    """
    require(isinstance(steps, list) and steps, "corpus load batch has no recorded attempt")
    sends = lookups = finish = backoffs = 0
    expect, acknowledged = "send", False
    for n, step in enumerate(steps):
        exact(step, {"action", "offset_ns", "elapsed_ns", "outcome", "code", "message"}, "corpus load attempt")
        start = uint(step["offset_ns"], "corpus load attempt offset")
        require(start >= finish, "corpus load attempts overlap or are unordered")
        finish = start + uint(step["elapsed_ns"], "corpus load attempt duration")
        action, outcome, last = step["action"], step["outcome"], n == len(steps) - 1
        require(action == expect, "corpus load steps do not follow the resolution protocol")
        if outcome in ("uncertain", "refused"):
            require(step["code"] in ERROR_CODES and (step["code"] in UNCERTAIN_CODES) == (outcome == "uncertain")
                    and isinstance(step["message"], str), "corpus load attempt lacks its typed error")
        else:
            require(step["code"] is None and step["message"] is None, "settled corpus load attempt carries an error")
        if action == "send":
            sends += 1
            allowed = (("committed",) if last else ("uncertain",)) if n == 0 else \
                (() if last else ("committed", "uncertain", "refused"))
            require(outcome in allowed, "corpus load send outcome breaks the resolution protocol")
            acknowledged = outcome == "committed"
            expect = "lookup"
        elif action == "lookup":
            lookups += 1
            allowed = ("found",) if last else (
                ("uncertain", "refused") if acknowledged else ("absent", "uncertain", "refused"))
            require(outcome in allowed, "corpus load lookup outcome breaks the resolution protocol")
            expect = "backoff"
        else:
            require(outcome == "slept" and not last, "corpus load backoff breaks the resolution protocol")
            delay = min(bounds["initial_backoff_milliseconds"] << backoffs, bounds["maximum_backoff_milliseconds"])
            require(step["elapsed_ns"] >= delay * 1_000_000, "corpus load backoff is shorter than its declared delay")
            backoffs += 1
            expect = "lookup" if acknowledged else "send"
    first = steps[0]["outcome"] == "committed"
    require((label == LOAD_FIRST_ATTEMPT) == first
            and (label == LOAD_FOUND_BEFORE_RESEND) == (not first and sends == 1)
            and (label == LOAD_CONFIRMED_AFTER_RESEND) == (sends > 1),
            "corpus load label claims more than its attempts show")
    return sends, lookups, finish


def check_load(root, records, bounds, tenants, documents):
    """Recompute one installed case's corpus and recovery cost from its ordered batch records.

    Returns the summary, the tenants in load order, each tenant's receipt scope and
    the idempotency-key prefix, for the adapter to bind to its plan and attempt.
    """
    load_bounds(bounds)
    budget = bounds["budget_milliseconds"] * 1_000_000
    order, scopes, cursor, revisions = [], {}, {}, {}
    prefix, end, sequence = None, 0, 0
    counts = dict.fromkeys(("documents", "canonical_bytes", "misses", "affected", "found", "confirmed",
                            "resends", "lookups"), 0)
    first, total = [], []
    for row in rows(root, records):
        exact(row, LOAD_RECORD_FIELDS, "corpus load record")
        require(type(row["sequence"]) is int and row["sequence"] == sequence,
                "corpus load record gap, duplicate or reordering")
        tenant = row["tenant"]
        if not order or order[-1] != tenant:
            require(isinstance(tenant, str) and tenant and len(order) < tenants
                    and (not order or (order[-1] < tenant and cursor[order[-1]] >= documents)),
                    "tenant loads are not complete, contiguous and in sorted order")
            scope = row["scope"]
            exact(scope, {"tenant", "incarnation", "principal"}, "corpus load receipt scope")
            require(scope["tenant"] == tenant and all(isinstance(scope[k], str) and scope[k]
                                                      for k in ("incarnation", "principal")),
                    "corpus load receipt scope is incomplete")
            cursor[tenant], revisions[tenant], scopes[tenant] = len(order), 0, scope
            order.append(tenant)
        require(strict_equal(row["scope"], scopes[tenant]), "corpus load receipt scope changed within a tenant")
        key, suffix = row["idempotency_key"], "-load-" + str(sequence)
        require(isinstance(key, str) and key.endswith(suffix) and len(key) > len(suffix)
                and (prefix is None or key == prefix + suffix),
                "corpus load idempotency key is not the attempt's sequence key")
        prefix = key[:-len(suffix)]
        ordinal = cursor[tenant]
        count = min(LOAD_BATCH_DOCUMENTS, len(range(ordinal, documents, tenants)))
        require(count > 0 and type(row["first"]) is int and row["first"] == ordinal
                and type(row["documents"]) is int and row["documents"] == count
                and type(row["canonical_bytes"]) is int and row["canonical_bytes"] == count * 1024,
                "corpus load ordinal gap, duplicate or batch size differs")
        ordinals = range(ordinal, ordinal + count * tenants, tenants)
        cursor[tenant] = ordinal + count * tenants
        checksum(row["request_digest"])
        label = row["resolution"]
        require(row["failure"] is None and label in (LOAD_FIRST_ATTEMPT, LOAD_FOUND_BEFORE_RESEND,
                                                     LOAD_CONFIRMED_AFTER_RESEND),
                "unresolved, rejected or mismatched corpus load batch")
        sends, lookups, finish = load_steps(row["steps"], label, bounds)
        require(sends <= bounds["attempts"], "corpus load batch exceeded its declared attempt limit")
        require(type(row["elapsed_ns"]) is int and row["elapsed_ns"] == finish <= budget,
                "corpus load batch exceeded its declared budget")
        revision = uint(row["revision"], "corpus load revision", 1)
        require(revision > revisions[tenant], "corpus load revisions do not advance")
        revisions[tenant] = revision
        step = row["steps"][0]
        if label == LOAD_FIRST_ATTEMPT:
            require(row["receipt"] is None and row["effects"] is None and type(row["effects_elapsed_ns"]) is int
                    and row["effects_elapsed_ns"] == 0, "first-attempt batch carries dispute evidence")
        else:
            # A disputed batch settles only by its own retained receipt, rebuilt
            # here from the batch identity, and by durable per-target state.
            receipt = row["receipt"]
            exact(receipt, {"scope", "request_digest", "revision", "versions"}, "disputed batch receipt")
            require(strict_equal(receipt["scope"], row["scope"])
                    and receipt["request_digest"] == row["request_digest"] == corpus_batch_digest(key, ordinals, tenants)
                    and type(receipt["revision"]) is int and receipt["revision"] == revision
                    and strict_equal(receipt["versions"], {f"/docs/{o}": revision for o in ordinals}),
                    "disputed batch receipt differs from its scope, digest, revision or targets")
            effects = row["effects"]
            require(isinstance(effects, list) and len(effects) == count, "disputed batch lacks one effect per target")
            for effect, target in zip(effects, ordinals):
                exact(effect, {"id", "version", "body_sha256"}, "disputed batch effect")
                require(effect["id"] == str(target) and type(effect["version"]) is int and effect["version"] == revision
                        and effect["body_sha256"] == hashlib.sha256(canonical_json(corpus_body(target, tenants))).hexdigest(),
                        "durable document state does not show one effect per target")
            uint(row["effects_elapsed_ns"], "disputed batch effect evidence duration")
            counts["affected"] += 1
            counts["found" if label == LOAD_FOUND_BEFORE_RESEND else "confirmed"] += 1
            counts["misses"] += step["code"] == "UNKNOWN_OUTCOME" and step["message"].startswith(LOAD_DEADLINE_MISS)
        started = uint(row["started_ns"], "corpus load batch start")
        require(started >= end, "corpus load batches overlap")
        end = started + row["elapsed_ns"] + row["effects_elapsed_ns"]
        counts["documents"] += count
        counts["canonical_bytes"] += row["canonical_bytes"]
        counts["resends"] += sends - 1
        counts["lookups"] += lookups
        first.append(step["elapsed_ns"])
        total.append(row["elapsed_ns"])
        sequence += 1
    require(len(order) == tenants and all(cursor[t] >= documents for t in order) and end > 0
            and counts["documents"] == documents and counts["canonical_bytes"] == documents * 1024,
            "corpus load does not cover every tenant-strided ordinal exactly once")
    require(counts["affected"] <= bounds["maximum_affected_batches"],
            "uncertain first attempts exceed the declared bound")

    def spread(values):
        values = sorted(values)
        return {"p50": values[(len(values) * 50 + 99) // 100 - 1],
                "p99": values[(len(values) * 99 + 99) // 100 - 1], "max": values[-1]}

    summary = {"bounds": bounds, "batches": sequence, "documents": counts["documents"],
               "canonical_bytes": counts["canonical_bytes"],
               "first_attempt_deadline_misses": counts["misses"],
               "first_attempt_deadline_miss_rate": counts["misses"] / sequence,
               "affected_batches": counts["affected"], "receipt_found_before_resend": counts["found"],
               "commit_confirmed_after_resend": counts["confirmed"], "resends": counts["resends"],
               "lookups": counts["lookups"], "unresolved": 0, "first_attempt_ns": spread(first),
               "end_to_end_ns": spread(total), "wall_ns": end,
               "documents_per_second": counts["documents"] * 1e9 / end}
    return summary, order, scopes, prefix


def check_load_summary(root, load, tenants, documents):
    """The reported corpus load and recovery cost must equal its recomputation."""
    exact(load, LOAD_SUMMARY_FIELDS | {"records"}, "installed corpus load")
    summary = check_load(root, load["records"], load["bounds"], tenants, documents)[0]
    require(strict_equal({key: value for key, value in load.items() if key != "records"}, summary),
            "corpus load summary differs from its ordered records")
    return summary


def check_benchmarks(root, details):
    exact(details, {"cases"}, "benchmark details")
    cases = unique(details["cases"], "id", "benchmark cases")
    require(set(cases) == SCENARIOS["benchmark-matrix"], "all fifteen benchmark cases are required")
    for name, case in cases.items():
        mode, tenants = name.rsplit("-", 1)
        exact(case, {"id", "mode", "tenants", "documents", "provider", "workloads"}
              | (set() if mode == "raw" else {"load"}), "benchmark case")
        require(case["mode"] == mode and case["tenants"] == int(tenants)
                and type(case["tenants"]) is int and case["documents"] == 1_000_000
                and type(case["documents"]) is int, "benchmark case is shortened or mislabeled")
        require(case["provider"] == ("none" if mode == "raw" else "production"),
                "fixture providers cannot qualify production benchmarks")
        if mode != "raw":
            check_load_summary(root, case["load"], case["tenants"], case["documents"])
        workloads = unique(case["workloads"], "name", "benchmark workloads")
        expected = {"raw_hashmap_borrowed_lookup"} if mode == "raw" else BASE_WORKLOADS
        if mode == "text":
            expected = BASE_WORKLOADS | {"text_english_Phrase_complete_pages", "text_english_Prefix_complete_pages",
                                         "text_english_Fuzzy_complete_pages", "text_japanese_Terms_complete_pages"}
        if mode == "network":
            expected = {protocol + ":" + work for protocol in ("grpc", "mcp") for work in NETWORK_WORKLOADS}
        require(set(workloads) == expected, "benchmark workload set is incomplete")
        for measurement in workloads.values():
            check_samples(root, measurement, minimum=1000)


def check_integrity(root, operation, measurement):
    measured_start, measured_end = measurement
    plan = measured_start["corpus"]
    documents, expected_bytes = plan["documents"], measured_end["input_bytes"]
    ref = operation["integrity"]
    events = iter(rows(root, operation["verification"]))
    start = next(events, None)
    exact(start, {"event", "format", "mode", "configuration_sha256", "corpus",
                  "expected_canonical_bytes", "endpoint", "credential_binding_claims",
                  "credential_binding_scope", "executable_sha256", "os", "architecture",
                  "generator", "scope"}, "installed verification start")
    checksum(start["configuration_sha256"])
    installed = start["corpus"]
    exact(installed, set(plan), "installed corpus plan")
    batch_size = uint(installed["batch_documents"], "installed batch size", 1)
    require(batch_size <= 256 and (plan["document_bytes"] + 2048) * batch_size <= 4 << 20,
            "installed corpus exceeds driver batch bounds")
    # Request grouping changes the integrity rows, while the measured framed
    # body stream depends only on the generator inputs and document order.
    require(start["event"] == "started" and start["mode"] == "verify"
            and type(start["format"]) is int and start["format"] == 1
            and all(type(installed[k]) is type(value) and installed[k] == value
                    for k, value in plan.items() if k != "batch_documents")
            and uint(start["expected_canonical_bytes"], "installed planned bytes", 1) == expected_bytes
            and all(start[k] == measured_start[k] for k in ("os", "architecture", "executable_sha256")),
            "installed verification did not use the measured plan, host platform and driver")
    count = size = 0
    for row in rows(root, ref):
        exact(row, {"first", "documents", "canonical_bytes", "expected_sha256", "observed_sha256"}, "integrity batch")
        require(type(row["first"]) is int and row["first"] == count, "integrity gap or duplicate batch")
        batch = uint(row["documents"], "integrity documents", 1)
        require(batch == min(batch_size, documents - count)
                and row["canonical_bytes"] == batch * plan["document_bytes"],
                "integrity batch differs from the original corpus plan")
        count += batch
        size += uint(row["canonical_bytes"], "integrity bytes", 1)
        require(checksum(row["expected_sha256"]) == row["observed_sha256"], "integrity mismatch")
        require(count <= documents and size <= expected_bytes, "integrity exceeds corpus")
        progress = next(events, None)
        exact(progress, {"event", "documents", "canonical_bytes"}, "installed verification progress")
        require(progress["event"] == "verified_prefix"
                and uint(progress["documents"], "verified prefix", 1) == count
                and uint(progress["canonical_bytes"], "verified bytes", 1) == size,
                "installed verification progress differs from the original integrity rows")
    require(count == documents and size == expected_bytes, "integrity verification is not exhaustive")
    passed = next(events, None)
    exact(passed, {"event", "documents", "canonical_bytes", "expected_sha256", "observed_sha256",
                   "integrity_sha256"}, "installed verification result")
    require(passed["event"] == "passed" and uint(passed["documents"], "verified documents", 1) == count
            and uint(passed["canonical_bytes"], "verified bytes", 1) == size
            and passed["expected_sha256"] == passed["observed_sha256"] == measured_end["expected_sha256"]
            and passed["integrity_sha256"] == ref["sha256"] and next(events, None) is None,
            "installed verification differs from the full measured digest or original integrity file")


def replay_capacity_measurement(root, corpus):
    compression = corpus["compression"]
    events = iter(rows(root, compression["log"]))
    start, end = next(events, None), next(events, None)
    require(next(events, None) is None, "unexpected extra compression event")
    exact(start, {"event", "format", "mode", "configuration_sha256", "executable_sha256",
                  "architecture", "os", "corpus", "expected_canonical_bytes", "algorithm"}, "compression start")
    exact(end, {"event", "documents", "algorithm", "input_bytes", "output_bytes", "canonical_sha256",
                "gzip_sha256", "expected_sha256", "seconds"}, "compression result")
    require(start["event"] == "started" and uint(start["format"], "compression journal format") == 1
            and start["mode"] == "measure" and end["event"] == "measured"
            and start["algorithm"] == end["algorithm"] == compression["algorithm"],
            "compression journal did not complete the configured measurement")
    for value in (start["configuration_sha256"], start["executable_sha256"],
                  end["canonical_sha256"], end["gzip_sha256"], end["expected_sha256"]):
        checksum(value)
    number(end["seconds"], "compression duration")
    plan = start["corpus"]
    exact(plan, {"run_id", "collection", "seed_sha256", "documents", "document_bytes", "batch_documents"},
          "compression corpus plan")
    require(isinstance(plan["run_id"], str)
            and re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", plan["run_id"])
            and plan["run_id"] != "00000000-0000-0000-0000-000000000000"
            and isinstance(plan["collection"], str) and plan["collection"], "missing measured corpus identity")
    document_bytes = uint(plan["document_bytes"], "measured document bytes", 128)
    batch = uint(plan["batch_documents"], "measured batch size", 1)
    require(document_bytes <= 1 << 20 and batch <= 256 and (document_bytes + 2048) * batch <= 4 << 20,
            "measured corpus exceeds driver batch bounds")
    require(uint(plan["documents"], "planned documents", 1) == corpus["documents"]
            and uint(end["documents"], "measured documents", 1) == corpus["documents"]
            and plan["seed_sha256"] == corpus["seed_sha256"]
            and document_bytes * corpus["documents"] == corpus["canonical_bytes"]
            and uint(start["expected_canonical_bytes"], "planned bytes") == corpus["canonical_bytes"]
            and uint(end["input_bytes"], "measured input") == compression["input_bytes"]
            and uint(end["output_bytes"], "measured output") == compression["output_bytes"],
            "compression report differs from the measured corpus")
    return start, end


def check_capacity(root, details, kind):
    exact(details, {"corpus", "operations"}, "capacity details")
    corpus = details["corpus"]
    exact(corpus, {"documents", "canonical_bytes", "seed_sha256", "compression"}, "capacity corpus")
    documents = uint(corpus["documents"], "corpus documents", 1)
    size = uint(corpus["canonical_bytes"], "corpus bytes", MIN_CORPUS + 1)
    checksum(corpus["seed_sha256"])
    compression = corpus["compression"]
    exact(compression, {"algorithm", "input_bytes", "output_bytes", "log"}, "compression measurement")
    require(compression["algorithm"] == "gzip-9" and compression["input_bytes"] == size,
            "compression must measure the full exact corpus with gzip-9")
    compressed = uint(compression["output_bytes"], "compressed bytes", 1)
    require(compressed * 4 >= size * 3, "corpus is too compressible (minimum ratio 0.75)")
    measurement = replay_capacity_measurement(root, corpus)
    operations = unique(details["operations"], "id", "capacity operations")
    require(set(operations) == SCENARIOS[kind], "capacity operation coverage is incomplete")
    for operation in operations.values():
        exact(operation, {"id", "integrity", "verification", "resources", "limits", "read_retention_budget_bytes"}, "capacity operation")
        check_integrity(root, operation, measurement)
        limits = operation["limits"]
        exact(limits, {"rss_bytes", "allocated_disk_bytes", "maintenance_workspace_bytes"}, "resource limits")
        for key, value in limits.items():
            uint(value, key, 1)
        require(limits["maintenance_workspace_bytes"] <= size // 4, "maintenance workspace is not bounded below corpus size")
        retention = uint(operation["read_retention_budget_bytes"], "read retention budget", 1)
        require(retention <= size // 4, "retained-read budget must be substantially smaller than corpus")
        live_samples = 0
        previous = -1
        for sample in rows(root, operation["resources"]):
            exact(sample, {"elapsed_seconds", *limits}, "resource sample")
            observed = number(sample["elapsed_seconds"], "resource sample time")
            require(observed > previous, "resource samples are unordered")
            previous = observed
            for key, ceiling in limits.items():
                require(uint(sample[key], key) <= ceiling, "measured resource exceeds admitted limit")
            if sample["rss_bytes"] > 0:
                live_samples += 1
        require(live_samples >= 2, "resource peaks require multiple live RSS samples")


def check_soak(root, details, elapsed):
    exact(details, {"duration_seconds", "heartbeats", "maintenance", "report"}, "soak details")
    reference(root, details["report"])
    duration = number(details["duration_seconds"], "soak duration", SOAK_SECONDS)
    require(elapsed >= duration, "soak duration exceeds observed wall time")
    previous = None
    operations = 0
    count = 0
    for row in rows(root, details["heartbeats"]):
        exact(row, {"elapsed_seconds", "successful_operations", "unexpected_errors", "integrity_mismatches"}, "soak heartbeat")
        current = number(row["elapsed_seconds"], "heartbeat time")
        require((previous is None and current == 0) or
                (previous is not None and 0 < current - previous <= HEARTBEAT_SECONDS),
                "soak heartbeat gap")
        require(row["unexpected_errors"] == 0 and type(row["unexpected_errors"]) is int
                and row["integrity_mismatches"] == 0 and type(row["integrity_mismatches"]) is int,
                "soak has unexpected errors or integrity mismatches")
        now_operations = uint(row["successful_operations"], "soak operations")
        require(previous is None or now_operations > operations, "soak workload stopped between heartbeats")
        operations, previous, count = now_operations, current, count + 1
    require(count >= SOAK_SECONDS // HEARTBEAT_SECONDS + 1 and previous == duration,
            "shortened or incomplete soak observations")
    maintenance = unique(details["maintenance"], "id", "soak maintenance")
    require(set(maintenance) == SCENARIOS["ha-soak"], "soak maintenance coverage missing")
    for event in maintenance.values():
        exact(event, {"id", "elapsed_seconds", "log"}, "soak maintenance event")
        require(0 < number(event["elapsed_seconds"], "maintenance time") < duration,
                "maintenance did not occur during soak")
        reference(root, event["log"])


def check_host(root, host, target, started, finished):
    exact(host, {"id", "physical_machine", "execution_machine", "emulated", "reservation", "preflight", "attestation"}, "native host")
    machine = "x86_64" if target.startswith("x86_64") else "aarch64"
    require(isinstance(host["id"], str) and host["id"] and host["physical_machine"] == machine
            and host["execution_machine"] == machine and host["emulated"] is False,
            "native host architecture is missing or emulated")
    preflight = json_reference(root, host["preflight"])
    native_os, native_machine = preflight.get("os"), preflight.get("machine")
    require(isinstance(native_os, str) and isinstance(native_machine, str),
            "native host preflight platform differs from claimed target")
    native_target = {("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
                     ("Linux", "aarch64"): "aarch64-unknown-linux-gnu",
                     ("Darwin", "arm64"): "aarch64-apple-darwin"}.get((native_os, native_machine))
    require(native_target == target,
            "native host preflight platform differs from claimed target")
    # Schema 3 checks every platform for translation; an unknown is a failure.
    require(preflight.get("schema") == 3 and preflight.get("requested_target") == target
            and preflight.get("errors") == [] and preflight.get("translated") is False,
            "native host preflight failed")
    require(uint(preflight.get("effective_memory_bytes"), "host memory") >= 15 << 30,
            "insufficient native functional memory")
    reference(root, host["attestation"])
    reservation = host["reservation"]
    exact(reservation, {"id", "starts_at", "ends_at", "cpu_count", "memory_bytes", "disk_bytes"}, "host reservation")
    require(reservation["id"] and timestamp(reservation["starts_at"]) <= started
            and timestamp(reservation["ends_at"]) >= finished, "reservation does not cover execution")
    uint(reservation["cpu_count"], "reserved CPUs", 1)
    uint(reservation["memory_bytes"], "reserved memory", 15 << 30)
    uint(reservation["disk_bytes"], "reserved disk", 64 << 30)


def domain_expected_exits(kind):
    if kind == "key-retention":
        import run_key_retention
        return run_key_retention.REFUSALS
    if kind == "installed":
        import run_installed
        return run_installed.EXPECTED_REFUSALS
    return {}


def check_processes(root, processes, elapsed, passed=True, expected_exits=None):
    processes = unique(processes, "id", "owned processes")
    require(processes, "missing process custody")
    longest = 0
    for process in processes.values():
        exact(process, {"id", "receipt", "log", "executable"}, "owned process")
        reference(root, process["log"])
        reference(root, process["executable"])
        record = json_reference(root, process["receipt"])
        executable = record.get("executable")
        exact(executable, {"path", "sha256"}, "executed process identity")
        require(isinstance(executable["path"], str) and Path(executable["path"]).is_absolute()
                and checksum(executable["sha256"]) == process["executable"]["sha256"],
                "actual executable is not bound to retained executable bytes")
        command = record.get("command")
        require(isinstance(command, list) and command and all(isinstance(arg, str) for arg in command)
                and command[0] == executable["path"], "process command differs from executed identity")
        if record.get("schema") == SERVICE_SCHEMA:
            longest = max(longest, check_service(record, elapsed, passed))
            continue
        require(record.get("status") in ("passed", "failed") and record.get("outputs_stable") is True,
                "process is not terminal with stable output")
        cleanup = record.get("cleanup")
        group = record.get("process_group")
        require(type(group) is int and group > 0 and isinstance(cleanup, dict)
                and type(cleanup.get("group")) is int and cleanup["group"] == group
                and cleanup.get("drained") is True
                and cleanup.get("after") == [] and cleanup.get("errors") == []
                and type(cleanup.get("process_returncode")) is int
                and type(record.get("process_exit_code")) is int
                and record.get("process_exit_code") == cleanup["process_returncode"],
                "process ownership has not drained")
        if passed:
            gate = {"command": command, "process": process["receipt"]["path"],
                    "process_sha256": process["receipt"]["sha256"], "process_cleanup": cleanup,
                    "timeout_seconds": record.get("timeout_seconds"), "timed_out": record.get("timed_out"),
                    "received_signals": record.get("received_signals"), "process_error": record.get("error")}
            number(record.get("timeout_seconds"), "original process deadline", 1)
            package.verify_process_receipt(root, gate, record["timeout_seconds"],
                                           (expected_exits or {}).get(process["id"], 0))
        duration = number(record.get("duration_seconds"), "process elapsed time")
        require(duration <= elapsed + 1, "process duration exceeds attempt wall time")
        longest = max(longest, duration)
    return longest


def check_service(record, elapsed, passed):
    """An owned daemon ends by its controller's recorded stop or injected fault.

    A command must exit zero undisturbed. A daemon cannot: it is stopped on
    request, or killed as the fault a scenario injects. Its receipt names that
    single cause, and anything else, including forced cleanup, is a failure.
    """
    import domain_run

    if passed:
        domain_run.service_disposition(record)
    else:
        cleanup = record.get("cleanup")
        group = record.get("process_group")
        require(record.get("status") in ("drained", "failed") and isinstance(cleanup, dict)
                and type(group) is int and group > 0 and cleanup.get("group") == group
                and cleanup.get("drained") is True and cleanup.get("after") == []
                and cleanup.get("errors") == []
                and cleanup.get("process_returncode") == record.get("process_exit_code"),
                "process ownership has not drained")
    duration = number(record.get("duration_seconds"), "process elapsed time")
    require(duration <= elapsed + 1, "process duration exceeds attempt wall time")
    return duration


def check_topology(topology, processes, binaries, policy):
    nodes = unique(topology, "id", "HA members")
    require(policy in ("required", "permitted", "forbidden"), "unknown HA topology policy")
    if policy == "forbidden" or (policy == "permitted" and not nodes):
        require(not nodes, "unexpected HA topology for this gate")
        return
    require(len(nodes) == 9, "HA acceptance requires three separate three-member groups")
    owned = unique(processes, "id", "HA processes")
    roles = {role: [] for role in ("data", "control", "authority")}
    groups, certificates, process_ids = set(), set(), set()
    for node in nodes.values():
        exact(node, {"id", "role", "group", "certificate_sha256", "process_id"}, "HA member")
        require(node["role"] in roles and isinstance(node["group"], str) and node["group"], "invalid HA group")
        process_id = node["process_id"]
        require(process_id in owned and process_id not in process_ids, "HA members must be separate owned processes")
        process_ids.add(process_id)
        certificate = checksum(node["certificate_sha256"])
        require(certificate not in certificates, "HA TLS identities are not distinct")
        certificates.add(certificate)
        binary = "kasumi-authority" if node["role"] == "authority" else "kasumid"
        require(owned[process_id]["executable"]["sha256"] == binaries[binary], "HA member did not execute candidate bytes")
        roles[node["role"]].append(node["group"])
    for members in roles.values():
        require(len(members) == 3 and len(set(members)) == 1 and members[0] not in groups,
                "data, Control and authority groups must each contain exactly three members")
        groups.add(members[0])


def archive_inventory(path, strip_root=True):
    """Stream hashes without extracting executable archives or trusting links."""
    result = {}
    all_names = set()
    prefix = None
    with tarfile.open(path, "r:*") as archive:
        for member in archive:
            name = relative_path(member.name.rstrip("/") if member.isdir() else member.name)
            require(name not in all_names, "duplicate archive member")
            all_names.add(name)
            parts = PurePosixPath(name).parts
            prefix = prefix or parts[0]
            require((not strip_root or parts[0] == prefix) and (member.isdir() or member.isfile()), "unsafe archive member")
            if member.isdir():
                continue
            require(not strip_root or len(parts) > 1, "archive lacks single root directory")
            with archive.extractfile(member) as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            result["/".join(parts[1:] if strip_root else parts)] = {
                "sha256": digest, "bytes": member.size, "executable": bool(member.mode & 0o111)}
    require(result, "empty archive")
    return result


def verify_executing_tools(files):
    """Bind every imported local acceptance helper to the frozen source bytes.

    A clean repository passed as --repository does not establish that Python
    imported helpers from that repository. In particular, attempt_index owns
    the retained failure census and assembly_inputs influences package review.
    """
    scripts = Path(__file__).resolve(strict=True).parent
    modules = {"verify_release_acceptance.py": sys.modules[__name__],
               "package_release.py": package, "release_gate.py": release_gate,
               "gate_process.py": gate_process, "assembly_inputs.py": assembly_inputs,
               "attempt_index.py": attempt_index}
    for name, module in modules.items():
        path = scripts / name
        require(Path(module.__file__).resolve(strict=True) == path,
                "executing verifier imported a different helper: " + name)
        require(files.get("scripts/" + name, {}).get("sha256") == sha256(path),
                "executing verifier differs from final source: " + name)
    # Domain adapters import their runner modules on demand. Whatever local
    # module is loaded by now, adapter or not, must be the frozen source too.
    for module in tuple(sys.modules.values()):
        location = getattr(module, "__file__", None)
        if location is not None and Path(location).resolve().parent == scripts:
            name = Path(location).resolve().name
            require(files.get("scripts/" + name, {}).get("sha256") == sha256(scripts / name),
                    "executing verifier differs from final source: " + name)


def verify_source(root, manifest, repository):
    source = manifest["source"]
    exact(source, {"commit", "tree", "archive", "files", "lockfile_sha256", "patches_sha256", "configurations"}, "source")
    for key in ("commit", "tree"):
        require(isinstance(source[key], str) and re.fullmatch(r"[0-9a-f]{40}", source[key]), "invalid Git identity")
    def git(*args):
        return subprocess.check_output(["git", "-C", str(repository), *args], text=True).strip()
    require(git("rev-parse", "HEAD") == source["commit"] and
            git("rev-parse", "HEAD^{tree}") == source["tree"], "acceptance must run at exact frozen Git revision")
    require(not git("status", "--porcelain", "--untracked-files=all"), "final source checkout is not clean")
    archive = reference(root, source["archive"])
    files = json_reference(root, source["files"])
    with tempfile.TemporaryDirectory(prefix="kasumi-acceptance-source-") as temporary:
        original = Path(temporary) / "source.tar"
        subprocess.run(["git", "-C", str(repository), "archive", "--format=tar", "--output=" + str(original),
                        source["commit"]], check=True)
        require(sha256(original) == sha256(archive), "source archive is not the exact Git archive")
    require(files == archive_inventory(archive, strip_root=False), "source inventory differs from actual Git archive")
    require(isinstance(files, dict) and files.get("Cargo.lock", {}).get("sha256") == checksum(source["lockfile_sha256"]),
            "source lockfile hash differs")
    patches = {name: entry for name, entry in files.items() if name.startswith("vendor/")}
    require(patches and canonical_hash(patches) == checksum(source["patches_sha256"]), "patch inventory differs")
    configs = unique(source["configurations"], "id", "configurations")
    require(configs, "configuration hashes are missing")
    for config in configs.values():
        exact(config, {"id", "file"}, "configuration")
        reference(root, config["file"])
    identity = {"source_commit": source["commit"], "source_tree": source["tree"],
                "source_archive_sha256": source["archive"]["sha256"], "source_files_sha256": source["files"]["sha256"],
                "lockfile_sha256": source["lockfile_sha256"], "patches_sha256": source["patches_sha256"],
                "configurations_sha256": canonical_hash({key: value["file"]["sha256"] for key, value in configs.items()})}
    verify_executing_tools(files)
    return identity, files, configs


def verify_candidates(root, manifest, identity):
    candidates = unique(manifest["candidates"], "platform", "native candidates")
    require(set(candidates) == set(PLATFORMS), "all three native candidates and independent builds are required")
    binaries = {}
    for target, candidate in candidates.items():
        exact(candidate, {"platform", "primary", "independent"}, "candidate")
        build = candidate["primary"]
        exact(build, {"functional", "host", "build_id", "build_root", "environment_id", "fresh_build_root"}, "candidate build")
        require(build["build_id"] and build["fresh_build_root"] is True and build["environment_id"]
                and isinstance(build["build_root"], str) and Path(build["build_root"]).is_absolute(),
                "primary build custody missing")
        evidence_path = reference(root, build["functional"])
        record, _, actual_target, actual_binaries = package.verify_evidence(evidence_path.parent)
        require(evidence_path.name == "evidence.json" and actual_target == target, "candidate platform mismatch")
        # Reject duplicate keys before the existing verifier's ordinary JSON reads.
        require(read_json(evidence_path) == record, "ambiguous functional evidence")
        # Retain every transitive input checked by the candidate verifier for a
        # final recheck. A concurrent replacement cannot be certified by hashing
        # only the top-level evidence file after its children were inspected.
        evidence_root = evidence_path.parent
        interpreter = record["python_executable"]
        child = package.owned_file(evidence_root, interpreter["artifact"])
        reference(evidence_root, {"path": interpreter["artifact"], "sha256": interpreter["sha256"],
                                  "bytes": child.stat().st_size})
        archive = package.owned_file(evidence_root, "source.tar")
        reference(evidence_root, {"path": "source.tar", "sha256": record["source_archive_sha256"],
                                  "bytes": archive.stat().st_size})
        for gate in record["gates"]:
            for field in ("log", "process", "resources"):
                child = package.owned_file(evidence_root, gate[field])
                ref = {"path": gate[field], "sha256": gate[field + "_sha256"], "bytes": child.stat().st_size}
                reference(evidence_root, ref)
                if field != "log":
                    read_json(child)
            for relative, executable in gate.get("executables", {}).items():
                child = package.owned_file(evidence_root / "target", relative)
                reference(evidence_root / "target", {"path": relative, "sha256": executable["sha256"], "bytes": child.stat().st_size})
        inventory_path = package.owned_file(evidence_root, "source-files.json")
        reference(evidence_root, {"path": "source-files.json", "sha256": record["source_files_sha256"],
                                  "bytes": inventory_path.stat().st_size})
        for relative, entry in read_json(inventory_path).items():
            reference(evidence_root / "source", {"path": relative, "sha256": entry["sha256"], "bytes": entry["bytes"]})
        for field in ("source_commit", "source_tree", "source_archive_sha256", "source_files_sha256", "lockfile_sha256"):
            require(record.get(field) == identity[field], "candidate source mismatch: " + field)
        start, end = timestamp(record["started_at"]), timestamp(record["finished_at"])
        require(end > start, "functional run has no elapsed interval")
        check_host(root, build["host"], target, start, end)
        require(record.get("toolchain") == TOOLCHAIN, "candidate toolchain mismatch")
        binaries[target] = {name: digest for name, (_, digest) in actual_binaries.items()}
        check_independent_build(root, candidate["independent"], build, target, identity, binaries[target])
    return candidates, binaries


def check_independent_build(root, ref, primary, target, identity, binaries):
    """A second isolated compilation; it need not repeat every functional test."""
    record = json_reference(root, ref)
    exact(record, {"schema", "status", "identity", "toolchain", "platform", "jobs", "started_at", "finished_at",
                   "build_id", "build_root", "environment_id", "environment", "fresh_build_root", "host",
                   "processes", "compiled_packages", "binaries", "source_archive", "source_files"}, "independent build")
    require(record["schema"] == SCHEMA and record["status"] == "passed" and record["identity"] == identity
            and record["platform"] == target and record["toolchain"] == TOOLCHAIN, "independent build identity differs")
    for key in ("build_id", "build_root", "environment_id"):
        require(isinstance(record[key], str) and record[key] and record[key] != primary[key],
                "independent compilation reused primary " + key)
    require(Path(record["build_root"]).is_absolute() and record["fresh_build_root"] is True,
            "independent compilation lacks an isolated empty build root")
    reference(root, record["environment"])
    for name in ("source_archive", "source_files"):
        reference(root, record[name])
        require(record[name]["sha256"] == identity[name + "_sha256"], "independent build input differs")
    start, end = timestamp(record["started_at"]), timestamp(record["finished_at"])
    require(end > start, "independent compilation has no elapsed interval")
    check_host(root, record["host"], target, start, end)
    check_processes(root, record["processes"], (end - start).total_seconds())
    require(len(record["processes"]) == 1, "independent compilation must retain its one Cargo command")
    process = json_reference(root, record["processes"][0]["receipt"])
    jobs = uint(record["jobs"], "independent build concurrency", 1)
    require(jobs <= 64, "independent build concurrency exceeds contract")
    command = dict(functional_gates(jobs, sys.executable))["production"]
    require(Path(process["command"][0]).name == "cargo" and process["command"][1:] == command[1:],
            "independent build did not invoke exact fixture-free production compilation")
    check_independent_compiler_transcript(root, record, process)
    actual = unique(record["binaries"], "name", "independent binaries")
    require(set(actual) == package.BINARIES, "independent production executable set is incomplete")
    for name, artifact in actual.items():
        exact(artifact, {"name", "file"}, "independent binary")
        path = reference(root, artifact["file"])
        require(PurePosixPath(artifact["file"]["path"]).parts[-3:] ==
                ("target", "release", name),
                "independent binary is not the retained Cargo output")
        package.verify_architecture(path, target)
        require(artifact["file"]["sha256"] == binaries[name], "independent build binary hashes differ")


def check_independent_compiler_transcript(root, build, process):
    """Reconstruct the production compilation from the original owned Cargo log."""
    build_root = Path(build["build_root"])
    require(os.path.normpath(build["build_root"]) == build["build_root"],
            "independent build root is not canonical")
    require(process.get("working_directory") == str(build_root / "source"),
            "independent Cargo ran outside its isolated source root")
    packages = {}
    executables = {}
    for message in compiler_artifact_messages(reference(root, build["processes"][0]["log"])):
        record_compiled_package(packages, message)
        raw = message.get("executable")
        if raw is None:
            continue
        emitted = compiler_executable_identity(message)
        name = emitted["target"]
        require(name in package.BINARIES and not emitted["test"]
                and message["target"]["kind"] == ["bin"]
                and message["target"]["crate_types"] == ["bin"]
                and raw == str(build_root / "target" / "release" / name)
                and name not in executables,
                "independent Cargo emitted an unexpected executable")
        executables[name] = emitted
    require(set(executables) == package.BINARIES,
            "independent Cargo executable transcript is incomplete")
    require(packages and build["compiled_packages"] == packages,
            "independent compilation dependency inventory differs from Cargo transcript")
    require(all(not set(item["features"]) & FORBIDDEN_FIXTURE_FEATURES
                for item in packages.values()),
            "independent production compilation contains fixture capabilities")


def verify_artifacts(root, manifest, source_files, candidates, binaries):
    artifacts = unique(manifest["artifacts"], "id", "deliverables")
    require(set(artifacts) == required_artifacts(), "release deliverables roster differs")
    paths = set()
    for artifact in artifacts.values():
        exact(artifact, {"id", "file"}, "deliverable")
        path = reference(root, artifact["file"])
        require(path.stat().st_size > 0, "empty deliverable")
        require(path not in paths, "two deliverables selected the same file")
        paths.add(path)
    check_source_deliverables(source_files, artifacts)
    for target in PLATFORMS:
        contents = archive_inventory(reference(root, artifacts["package:" + target]["file"]))
        for name, digest in binaries[target].items():
            require(contents.get("bin/" + name, {}).get("sha256") == digest, "package binary differs from qualified candidate")
        for member in ("LICENSE", "NOTICE", "SECURITY.md", "CONTRIBUTING.md",
                       "systemd/kasumid.service", "systemd/kasumi-authority.service"):
            source_name = "release/" + member if member.startswith("systemd/") else member
            require(contents.get(member) == source_files[source_name], "package omitted or changed source deliverable: " + member)
        for kind, member in (("dependency-sbom", "sbom.spdx.json"), ("third-party-notices", "THIRD-PARTY-NOTICES.json")):
            require(contents.get(member, {}).get("sha256") == artifacts[kind + ":" + target]["file"]["sha256"],
                    "packaged SBOM/notices differ from delivered bytes")
        require("provenance.json" in contents, "package provenance missing")
        with tarfile.open(reference(root, artifacts["package:" + target]["file"]), "r:*") as archive:
            provenance = [member for member in archive if member.name.endswith("/provenance.json")]
            require(len(provenance) == 1 and provenance[0].size <= MAX_JSON_BYTES, "ambiguous package provenance")
            record = decode(archive.extractfile(provenance[0]).read())
            require(record.get("executables") == binaries[target] and record.get("target") == target
                    and record.get("functional_evidence_sha256") == candidates[target]["primary"]["functional"]["sha256"],
                    "package provenance is not bound to candidate")
    require(archive_inventory(reference(root, artifacts["source"]["file"])) == source_files,
            "delivered source archive differs from frozen source")
    checksums = reference(root, artifacts["checksums"]["file"]).read_text().splitlines()
    expected = {artifact["file"]["sha256"] + "  " + artifact["file"]["path"]
                for key, artifact in artifacts.items() if key != "checksums"}
    require(len(checksums) == len(expected) and set(checksums) == expected, "checksums are incomplete or duplicated")
    import operating_limits
    report = reference(root, artifacts["operating-limits"]["file"])
    gates = unique(manifest["gates"], "id", "operating limits gate inputs")
    expected_limits = operating_limits.render(root, gates, manifest["source"], report_dir=report.parent)
    require(hashlib.sha256(expected_limits).hexdigest() == artifacts["operating-limits"]["file"]["sha256"],
            "operating limits differ from selected measurements")
    return artifacts


def check_repeatable_assembly_primary(root, domain, candidate):
    """Bind the consumed functional receipt to the selected native primary."""
    details = domain["details"]
    exact(details, {"launcher", "report", "second_package", "second_source"},
          "repeated assembly")
    selected = candidate["primary"]["functional"]
    selected_path = reference(root, selected)
    require(selected_path.name == "evidence.json", "selected primary functional receipt is misplaced")
    launcher_path = reference(root, details["launcher"])
    report_path = reference(root, details["report"])
    require(launcher_path.name == "launcher.json" and
            report_path == launcher_path.parent / "assembly" / "attempt.json",
            "repeatable assembly report is not the owned launcher's original report")
    report = read_json(report_path)
    frozen = json_reference(report_path.parent, report["frozen_inputs"])
    require(isinstance(frozen, dict) and "evidence.json" in frozen,
            "repeatable assembly omitted consumed functional evidence")
    consumed = frozen["evidence.json"]
    exact(consumed, {"identity", "file"}, "consumed functional evidence")
    exact(consumed["identity"], {"sha256", "bytes", "executable"},
          "consumed functional identity")
    reference(report_path.parent, consumed["file"])
    require(consumed["identity"] == {"sha256": selected["sha256"],
                                     "bytes": selected["bytes"], "executable": False}
            and consumed["file"]["sha256"] == selected["sha256"]
            and consumed["file"]["bytes"] == selected["bytes"],
            "repeatable assembly consumed another primary functional receipt")


def repeatable_assembly_adapter(root, domain, files, configs, artifacts, candidates):
    """The owned launcher's two original assemblies of the selected primary."""
    import repeatable_assembly

    repeatable_assembly.domain_adapter(root, domain, files, configs, artifacts)
    target = domain["id"].split(":", 1)[1]
    check_repeatable_assembly_primary(root, domain, candidates[target])
    # The owned launcher journals its own record as the attempt's evidence.
    return domain["details"]["launcher"]["path"]


def check_dependency_review_primary(root, domain, candidate):
    """Bind the owned review's retained functional bytes to the selected primary."""
    report_path = reference(root, domain["details"]["report"])
    require(report_path.name == "launcher.json", "dependency review report is not the original launcher")
    launcher_root = report_path.parent
    launcher = read_json(report_path)
    require(isinstance(launcher.get("inner_report"), dict),
            "dependency review launcher has no original inner report")
    inner_path = reference(launcher_root, launcher["inner_report"])
    require(inner_path == launcher_root / "review" / "attempt.json",
            "dependency review did not select its original inner report")
    inner = read_json(inner_path)
    selected = candidate["primary"]["functional"]
    selected_path = reference(root, selected)
    require(selected_path.name == "evidence.json", "selected primary functional receipt is misplaced")
    retained = inner["selected_primary"]
    retained_path = reference(inner_path.parent, retained)
    require(retained_path == inner_path.parent / "blobs" / retained["sha256"]
            and retained["sha256"] == selected["sha256"]
            and retained["bytes"] == selected["bytes"],
            "dependency review consumed another primary functional receipt")


def check_native_admin_readback(root, witness, processes, binaries, expected, original_root=None):
    """Check native policy/schema observations against independently pinned intent.

    The caller binds dispatch order, endpoint custody and original process identity.
    Transported receipts retain the producing host’s original argument paths.
    """
    exact(expected, {"admin_config_sha256", "tenant", "incarnation", "policy",
                     "limits", "collections"}, "pinned administrative intent")
    checksum(expected["admin_config_sha256"])
    require(isinstance(expected["tenant"], str) and expected["tenant"],
            "pinned tenant is absent")
    incarnation = expected["incarnation"]
    require(isinstance(incarnation, str) and
            re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", incarnation)
            and incarnation != "00000000-0000-0000-0000-000000000000",
            "pinned incarnation is not a canonical nonzero UUID")

    def policy(value):
        exact(value, {"grants", "strict_read_audit"}, "administrative policy")
        require(type(value["strict_read_audit"]) is bool and isinstance(value["grants"], list),
                "administrative policy is malformed")
        seen = set()
        for grant in value["grants"]:
            exact(grant, {"principal", "collection", "actions"}, "administrative grant")
            principal, collection, actions = grant["principal"], grant["collection"], grant["actions"]
            require(isinstance(principal, str) and principal and
                    (collection is None or isinstance(collection, str) and collection) and
                    isinstance(actions, list) and actions and
                    all(isinstance(action, str) and action in {"read", "write", "admin", "audit"}
                        for action in actions) and len(actions) == len(set(actions)),
                    "administrative grant is malformed")
            key = (principal, collection, tuple(sorted(actions)))
            require(key not in seen, "duplicate administrative grant")
            seen.add(key)

    policy(expected["policy"])
    require(isinstance(expected["limits"], dict) and expected["limits"],
            "pinned limits are absent")
    collections = expected["collections"]
    require(isinstance(collections, dict) and collections and len(collections) <= 128
            and all(isinstance(name, str) and name and isinstance(definition, dict)
                    for name, definition in collections.items()),
            "pinned collection definitions are malformed")
    for name, definition in collections.items():
        exact(definition, {"name", "write_mode", "retention_class", "schema", "indexes",
                           "strict_read_audit"}, "pinned collection definition")
        require(definition["name"] == name and
                isinstance(definition["write_mode"], str) and
                definition["write_mode"] in {"mutable", "append_only"} and
                isinstance(definition["retention_class"], str) and
                definition["retention_class"] in {"operational", "archivable_history"} and
                isinstance(definition["indexes"], list) and
                type(definition["strict_read_audit"]) is bool,
                "pinned collection definition is malformed")
    exact(witness, {"admin_config", "policy_request", "schema_request",
                    "policy_before", "schema", "policy_after"}, "native admin readback witness")
    config = witness["admin_config"]
    config_path = reference(root, config)
    require(config["sha256"] == expected["admin_config_sha256"],
            "admin readback used another pinned client configuration")
    policy_request_path = reference(root, witness["policy_request"])
    policy_request = read_json(policy_request_path)
    exact(policy_request, {"tenant", "expected_incarnation"}, "native policy request")
    require(policy_request == {"tenant": expected["tenant"],
                               "expected_incarnation": incarnation},
            "native policy request targets another database")
    schema_request_path = reference(root, witness["schema_request"])
    schema_request = read_json(schema_request_path)
    exact(schema_request, {"selection"}, "native schema request")
    require(schema_request["selection"] == "all",
            "native schema admission requires complete installed inventory")

    owned = unique(processes, "id", "native admin processes")
    process_ids = [witness[field] for field in ("policy_before", "schema", "policy_after")]
    require(all(isinstance(item, str) and item in owned for item in process_ids)
            and len(set(process_ids)) == 3, "native admin readbacks need three separate owned processes")

    def observed(process_id, operation, request_path):
        process = owned[process_id]
        exact(process, {"id", "receipt", "log", "executable"}, "native admin process")
        require(process["executable"]["sha256"] == binaries["kasumictl"],
                "native admin readback did not execute candidate kasumictl")
        reference(root, process["executable"])
        receipt = json_reference(root, process["receipt"])
        executable = receipt.get("executable")
        exact(executable, {"path", "sha256"}, "native admin executable")
        source = receipt.get("working_directory")
        require(isinstance(source, str) and Path(source).is_absolute()
                and os.path.normpath(source) == source and
                isinstance(executable["path"], str) and Path(executable["path"]).is_absolute()
                and executable["sha256"] == binaries["kasumictl"],
                "native admin process identity is malformed")
        local_root = Path(root).resolve(strict=True)
        original = Path(original_root) if original_root is not None else local_root
        command = [executable["path"], "--config", str(original / config_path.relative_to(local_root)), operation,
                   str(original / request_path.relative_to(local_root))]
        require(receipt.get("command") == command and receipt.get("status") == "passed"
                and receipt.get("outputs_stable") is True and receipt.get("exit_code") == 0,
                "native admin command or outcome differs from readback contract")
        return json_reference(root, process["log"])

    before = observed(witness["policy_before"], "read-policy-limits", policy_request_path)
    schema = observed(witness["schema"], "read-schema", schema_request_path)
    after = observed(witness["policy_after"], "read-policy-limits", policy_request_path)
    for snapshot in (before, after):
        exact(snapshot, {"tenant", "incarnation", "revision", "policy_epoch",
                         "schema_epoch", "policy", "limits"}, "native policy snapshot")
        policy(snapshot["policy"])
        require(snapshot["tenant"] == expected["tenant"] and
                snapshot["incarnation"] == incarnation and
                canonical_hash(snapshot["policy"]) == canonical_hash(expected["policy"]) and
                canonical_hash(snapshot["limits"]) == canonical_hash(expected["limits"]),
                "native policy or limits differ from pinned intent")
        uint(snapshot["revision"], "native policy revision")
        uint(snapshot["policy_epoch"], "native policy epoch", 1)
        uint(snapshot["schema_epoch"], "native schema epoch", 1)
    exact(schema, {"incarnation", "revision", "policy_epoch", "schema_epoch", "collections"},
          "native schema snapshot")
    require(schema["incarnation"] == incarnation and isinstance(schema["collections"], dict)
            and set(schema["collections"]) == set(collections),
            "native schema snapshot targets another database or collection set")
    uint(schema["revision"], "native schema revision")
    uint(schema["policy_epoch"], "native schema policy epoch", 1)
    uint(schema["schema_epoch"], "native schema epoch", 1)
    for name, observed_collection in schema["collections"].items():
        exact(observed_collection, {"definition", "data_epoch", "archived_document_count"},
              "native schema collection")
        uint(observed_collection["data_epoch"], "native collection data epoch")
        uint(observed_collection["archived_document_count"], "native archived document count")
        require(canonical_hash(observed_collection["definition"]) == canonical_hash(collections[name]),
                "native collection definition differs from pinned intent")
    require(before["policy_epoch"] == schema["policy_epoch"] == after["policy_epoch"]
            and before["schema_epoch"] == schema["schema_epoch"] == after["schema_epoch"]
            and before["revision"] <= schema["revision"] <= after["revision"],
            "native policy/schema readbacks do not share a stable administrative epoch")


def dependency_review_adapter(root, domain, files, configs, artifacts, candidates):
    """The owned review: upstream suites, archive provenance, regressions and scan."""
    import run_dependency_review_launcher as owned

    root = Path(root).resolve(strict=True)
    exact(domain["details"], {"report"}, "dependency review details")
    launcher_path = reference(root, domain["details"]["report"])
    require(launcher_path.name == "launcher.json", "dependency review report is not the original launcher")
    launch_root = launcher_path.parent
    verified = owned.verify(launch_root)
    launch, inner = verified["record"], verified["inner"]
    target = domain["id"].split(":", 1)[1]
    require(target == REFERENCE and domain["runner"] == {
                "source_path": owned.LAUNCHER, "sha256": files[owned.LAUNCHER]["sha256"]},
            "dependency review target or frozen runner differs")
    require(domain["started_at"] == launch["started_at"]
            and domain["finished_at"] == launch["finished_at"],
            "dependency review interval differs from original launcher")
    require(read_json(Path(launch["evidence_root"]) / "source-files.json") == files
            and launch["source_files_sha256"] == domain["identity"]["source_files_sha256"]
            and inner["source"] == {
                "commit": domain["identity"]["source_commit"],
                "tree": domain["identity"]["source_tree"],
                "archive_sha256": domain["identity"]["source_archive_sha256"],
                "source_files_sha256": domain["identity"]["source_files_sha256"],
                "lockfile_sha256": domain["identity"]["lockfile_sha256"]},
            "dependency review consumed another frozen source")
    check_dependency_review_primary(root, domain, candidates[target])
    declared = {launch["declaration"]["sha256"], launch["advisory_declaration"]["sha256"]}
    require(len(declared) == 2, "dependency review native and advisory declarations are aliased")
    config_ids = sorted(key for key, value in configs.items()
                        if value["file"]["sha256"] in declared)
    require(len(config_ids) == 2 and domain["configuration_ids"] == config_ids
            and {configs[key]["file"]["sha256"] for key in config_ids} == declared,
            "dependency review declarations are not exactly configured")

    def global_ref(origin, item):
        path = reference(origin, item)
        ref = {"path": path.relative_to(root).as_posix(), "sha256": item["sha256"],
               "bytes": item["bytes"]}
        reference(root, ref)
        return ref

    runner = launch["runner_process"]
    expected_process = {"id": "runner", "receipt": global_ref(launch_root, runner["receipt"]),
                        "log": global_ref(launch_root, runner["stdout"]),
                        "executable": global_ref(launch_root, runner["executable"])}
    require(domain["processes"] == [expected_process],
            "dependency review process differs from the original owned runner")
    inner_ref = global_ref(launch_root, launch["inner_report"])
    scan_log = global_ref(launch_root / "review", inner["advisory_scan"]["step"]["process"]["stdout"])
    scenarios = unique(domain["scenarios"], "id", "dependency review scenarios")
    require(set(scenarios) == SCENARIOS["dependency-review"],
            "dependency review scenario roster differs")
    for name, original in (("patch-upstream-tests", inner_ref),
                           ("memory-safety-regressions", inner_ref),
                           ("advisory-dispositions", scan_log)):
        require(scenarios[name] == {"id": name, "status": "passed", "iterations": 1,
                                    "failures": 0, "unattempted": 0, "log": original},
                "dependency review scenario does not identify original evidence: " + name)
    for path in launch_root.rglob("*"):
        require(not path.is_symlink(), "dependency review custody contains a symlink")
        if path.is_file():
            reference(root, {"path": path.relative_to(root).as_posix(),
                             "sha256": sha256(path), "bytes": path.stat().st_size})
    outcome = launch_root / "outcome.json"
    require(read_json(outcome).get("products") == [
                {"id": "report", "file": {"path": "launcher.json",
                                          "sha256": domain["details"]["report"]["sha256"],
                                          "bytes": domain["details"]["report"]["bytes"]}}],
            "dependency review outcome selected another launcher record")
    return outcome.relative_to(root).as_posix()


def capacity_standalone_adapter(root, domain, files, configs, artifacts, candidates):
    import run_capacity_standalone

    return run_capacity_standalone.verify_domain(root, domain, files, configs, artifacts, candidates)


def capacity_ha_adapter(root, domain, files, configs, artifacts, candidates):
    import run_capacity_ha

    return run_capacity_ha.verify_domain(root, domain, files, configs, artifacts, candidates)


def ha_faults_adapter(root, domain, files, configs, artifacts, candidates):
    import run_ha_faults

    return run_ha_faults.verify_domain(root, domain, files, configs, artifacts, candidates)


def recovery_adapter(root, domain, files, configs, artifacts, candidates):
    import run_recovery

    return run_recovery.verify_domain(root, domain, files, configs, artifacts, candidates)


def key_retention_adapter(root, domain, files, configs, artifacts, candidates):
    import run_key_retention

    return run_key_retention.verify_domain(root, domain, files, configs, artifacts, candidates)


def audit_retention_adapter(root, domain, files, configs, artifacts, candidates):
    import run_audit_retention

    return run_audit_retention.verify_domain(root, domain, files, configs, artifacts, candidates)


def ha_soak_adapter(root, domain, files, configs, artifacts, candidates):
    import run_ha_soak

    return run_ha_soak.verify_domain(root, domain, files, configs, artifacts, candidates)


def backup_cleanup_adapter(root, domain, files, configs, artifacts, candidates):
    import run_backup_cleanup

    return run_backup_cleanup.verify_domain(root, domain, files, configs, artifacts, candidates)


def providers_adapter(root, domain, files, configs, artifacts, candidates):
    import run_providers

    return run_providers.verify_domain(root, domain, files, configs, artifacts, candidates)


def check_readiness_epoch(value):
    exact(value, {"topology_version", "installed_routes", "actual_membership"}, "readiness epoch")
    for component in value:
        uint(value[component], "readiness epoch " + component)
    return value


def observability_adapter(root, domain, files, configs, artifacts, candidates):
    import run_installed_observability

    return run_installed_observability.verify_domain(root, domain, files, configs, artifacts, candidates)


def concurrency_adapter(root, domain, files, configs, artifacts, candidates):
    import run_concurrency

    return run_concurrency.verify_domain(root, domain, files, configs, artifacts, candidates)


def benchmark_matrix_adapter(root, domain, files, configs, artifacts, candidates):
    import run_benchmark_matrix_owned

    return run_benchmark_matrix_owned.verify_domain(root, domain, files, configs, artifacts, candidates)


def correctness_adapter(root, domain, files, configs, artifacts, candidates):
    import run_correctness

    return run_correctness.verify_domain(root, domain, files, configs, artifacts, candidates)


def systemd_smoke_adapter(root, domain, files, configs, artifacts, candidates):
    import run_systemd_smoke

    return run_systemd_smoke.verify_domain(root, domain, files, configs, artifacts, candidates)


def installed_adapter(root, domain, files, configs, artifacts, candidates):
    import run_installed
    return run_installed.verify_domain(root, domain, files, configs, artifacts, candidates)


def package_smoke_adapter(root, domain, files, configs, artifacts, candidates):
    import run_package_smoke

    return run_package_smoke.verify_domain(root, domain, files, configs, artifacts, candidates)


def oci_smoke_adapter(root, domain, files, configs, artifacts, candidates):
    import run_oci_smoke

    return run_oci_smoke.verify_domain(root, domain, files, configs, artifacts, candidates)


# Each registered adapter is reviewed code in the frozen source. It owns a fixed
# runner, rebuilds that runner's exact commands from verified inputs, recomputes
# the domain's outcomes from retained receipts and raw rows, and returns the
# journaled attempt it accepted. A domain with no real runner is not registered
# and is rejected: an opaque report and asserted scenario labels cannot certify
# a release. There is no CLI or manifest switch to override this registry.
DOMAIN_ADAPTERS = {
    "ha-faults": ha_faults_adapter,
    "recovery": recovery_adapter,
    "capacity-standalone": capacity_standalone_adapter,
    "capacity-ha": capacity_ha_adapter,
    "audit-retention": audit_retention_adapter,
    "key-retention": key_retention_adapter,
    "benchmark-matrix": benchmark_matrix_adapter,
    "concurrency": concurrency_adapter,
    "observability": observability_adapter,
    "correctness": correctness_adapter,
    "backup-cleanup": backup_cleanup_adapter,
    "providers": providers_adapter,
    "repeatable-assembly": repeatable_assembly_adapter,
    "dependency-review": dependency_review_adapter,
    "ha-soak": ha_soak_adapter,
    "oci-smoke": oci_smoke_adapter,
    "package-smoke": package_smoke_adapter,
    "systemd-smoke": systemd_smoke_adapter,
    "installed": installed_adapter,
}


def embedded_runtime_driver(root, candidate, binaries):
    """The production benchmark driver that embeds the qualified daemon's server.

    The matrix driver opens kasumi-server's NodeRuntime in-process, so no
    kasumid process runs. The candidate's primary functional evidence built the
    qualified kasumid in its production gate and the driver in its
    network-driver gate. Require that the driver compiled every production
    package with identical features and adds only its own package; return the
    driver's exact executable digest.
    """
    functional = json_reference(root, candidate["primary"]["functional"])
    gates = unique(functional["gates"], "name", "functional gates")
    production, network = gates["production"], gates["network-driver"]
    daemons = [record for record in production["executables"].values()
               if record["target"] == "kasumid" and record["test"] is False]
    drivers = [record for record in network["executables"].values()
               if record["target"] == "kasumi-bench-network" and record["test"] is False]
    require(len(daemons) == 1 and daemons[0]["sha256"] == binaries["kasumid"] and len(drivers) == 1,
            "qualified daemon or benchmark driver is missing or ambiguous")
    built, embedded = production["compiled_packages"], network["compiled_packages"]
    require(isinstance(built, dict) and built and isinstance(embedded, dict) and set(built) <= set(embedded)
            and set(embedded) - set(built) == {drivers[0]["package_id"]}
            and all(embedded[package]["features"] == built[package]["features"] for package in built),
            "benchmark driver does not embed the qualified daemon's compiled packages")
    return checksum(drivers[0]["sha256"])


def check_benchmark_processes(root, processes, candidate, binaries):
    """Every matrix process is that driver; no other executable stands in for it."""
    driver = embedded_runtime_driver(root, candidate, binaries)
    require(isinstance(processes, list) and processes
            and all(isinstance(process, dict) and isinstance(process.get("executable"), dict)
                    and process["executable"].get("sha256") == driver for process in processes),
            "benchmark matrix processes are not exactly the qualified embedded-runtime driver")


def verify_gate(root, gate, identity, files, configs, binaries, artifacts, candidates):
    exact(gate, {"id", "evidence"}, "acceptance gate")
    kind, target = gate["id"].split(":", 1)
    adapter = DOMAIN_ADAPTERS.get(kind)
    require(adapter is not None, "final-release domain evidence adapter is not implemented: " + kind)
    record = json_reference(root, gate["evidence"])
    exact(record, {"schema", "id", "status", "identity", "binaries", "configuration_ids", "runner",
                   "started_at", "finished_at", "host", "processes", "topology", "scenarios", "details", "artifacts"}, "domain gate")
    require(record["schema"] == SCHEMA and record["status"] == "passed" and record["id"] == gate["id"],
            "domain gate did not pass exact contract")
    require(record["identity"] == identity and record["binaries"] == binaries[target], "domain candidate/source identity mismatch")
    config_ids = record["configuration_ids"]
    require(isinstance(config_ids, list) and config_ids and all(isinstance(key, str) for key in config_ids)
            and len(config_ids) == len(set(config_ids)) and set(config_ids) <= set(configs), "domain configuration identities missing or duplicated")
    runner = record["runner"]
    exact(runner, {"source_path", "sha256"}, "domain runner")
    require(files.get(relative_path(runner["source_path"]), {}).get("sha256") == checksum(runner["sha256"]),
            "domain runner is not frozen source")
    # The adapter binds the exact invocation and recomputes the outcomes. A
    # runner that merely appears in the source inventory proves nothing.
    attempt = adapter(root, record, files, configs, artifacts, candidates)
    require(isinstance(attempt, str) and attempt, "domain adapter selected no journaled attempt")
    started, finished = timestamp(record["started_at"]), timestamp(record["finished_at"])
    elapsed = (finished - started).total_seconds()
    require(elapsed > 0, "domain gate elapsed time missing")
    check_host(root, record["host"], target, started, finished)
    longest = check_processes(root, record["processes"], elapsed, expected_exits=domain_expected_exits(kind))
    check_topology(record["topology"], record["processes"], binaries[target],
                   "required" if kind in TOPOLOGY_REQUIRED else
                   "permitted" if kind in TOPOLOGY_PERMITTED else "forbidden")
    # OCI identifies the daemon in its image layer. The systemd adapter
    # verifies PID 1's actual child via /proc/PID/exe, cgroup and InvocationID.
    # The benchmark matrix runs the daemon's server in-process in its driver.
    if kind == "benchmark-matrix":
        check_benchmark_processes(root, record["processes"], candidates[target], binaries[target])
    elif kind not in {"correctness", "dependency-review", "repeatable-assembly", "oci-smoke", "systemd-smoke"}:
        require(binaries[target]["kasumid"] in {process["executable"]["sha256"] for process in record["processes"]},
                "domain process inventory does not contain the qualified daemon")
    scenarios = unique(record["scenarios"], "id", "domain scenarios")
    require(set(scenarios) == SCENARIOS[kind], "domain scenario roster differs: " + kind)
    for scenario in scenarios.values():
        exact(scenario, {"id", "status", "iterations", "failures", "unattempted", "log"}, "scenario")
        require(scenario["status"] == "passed" and scenario["failures"] == 0 and scenario["unattempted"] == 0
                and type(scenario["failures"]) is int and type(scenario["unattempted"]) is int,
                "failed or unattempted domain scenario")
        uint(scenario["iterations"], "scenario iterations", 3 if scenario["id"] in
             {"archive-outage", "late-upload", "repeated-namespace-cleanup"} else 1)
        reference(root, scenario["log"])
    consumed = record["artifacts"]
    require(isinstance(consumed, dict) and all(key in artifacts and value == artifacts[key]["file"]["sha256"]
                                            for key, value in consumed.items()), "gate consumed a different artifact")
    expected_artifacts = {
        "package-smoke": {"package:" + target}, "oci-smoke": {"oci:" + target, "image-sbom:" + target},
        "systemd-smoke": {"systemd-data", "systemd-authority", "package:" + target},
        "repeatable-assembly": {"package:" + target, "source"},
    }.get(kind, set())
    require(set(consumed) == expected_artifacts, "gate artifact coverage is incomplete")
    details = record["details"]
    if kind == "benchmark-matrix":
        exact(details, {"cases", "report"}, "owned benchmark details")
        check_benchmarks(root, {"cases": details["cases"]})
    elif kind.startswith("capacity-"):
        check_capacity(root, details, kind)
    elif kind == "ha-soak":
        check_soak(root, details, elapsed)
        require(longest >= details["duration_seconds"], "soak has no process retained for full duration")
    elif kind == "concurrency":
        exact(details, {"workloads", "report"}, "concurrent workloads")
        reference(root, details["report"])
        workloads = unique(details["workloads"], "name", "concurrent workloads")
        require(set(workloads) == SCENARIOS[kind], "concurrent workload roster differs")
        for work in workloads.values():
            exact(work, {"name", "workers", "peak_inflight", "measurement"}, "concurrent workload")
            workers = uint(work["workers"], "concurrent workers", 2)
            require(2 <= uint(work["peak_inflight"], "observed concurrent operations") <= workers,
                    "workload did not execute concurrently")
            require(work["measurement"].get("name") == work["name"], "concurrent sample binding differs")
            check_samples(root, work["measurement"], minimum=1000)
    elif kind == "repeatable-assembly":
        exact(details, {"launcher", "report", "second_package", "second_source"}, "repeated assembly")
        reference(root, details["launcher"])
        reference(root, details["report"])
        for field, artifact_id in (("second_package", "package:" + target), ("second_source", "source")):
            reference(root, details[field])
            require(details[field]["path"] != artifacts[artifact_id]["file"]["path"] and
                    details[field]["sha256"] == artifacts[artifact_id]["file"]["sha256"], "assembly was not independently repeated byte-for-byte")
    elif kind == "ha-faults":
        exact(details, {"lease_seconds", "outage_seconds", "report"}, "HA fault details")
        require(number(details["outage_seconds"], "lease outage", 1) >
                number(details["lease_seconds"], "lease lifetime", 1), "HA outage did not exceed actual lease")
        reference(root, details["report"])
    elif kind == "recovery":
        exact(details, {"source_voters", "available_source_voters", "activation_winners", "report"}, "recovery details")
        voters = uint(details["source_voters"], "source voters", 3)
        require(uint(details["available_source_voters"], "available source voters") < voters // 2 + 1,
                "recovery did not exercise absent source quorum")
        require(details["activation_winners"] == 1 and type(details["activation_winners"]) is int,
                "recovery has no unique activation winner")
        reference(root, details["report"])
    elif kind == "providers":
        exact(details, {"services", "report"}, "provider details")
        services = unique(details["services"], "id", "actual provider services")
        require(set(services) == {"openbao", "minio"}, "real OpenBao and MinIO are required")
        owned = unique(record["processes"], "id", "provider processes")
        for service in services.values():
            exact(service, {"id", "version", "executable", "process_id"}, "provider service")
            reference(root, service["executable"])
            require(service["version"] and service["process_id"] in owned and
                    owned[service["process_id"]]["executable"] == service["executable"],
                    "provider service executable/process identity is missing")
        reference(root, details["report"])
    elif kind == "audit-retention":
        exact(details, {"maximum_segment_bytes", "maintenance_start_percent", "maintenance_target_percent",
                        "lifetime_counts", "report"}, "audit retention details")
        require(uint(details["maximum_segment_bytes"], "encrypted archive segment", 1) <= 8 << 20
                and details["maintenance_start_percent"] == 75 and details["maintenance_target_percent"] == 50,
                "audit segment/maintenance contract differs")
        check_lifetime_counts(root, details["lifetime_counts"])
        reference(root, details["report"])
    elif kind == "key-retention":
        exact(details, {"maximum_page_entries", "coverage_complete", "report"}, "key retention details")
        require(uint(details["maximum_page_entries"], "key retention page", 1) <= 256
                and details["coverage_complete"] is True, "authoritative key retention coverage is incomplete/unbounded")
        reference(root, details["report"])
    elif kind == "observability":
        exact(details, {"groups", "membership_epoch", "covered_epoch", "coverage_complete", "report"}, "observability details")
        uint(details["groups"], "readiness groups", 129)
        require(check_readiness_epoch(details["membership_epoch"]) == check_readiness_epoch(details["covered_epoch"])
                and details["coverage_complete"] is True,
                "readiness lacks complete current membership coverage")
        reference(root, details["report"])
    else:
        # Semantic scenario evaluators belong to frozen domain runners, not a
        # user-supplied list of waived checks. Retain their full machine report.
        exact(details, {"report"}, "domain details")
        reference(root, details["report"])
    return kind, attempt


def attempt_namespace(root):
    """Census every retained attempt, including ones without terminal receipts."""
    directory = root / "attempts"
    require(not directory.is_symlink() and directory.is_dir(),
            "permanent attempt namespace is absent or aliased")
    names = set()
    with os.scandir(directory) as entries:
        for entry in entries:
            if entry.name == attempt_index.INDEX:
                require(entry.is_file(follow_symlinks=False),
                        "attempt index is not a regular file")
                continue
            relative_path(entry.name)
            require("/" not in entry.name and entry.is_dir(follow_symlinks=False),
                    "attempt namespace contains an unowned entry")
            receipt = Path(entry.path) / "attempt.json"
            require(not receipt.is_symlink() and receipt.is_file(),
                    "retained attempt has no regular terminal receipt")
            names.add(entry.name)
    return names


def check_pre_dispatch_failure(root, record, admission, outcome):
    """Retain a failed preflight without inventing a child.

    The original launcher records this boundary before invoking its
    dispatcher. Once dispatch begins, an absent receipt is uncertainty and
    cannot use this path.
    """
    require(record["status"] in {"failed", "interrupted"} and outcome["dispatch_started"] is False,
            "empty process custody is not an original pre-dispatch failure")
    output = root / admission["output"]
    if admission["kind"] != "repeatable-assembly":
        # The shared outcome record: nothing owned may exist beside it.
        require(not any(path.name == "process.json" or path.parent.name == "services"
                        for path in output.rglob("*")),
                "pre-dispatch failure retains child output")
        return
    exact(outcome, {"schema", "status", "attempt_id", "started_at", "finished_at",
                    "evidence_root", "source_root", "declaration_path", "custody_root",
                    "source_files_sha256", "source_scripts", "tools", "declaration",
                    "runner_process", "inner_report", "dispatch_started", "group_ledger",
                    "descendant_census", "error"}, "pre-dispatch owned assembly outcome")
    require(isinstance(outcome["error"], str) and outcome["error"]
            and all(outcome[field] is None for field in
                    ("runner_process", "inner_report", "group_ledger", "descendant_census")),
            "empty process custody is not an original pre-dispatch failure")
    # Retain the exact declaration even when parsing or validation failed. Its
    # bytes are inside the original indexed outcome's admitted output.
    declaration = outcome["declaration"]
    exact(declaration, {"path", "sha256", "bytes"}, "pre-dispatch native declaration")
    reference(root, {**declaration,
                     "path": admission["output"] + "/" + relative_path(declaration["path"])})
    require(not any((output / name).exists() or (output / name).is_symlink()
                    for name in ("runner", "assembly", "descendant-census.json")),
            "pre-dispatch failure retains child output")
    ledger = output / "descendant-groups.jsonl"
    if ledger.exists() or ledger.is_symlink():
        ledger_ref = attempt_index.file_ref(root, ledger)
        reference(root, ledger_ref)
        rows, _ = gate_process.read_group_ledger(ledger)
        require(not rows, "pre-dispatch failure retains child admissions")


def check_selected_build(root, admission, outcome, head):
    """Link the qualification record to the native attempt's original compiled products."""
    output = root / admission["output"]
    ref = outcome["build_evidence"]
    path = reference(output, ref)
    products = {item["id"]: reference(output, item["file"]) for item in outcome["products"]}
    if admission["kind"] == "functional":
        require(path.name == "evidence.json" and
                all(products[name] == path.parent / "target" / "release" / name for name in package.BINARIES)
                and products["source-archive"] == path.parent / "source.tar"
                and products["source-inventory"] == path.parent / "source-files.json",
                "selected functional evidence belongs to another native build")
    else:
        binaries = unique(read_json(path)["binaries"], "name", "independent binaries")
        require(binaries.keys() == products.keys(), "independent build journal products differ")
        for name, product in products.items():
            original = attempt_index.file_ref(root, product)
            original["path"] = f"native-attempts/{head['journal_id']}/" + original["path"]
            require(binaries[name]["file"] == original, "selected independent product belongs to another native build")


def selected_oci_outcome(root, target, artifacts, primary):
    """Identify the original native attempt that produced both delivered image files."""
    image = artifacts["oci:" + target]["file"]
    sbom = artifacts["image-sbom:" + target]["file"]
    image_path = reference(root, image)
    directory = image_path.parent.parent
    output = directory / "outcome.json"
    outcome = json_reference(root, attempt_index.file_ref(root, output))
    products = unique(outcome["products"], "id", "original image products")
    record = json_reference(directory, outcome["image_record"])
    require(reference(directory, outcome["image_record"]) == image_path.parent / "image.json"
            and outcome["schema"] == attempt_index.outcome_schema("oci-image")
            and outcome["target"] == target and outcome["status"] == "passed"
            and outcome["functional_sha256"] == primary["functional"]["sha256"]
            and outcome["package_sha256"] == record["package_sha256"] == artifacts["package:" + target]["file"]["sha256"]
            and record["target"] == target and set(products) == {"image", "image-sbom"},
            "selected OCI assembly differs from the native functional build or package")
    for key, ref, record_key in (("image", image, "image"), ("image-sbom", sbom, "image_sbom")):
        path = reference(root, ref)
        require(reference(directory, products[key]["file"]) == path
                and record[record_key] == {"path": path.name, "sha256": ref["sha256"]},
                "delivered OCI files must come from the same native assembly attempt")
    return output.relative_to(root).as_posix()


def verify_attempts(root, attempts, selected, *, head=None, original_root=None):
    root = attempt_index.custody(root)
    original_names = attempt_namespace(root)
    journal = attempt_index.file_ref(root, Path(root) / "attempts/index.jsonl")
    reference(root, journal)
    admitted = attempt_index.replay(root, head=head, original_root=original_root)
    indexed = unique(attempts, "id", "retained attempts")
    require(indexed and set(indexed) == set(admitted),
            "acceptance manifest omits a native attempt admission")
    paths = set()
    selected_paths = set()
    for name, attempt in indexed.items():
        exact(attempt, {"id", "receipt"}, "retained attempt")
        relative_path(name)
        require("/" not in name and attempt["receipt"]["path"] == "attempts/" + name + "/attempt.json",
                "attempt receipt is outside its permanent namespace")
        require(attempt["receipt"] == admitted[name]["terminal"]["receipt"],
                "attempt receipt differs from append-only terminal index")
        record = json_reference(root, attempt["receipt"])
        exact(record, {"schema", "id", "status", "evidence", "domain_observation",
                       "started_at", "finished_at", "processes"}, "attempt receipt")
        require(record["schema"] == SCHEMA and record["id"] == name and
                record["status"] in {"passed", "failed", "interrupted"}, "attempt has no retained terminal result")
        outcome = json_reference(root, record["evidence"])
        admission = admitted[name]["begin"]
        require(type(outcome.get("dispatch_started")) is bool,
                "native attempt dispatch boundary is missing or invalid")
        require(not record["processes"] or outcome["dispatch_started"] is True,
                "pre-dispatch attempt claims child processes")
        if record["domain_observation"] is not None:
            reference(root, record["domain_observation"])
        # Domain receipts select the launcher or outcome. Build qualification uses a
        # separately verified record whose bytes the native producer must retain.
        selected_path = record["evidence"]["path"]
        if admission["kind"] in {"functional", "independent-build"} and "build_evidence" in outcome:
            ref = outcome["build_evidence"]
            reference(root / admission["output"], ref)
            selected_path = admission["output"] + "/" + ref["path"]
        selected_paths.add(selected_path)
        elapsed = (timestamp(record["finished_at"]) - timestamp(record["started_at"])).total_seconds()
        if record["processes"]:
            check_processes(root, record["processes"], elapsed, passed=record["status"] == "passed",
                            expected_exits=domain_expected_exits(admission["kind"]))
        else:
            check_pre_dispatch_failure(root, record, admission, outcome)
        if selected_path in selected:
            require(record["status"] == "passed", "selected attempt failed")
            if admission["kind"] == "oci-image":
                output = root / admission["output"]
                image = json_reference(output, outcome["image_record"])
                require([item["id"] for item in record["processes"]] == ["assemble"],
                        "native image lacks its original assembler process")
                assembler = record["processes"][0]
                process = json_reference(root, assembler["receipt"])
                argv = process["command"]
                source = process["working_directory"]
                require(len(argv) == 17 and argv[1:5] == ["-I", "-B", "-S", source + "/scripts/oci_image.py"]
                        and argv[5:8] == ["--source", source, "--base-layout"]
                        and argv[9] == "--package" and argv[11:] == ["--target", outcome["target"],
                            "--source-date-epoch", str(image["source_date_epoch"]), "--output",
                            outcome["custody_root"] + "/image"]
                        and json_reference(root, assembler["log"]) == image
                        and reference(output, process["stdout"]) == reference(root, assembler["log"])
                        and process["stderr"] == outcome["stderr"],
                        "native image does not match the original assembler invocation and output")
                reference(output, outcome["stderr"])
            if head is not None and admission["kind"] in {"functional", "independent-build"}:
                require("build_evidence" in outcome, "selected native build omitted its qualification record")
                check_selected_build(root, admission, outcome, head)
            require(selected[selected_path] in (None, admission["kind"]),
                    "gate selected an attempt of another kind")
        paths.add(attempt["receipt"]["path"])
    require(original_names == set(indexed) == attempt_namespace(root)
            and paths == {"attempts/" + name + "/attempt.json" for name in indexed}
            and journal == attempt_index.file_ref(root, Path(root) / "attempts/index.jsonl")
            and set(indexed) == set(attempt_index.replay(root, head=head, original_root=original_root))
            and set(selected) <= selected_paths,
            "attempt history omitted an on-disk or selected attempt")
    reference(root, journal)


def verify_native_journals(root, journals, selected, anchor_path):
    """Replay every original native journal and bind selected attempts to their host."""
    require(anchor_path is not None, "supply the operator's native journal heads")
    anchor_path = Path(anchor_path).resolve(strict=True)
    require(not anchor_path.is_relative_to(root), "operator journal heads must be outside the bundle")
    anchors = read_json(anchor_path)
    require(isinstance(anchors, list), "operator journal heads must be an array")
    anchored = {}
    for item in anchors:
        exact(item, {"head", "original_root"}, "native journal anchor")
        head = attempt_index.check_head(item["head"])
        require(head["journal_id"] not in anchored, "duplicate native journal anchor")
        attempt_index.original_custody_path(item["original_root"])
        anchored[head["journal_id"]] = item
    indexed = unique(journals, "id", "native journals")
    require(indexed.keys() == anchored.keys() and
            {item["head"]["target"] for item in anchors} == set(PLATFORMS),
            "native journal roster differs from operator heads or required targets")
    namespace = root / "native-attempts"
    require(not namespace.is_symlink() and namespace.is_dir(), "native journal namespace is absent or aliased")

    def census():
        with os.scandir(namespace) as entries:
            names = set()
            for entry in entries:
                require(entry.is_dir(follow_symlinks=False), "native journal namespace contains an unowned entry")
                names.add(entry.name)
            return names

    require(census() == set(anchored), "native journal namespace differs from anchored roster")
    local_selections = {key: {} for key in anchored}
    for path, (kind, target, host) in selected.items():
        parts = PurePosixPath(relative_path(path)).parts
        require(len(parts) >= 3 and parts[0] == "native-attempts" and parts[1] in anchored,
                "selected attempt lies outside anchored native journals")
        head = anchored[parts[1]]["head"]
        require(head["target"] == target and (head["host"] == host or (kind == "oci-image" and host is None)),
                "selected attempt names another host or target")
        local_selections[parts[1]]["/".join(parts[2:])] = kind

    seen_attempts = set()
    for journal_id, item in sorted(indexed.items()):
        exact(item, {"id", "journal"}, "native journal")
        require(item["journal"]["path"] == f"native-attempts/{journal_id}/attempts/index.jsonl",
                "native journal lies outside its permanent namespace")
        reference(root, item["journal"])
        custody = namespace / journal_id
        expected = anchored[journal_id]
        names = attempt_namespace(custody)
        require(seen_attempts.isdisjoint(names), "duplicate native attempt id across journals")
        seen_attempts.update(names)
        retained = [{"id": name, "receipt": attempt_index.file_ref(custody, custody / "attempts" / name / "attempt.json")}
                    for name in sorted(names)]
        verify_attempts(custody, retained, local_selections[journal_id], head=expected["head"],
                        original_root=expected["original_root"])
    require(census() == set(anchored) and read_json(anchor_path) == anchors,
            "native journal roster changed during verification")


def verify(manifest_path, repository, anchor_path=None):
    require(_CLEAN_SOURCE_EXECUTION,
            "final acceptance requires the isolated clean-source CLI bootstrap")
    observations = {}
    token = OBSERVATIONS.set(observations)
    try:
        result = verify_inputs(manifest_path, repository, anchor_path)
        for root, _, ref in tuple(observations.values()):
            reference(root, ref)
        check_clean_source_execution(Path(__file__).resolve(strict=True).parent,
                                     flags=sys.flags, cache_prefix=sys.pycache_prefix,
                                     environment=os.environ, loaded=(),
                                     importers=sys.meta_path)
        return result
    finally:
        OBSERVATIONS.reset(token)


def verify_inputs(manifest_path, repository, anchor_path=None):
    root = manifest_path.parent.resolve(strict=True)
    path = package.owned_file(root, manifest_path.name)
    with path.open("rb") as stream:
        data = stream.read(MAX_JSON_BYTES + 1)
    require(len(data) <= MAX_JSON_BYTES, "manifest exceeds work limit")
    manifest_digest = hashlib.sha256(data).hexdigest()
    reference(root, {"path": path.name, "sha256": manifest_digest, "bytes": len(data)})
    manifest = decode(data)
    exact(manifest, {"schema", "source", "candidates", "gates", "artifacts", "attempts"}, "acceptance manifest")
    require(manifest["schema"] == SCHEMA, "unsupported acceptance manifest schema")
    gates = unique(manifest["gates"], "id", "acceptance gates")
    require(set(gates) == required_gates(), "fixed complete release gate roster is required")
    identity, files, configs = verify_source(root, manifest, repository.resolve(strict=True))
    candidates, binaries = verify_candidates(root, manifest, identity)
    artifacts = verify_artifacts(root, manifest, files, candidates, binaries)
    # Journaled attempt evidence -> the kind of gate that selected it.
    selected = {}
    for gate in gates.values():
        kind, attempt = verify_gate(root, gate, identity, files, configs, binaries, artifacts,
                                    candidates)
        require(attempt not in selected, "two gates selected the same journaled attempt")
        domain = json_reference(root, gate["evidence"])
        selected[attempt] = (kind, gate["id"].split(":", 1)[1], domain["host"]["id"])
    for target, candidate in candidates.items():
        primary = candidate["primary"]
        if target in LINUX:
            image_attempt = selected_oci_outcome(root, target, artifacts, primary)
            require(image_attempt not in selected, "two selections name the same native attempt")
            selected[image_attempt] = ("oci-image", target, None)
        independent = json_reference(root, candidate["independent"])
        for kind, ref, host in (("functional", primary["functional"], primary["host"]),
                                ("independent-build", candidate["independent"], independent["host"])):
            require(ref["path"] not in selected, "two selections name the same native attempt")
            selected[ref["path"]] = (kind, target, host["id"])
    verify_native_journals(root, manifest["attempts"], selected, anchor_path)
    require(verify_source(root, manifest, repository.resolve(strict=True))[0] == identity,
            "frozen source changed during verification")
    return {"schema": SCHEMA, "status": "passed", "manifest_sha256": manifest_digest,
            "identity": identity, "domain_gates": len(gates),
            "native_functional_gates": len(PLATFORMS) * len(functional_gates(1, sys.executable))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--repository", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--journal-heads", type=Path, help="operator-held native journal heads and original roots")
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.manifest.resolve(strict=True), args.repository, args.journal_heads), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError, tarfile.TarError) as error:
        print("Release acceptance rejected: " + str(error), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
