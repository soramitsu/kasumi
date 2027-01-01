#!/usr/bin/env python3
"""Record and check a dedicated native functional acceptance host."""
import argparse
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys

if __name__ == "__main__":
    # A subsequent independent build rejects even a cache created by its
    # own preflight. Isolated Python also omits the script's directory.
    sys.dont_write_bytecode = True
    scripts = Path(__file__).resolve(strict=True).parent
    if sys.flags.isolated:
        if sys.pycache_prefix is not None or "PYTHONPYCACHEPREFIX" in os.environ:
            raise SystemExit("isolated preflight forbids a redirected Python bytecode cache")
        if any(p.name == "__pycache__" or p.suffix in {".pyc", ".pyo"} or
               (p.suffix == ".py" and p.is_symlink()) for p in scripts.rglob("*")):
            raise SystemExit("isolated preflight requires source-only Python imports")
        sys.path.insert(0, str(scripts))

from release_gate import sha256, write_json

MIN_MEMORY_BYTES = 15 << 30
SCHEMA = 3
ELF_MACHINE = {"x86_64": 62, "aarch64": 183}


def linux_emulation(machine, proc=Path("/proc")):
    """Find evidence that this Linux userland is translated, not native.

    A translated process reports the architecture it emulates, so ``uname``
    alone proves nothing. Two kernel facts do not follow the emulation: the
    kernel's own architecture, and a registered binary-format handler that
    runs this architecture's executables through an interpreter such as
    qemu-user or Rosetta. A native host has no handler for its own format.
    Hardware virtualisation of the same architecture is native and is not
    reported here.
    """
    findings = []
    try:
        kernel = (proc / "sys/kernel/arch").read_text().strip()
    except OSError:
        kernel = None
    if kernel is not None and kernel != machine:
        findings.append("kernel architecture " + kernel + " differs from userland " + machine)
    handlers = proc / "sys/fs/binfmt_misc"
    expected = ELF_MACHINE.get(machine)
    if expected is not None and handlers.is_dir():
        for entry in sorted(handlers.iterdir()):
            if entry.name in ("register", "status") or not entry.is_file():
                continue
            lines = entry.read_text().splitlines()
            fields = dict(line.split(" ", 1) for line in lines if " " in line)
            try:
                magic = bytes.fromhex(fields.get("magic", ""))
                mask = bytes.fromhex(fields.get("mask", "ff" * len(magic)))
            except ValueError:
                raise ValueError("unreadable binary-format handler: " + entry.name) from None
            if (lines[:1] == ["enabled"] and fields.get("offset", "0") == "0" and len(magic) >= 20
                    and len(mask) >= 20 and magic[:4] == b"\x7fELF"
                    and int.from_bytes(magic[18:20], "little")
                    == expected & int.from_bytes(mask[18:20], "little")):
                findings.append("binary-format handler " + entry.name + " runs " + machine
                                + " executables through " + fields.get("interpreter", "an interpreter"))
    return kernel, findings


def linux_effective_memory(physical, membership, root=Path("/sys/fs/cgroup")):
    """Respect the current memory controller and every visible ancestor limit."""
    limits = {}
    for line in membership.splitlines():
        fields = line.split(":", 2)
        if len(fields) != 3:
            raise ValueError("invalid kernel cgroup membership")
        if not fields[1]:
            controller, filename = root, "memory.max"
        elif "memory" in fields[1].split(","):
            controller, filename = root / "memory", "memory.limit_in_bytes"
        else:
            continue
        relative = Path(fields[2])
        if ".." in relative.parts:
            raise ValueError("unresolved kernel cgroup membership")
        directory = controller.joinpath(*[p for p in relative.parts if p not in ("/", ".")])
        while directory.is_relative_to(controller):
            path = directory / filename
            try:
                value = path.read_text().strip()
            except FileNotFoundError:
                value = "max"
            if value != "max":
                ceiling = int(value)
                if ceiling <= 0:
                    raise ValueError("invalid cgroup memory limit")
                limits[str(path)] = ceiling
            if directory == controller:
                break
            directory = directory.parent
    return min([physical, *limits.values()]), limits


def host_target(system, machine):
    return {("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
            ("Linux", "aarch64"): "aarch64-unknown-linux-gnu",
            ("Darwin", "arm64"): "aarch64-apple-darwin"}.get((system, machine))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    if not args.output.is_absolute() or args.output.exists():
        parser.error("an exclusive absolute output file is required")
    system, machine = platform.system(), platform.machine()
    errors = []
    if host_target(system, machine) != args.target:
        errors.append("host architecture does not match the requested native target")
    if sys.version_info < (3, 11):
        errors.append("Python 3.11 or newer is required")
    free = shutil.disk_usage(args.output.parent).free
    if free < 64 << 30:
        errors.append("functional acceptance requires at least 64 GiB free disk")
    translated = None
    emulation = None
    memory = None
    effective_memory = None
    cgroup_limits = {}
    if system == "Linux":
        try:
            kernel, findings = linux_emulation(machine)
            translated = bool(findings)
            emulation = {"kernel_architecture": kernel, "findings": findings}
        except (OSError, ValueError) as error:
            errors.append("native execution could not be verified: " + str(error))
        if translated:
            errors.append("translated execution cannot satisfy the native host gate")
        memory = os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")
        try:
            effective_memory, cgroup_limits = linux_effective_memory(
                memory, Path("/proc/self/cgroup").read_text())
        except (OSError, ValueError) as error:
            errors.append("effective cgroup memory could not be verified: " + str(error))
    if system == "Darwin":
        memory = int(subprocess.check_output(["sysctl", "-n", "hw.memsize"], text=True))
        effective_memory = memory
        result = subprocess.run(["sysctl", "-n", "sysctl.proc_translated"],
                                capture_output=True, text=True, check=False)
        translated = result.stdout.strip() == "1"
        if translated:
            errors.append("translated execution cannot satisfy the native host gate")
    # The complete debug workspace can concurrently link multiple large test
    # executables. A 7 GiB container hit a verified OOM kill on d403c55.
    # Leave room for kernel reservations within a provisioned 16 GiB host.
    if effective_memory is None or effective_memory < MIN_MEMORY_BYTES:
        errors.append("functional acceptance requires at least 15 GiB effective memory")
    versions = {}
    for name in ("git", "cc", "cmake", "rustup", "docker"):
        executable = shutil.which(name)
        if executable:
            result = subprocess.run([executable, "--version"], capture_output=True,
                                    text=True, timeout=10, check=False)
            versions[name] = {"executable": executable, "exit_code": result.returncode,
                              "stdout": result.stdout, "stderr": result.stderr}
    record = {"schema": SCHEMA, "os": system, "system": platform.platform(), "machine": machine,
              "requested_target": args.target, "cpu_count": os.cpu_count(),
              "free_disk_bytes": free, "memory_bytes": memory, "python": sys.version,
              "effective_memory_bytes": effective_memory, "cgroup_limits": cgroup_limits,
              "python_executable_sha256": sha256(sys.executable),
              "tools": versions,
              "ci": {name: os.environ.get(name) for name in
                     ("GITHUB_SHA", "GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT", "RUNNER_NAME", "RUNNER_ARCH")},
              "translated": translated, "emulation": emulation, "errors": errors,
              "scope": "functional host preflight; capacity and endurance require separate resource admission"}
    write_json(args.output, record)
    if errors:
        raise SystemExit("; ".join(errors))
    print("Native functional acceptance host recorded")


if __name__ == "__main__":
    main()
