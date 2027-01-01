"""Measure the namespace used by the permanent backup-session witness on its actual device."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import resource
import shutil
import tempfile
import time
import uuid

from verify_release_acceptance import BACKUP_SESSION_FLOOR, exact, require, uint


FILE_SIZES = (0, 1, 4095, 4096, 65536, 65537, 131072, 1 << 20, 2 << 20, 32 << 20)


def check_profile(profile, probe, *, output=None):
    """Reject impossible full cohorts using the retained filesystem measurement.

    Only the launching host can check live capacity. Replay may run on another
    device and binds the original installation through its cold census.
    """
    exact(profile, {"device", "probe_sha256", "directory_policy", "file_allocation_policy",
                    "max_persistent_files", "max_persistent_subdirectories", "complete_interval"},
          "backup session profile")
    require(isinstance(probe, dict) and probe.get("status") == "passed",
            "backup session filesystem probe did not pass")
    device = uint(profile["device"], "profile device")
    unit = uint(probe.get("unit"), "filesystem unit", 1)
    require(uint(probe.get("device"), "probe device") == device, "session profile and probe devices differ")
    interval = profile["complete_interval"]
    require(interval is None or 2 <= uint(interval, "completion interval") <= 256,
            "session completion interval must be between 2 and 256")
    directory, file = profile["directory_policy"], profile["file_allocation_policy"]
    exact(directory, {"extent_bytes", "max_entries"}, "session directory policy")
    exact(file, {"maximum_extra_extent_bytes"}, "session file policy")
    extent = uint(directory["extent_bytes"], "directory extent", 1)
    extra = uint(file["maximum_extra_extent_bytes"], "extra file extent")
    count = uint(probe.get("namespace_entries"), "probed namespace entries")
    require(BACKUP_SESSION_FLOOR + 4 <= uint(directory["max_entries"], "session directory entries") <= count,
            "measured directory cannot hold all sessions and boundary records")
    rows = probe.get("files")
    require(isinstance(rows, list) and len(rows) == len(FILE_SIZES), "incomplete session file probe")
    for row, size in zip(rows, FILE_SIZES, strict=True):
        exact(row, {"allocated", "logical", "excess"}, "session file probe")
        allocated = uint(row["allocated"], "file allocation")
        rounded = (size + unit - 1) // unit * unit
        require(uint(row["logical"], "file size") == size
                and uint(row["excess"], "file excess") == max(0, allocated - rounded),
                "session file allocation measurement differs")
    excess = max(row["excess"] for row in rows)
    require(directory == probe.get("fixture_directory_policy") and file == probe.get("fixture_file_policy")
            and uint(probe.get("max_observed_file_extra"), "measured file excess") == excess
            and extra >= excess and extent >= uint(probe.get("max_observed_directory"), "measured directory"),
            "session policies differ from the measured filesystem")

    # backup_sessions_fs creates a session directory, objects/ and both
    # terminal files even for aborts. The three record-boundary IDs persist
    # beside the cohort under sessions/. Extra objects and stores cost more.
    files = 2 * (BACKUP_SESSION_FLOOR + 3)
    directories = files + 1
    require(uint(profile["max_persistent_files"], "file limit") >= files
            and uint(profile["max_persistent_subdirectories"], "directory limit") >= directories,
            "session namespace cannot retain both terminal files and both directories per session")
    minimum = directories * extent + files * (unit + (extra + unit - 1) // unit * unit)
    # The installed 200 GiB budget protects 1 GiB for maintenance. Backup
    # namespace admission uses DiskWork::Foreground.
    require(minimum <= ((200 - 1) << 30),
            f"permanent session namespace requires at least {minimum} bytes, exceeding the foreground disk budget")
    if output is not None:
        fs = os.statvfs(output)
        require(output.stat().st_dev == device and fs.f_frsize == unit,
                "measure the filesystem hosting the session output")
        require(fs.f_bavail * unit >= minimum and (not fs.f_files or fs.f_favail >= files + directories),
                f"session output needs at least {minimum} available bytes and {files + directories} inodes")


def write(path, value):
    staged = path.with_suffix(".tmp")
    with staged.open("w") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")
        stream.flush()
        os.fsync(stream.fileno())
    staged.replace(path)


def synced_directory_extent(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        before = os.fstat(descriptor).st_blocks * 512
        os.fsync(descriptor)
        return max(before, os.fstat(descriptor).st_blocks * 512)
    finally:
        os.close(descriptor)


def measure(directory, count, unit):
    # The session directory holds UUID names. Its objects directory must
    # also allow a cleanup that crosses the 256-object page boundary.
    sessions = directory / "sessions"
    sessions.mkdir()
    high = synced_directory_extent(sessions)
    for ordinal in range(1, count + 1):
        child = sessions / str(uuid.UUID(int=ordinal))
        child.mkdir()
        high = max(high, sessions.stat().st_blocks * 512)
        if (ordinal & (ordinal - 1)) == 0 or ordinal == count:
            high = max(high, synced_directory_extent(child), synced_directory_extent(sessions))
    one = sessions / str(uuid.UUID(int=1))
    objects = one / "objects"
    objects.mkdir()
    for ordinal in range(1, 306):
        (objects / (str(uuid.UUID(int=ordinal)) + ".kasumi")).touch()
        high = max(high, objects.stat().st_blocks * 512)
    high = max(high, synced_directory_extent(objects), synced_directory_extent(one))
    rows = []
    for size in FILE_SIZES:
        part = one / "part"
        data = os.urandom(min(65536, size))
        with part.open("xb") as stream:
            remaining = size
            while remaining:
                n = min(len(data), remaining)
                stream.write(data[:n])
                remaining -= n
            stream.flush()
            os.fsync(stream.fileno())
        terminal = one / "terminal"
        part.replace(terminal)
        allocated = terminal.stat().st_blocks * 512
        high = max(high, synced_directory_extent(one))
        rounded = (size + unit - 1) // unit * unit
        rows.append(dict(logical=size, allocated=allocated, excess=max(0, allocated - rounded)))
        terminal.unlink()
    return high, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="new directory on the witness filesystem")
    parser.add_argument("--complete-interval", type=int, choices=range(2, 257), metavar="2..256",
                        help="complete every nth original session and abort the others before the two reserved kills")
    args = parser.parse_args()
    output = args.output
    output.mkdir(mode=0o700)
    start = time.monotonic()
    count = BACKUP_SESSION_FLOOR + 8
    fs = os.statvfs(output)
    unit = fs.f_frsize or fs.f_bsize
    receipt = dict(started=datetime.datetime.now(datetime.timezone.utc).isoformat(),
                   host=platform.uname()._asdict(), device=output.stat().st_dev, unit=unit,
                   status="running", namespace_entries=count, free_before=shutil.disk_usage(output).free,
                   limits={k: resource.getrlimit(getattr(resource, "RLIMIT_" + k))
                           for k in ("AS", "CPU", "FSIZE", "NOFILE", "STACK")})
    probe = output / "filesystem-probe.json"
    write(probe, receipt)
    try:
        with tempfile.TemporaryDirectory(dir=output) as private:
            high, rows = measure(Path(private), count, unit)
            excess = max(row["excess"] for row in rows)
            receipt.update(files=rows, max_observed_directory=high, max_observed_file_extra=excess,
                           fixture_directory_policy=dict(extent_bytes=max(16 * unit, 2 * high), max_entries=count),
                           fixture_file_policy=dict(maximum_extra_extent_bytes=max(4 * unit, 2 * excess)))
        receipt["status"] = "passed"
    except BaseException as error:
        receipt.update(status="failed", error=repr(error))
        raise
    finally:
        receipt.update(finished=datetime.datetime.now(datetime.timezone.utc).isoformat(),
                       seconds=time.monotonic() - start, free_after=shutil.disk_usage(output).free)
        write(probe, receipt)
    profile = dict(device=receipt["device"], probe_sha256=hashlib.sha256(probe.read_bytes()).hexdigest(),
                   directory_policy=receipt["fixture_directory_policy"], file_allocation_policy=receipt["fixture_file_policy"],
                   max_persistent_files=1_000_000, max_persistent_subdirectories=216_386,
                   complete_interval=args.complete_interval)
    write(output / "session-profile.json", profile)


if __name__ == "__main__":
    main()
