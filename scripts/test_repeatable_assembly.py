"""Actual synthetic-process counterexamples; these are not native release evidence."""
import copy
import json
import os
import shutil
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import assembly_inputs
import repeatable_assembly as assembly
from release_gate import inventory, sha256, write_json


class AssemblyCustodyTests(unittest.TestCase):
    def test_retained_operator_inputs_are_private_with_an_ordinary_umask(self):
        policy = self.root / "policy.json"
        policy.write_bytes(b"{}")
        previous = os.umask(0o022)
        try:
            item = assembly.retain(self.custody, policy)
            self.assertEqual(item, assembly.retain(self.custody, policy))
        finally:
            os.umask(previous)
        retained = self.custody / item["path"]
        self.assertEqual(retained.stat().st_mode & 0o777, 0o600)
        self.assertEqual(retained.read_bytes(), policy.read_bytes())

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="repeatable-assembly-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve(strict=True)
        self.source = self.root / "source"
        (self.source / "scripts").mkdir(parents=True)
        self.program = self.source / "scripts/package_release.py"
        self.program.write_text("import argparse\nfrom pathlib import Path\n"
                                "p=argparse.ArgumentParser()\n"
                                "p.add_argument('--output')\np.add_argument('--evidence')\n"
                                "p.add_argument('--native-inputs')\na=p.parse_args()\n"
                                "o=Path(a.output);o.mkdir()\n"
                                "(o/'synthetic.tar.gz').write_bytes(b'fixed synthetic artifact')\n"
                                "print('original synthetic packager output')\n")
        self.inputs = {"tools": {"python": {"path": str(Path(sys.executable).resolve())}}}
        self.environment = {"PATH": "/usr/bin:/bin", "TMPDIR": str(self.root), "PYTHONDONTWRITEBYTECODE": "1"}
        self.evidence = self.root / "evidence"
        self.evidence.mkdir()
        self.custody = self.root / "custody"
        self.custody.mkdir()
        self.declaration = str(self.root / "inputs.json")
        self.selected = [self.inputs["tools"]["python"]["path"], "-B", "-S", "-c", "print('original stdout')"]

    def execute(self):
        observed = []
        result = assembly.execute_pair(self.custody, self.inputs, str(self.source), str(self.evidence),
                                       self.declaration, self.environment,
                                       lambda value: observed.append(copy.deepcopy(value)))
        return result, observed

    def test_packager_dispatch_requires_isolated_source_only_python(self):
        selected = assembly.command(self.inputs, str(self.source), str(self.evidence),
                                    str(self.root / "output"), self.declaration)
        self.assertEqual(selected[1:4], ["-I", "-B", "-S"])
        self.assertEqual(selected[4], str(self.program))

    def test_two_actual_invocations_have_distinct_groups_and_equal_artifacts(self):
        result, observed = self.execute()
        self.assertEqual([item["id"] for item in result], ["assembly-a", "assembly-b"])
        self.assertEqual(len(observed), 4)
        groups = set()
        for item in result:
            receipt = assembly.read(assembly.check_ref(self.custody, item["process"]["receipt"]))
            groups.add(receipt["process_group"])
            self.assertEqual(receipt["cleanup"]["after"], [])
            self.assertEqual(receipt["cleanup"]["signals"], [])
            self.assertTrue(receipt["outputs_stable"])
            self.assertIn(b"original synthetic packager output", assembly.check_ref(self.custody, item["process"]["stdout"]).read_bytes())
            self.assertEqual(receipt["command"], assembly.command(self.inputs, str(self.source), str(self.evidence),
                             item["output_root"], self.declaration))
        self.assertEqual(len(groups), 2)
        self.assertNotEqual(result[0]["output_root"], result[1]["output_root"])
        self.assertEqual(result[0]["outputs"], result[1]["outputs"])

    def test_failed_second_invocation_preserves_first_original_failure_and_never_retries(self):
        # A temporary directory such as repeatable-assembly-b... must not
        # trigger the injected failure on the first invocation.
        self.custody = self.custody / "assembly-b-output"
        self.custody.mkdir()
        with self.program.open("a") as output:
            output.write("import sys\nif o.name == 'assembly-b-output':\n"
                         " print('second failed', file=sys.stderr)\n sys.exit(7)\n")
        observed = []
        with self.assertRaisesRegex(ValueError, "exact drained"):
            assembly.execute_pair(self.custody, self.inputs, str(self.source), str(self.evidence),
                                  self.declaration, self.environment,
                                  lambda value: observed.append(copy.deepcopy(value)))
        self.assertEqual(len(observed[-1]), 2)
        first, second = observed[-1]
        self.assertEqual([first["id"], second["id"]], ["assembly-a", "assembly-b"])
        self.assertEqual(first["outputs"], inventory(Path(first["output_root"])))
        self.assertTrue(first["outputs"])
        self.assertIsNone(second["outputs"])
        process = assembly.read(assembly.check_ref(self.custody, second["process"]["receipt"]))
        self.assertEqual(process["process_exit_code"], 7)
        self.assertTrue(process["cleanup"]["drained"])
        self.assertIn(b"second failed", assembly.check_ref(self.custody, second["process"]["stderr"]).read_bytes())
        before = inventory(self.custody)
        with self.assertRaisesRegex(ValueError, "independently fresh"):
            self.execute()
        self.assertEqual(inventory(self.custody), before)

    def test_preexisting_output_never_dispatches_or_overwrites(self):
        output = self.custody / "assembly-a-output"
        output.mkdir()
        (output / "prior").write_bytes(b"retained previous attempt")
        before = inventory(self.custody)
        with self.assertRaisesRegex(ValueError, "independently fresh"):
            self.execute()
        self.assertEqual(inventory(self.custody), before)
        self.assertFalse((self.custody / "assembly-a").exists())

    def test_timeout_retains_actual_terminal_child_and_rejects_success(self):
        command = self.selected[:-1] + ["import time; print('started', flush=True); time.sleep(30)"]
        # The deadline includes spawn. Observe the actual child before exercising
        # timeout cleanup, even if the scheduler delays its first instruction.
        def observe_start(record):
            if record["status"] == "running" and record["process_group"] is not None:
                output = self.custody / "timeout/stdout.log"
                deadline = time.monotonic() + 10
                while b"started" not in output.read_bytes():
                    self.assertLess(time.monotonic(), deadline, "child did not reach its startup marker")
                    time.sleep(.01)

        item = assembly.run_owned(self.custody, "timeout", command, str(self.source), self.environment,
                                  .2, observe_process=observe_start)
        process = assembly.read(assembly.check_ref(self.custody, item["receipt"]))
        self.assertTrue(process["timed_out"])
        self.assertIsNone(process["error"])
        self.assertEqual(process["exit_code"], 124)
        # The record says whether a census failed or a member survived.
        self.assertTrue(process["cleanup"]["drained"], process["cleanup"])
        self.assertIn("SIGTERM", process["cleanup"]["signals"])
        self.assertIn(b"started", assembly.check_ref(self.custody, item["stdout"]).read_bytes())
        with self.assertRaisesRegex(ValueError, "exact drained"):
            assembly.check_owned(self.custody, item, command, str(self.source), .2)

    def test_changed_command_cwd_tool_deadline_output_and_drain_are_rejected(self):
        changes = {
            "command": lambda p: p.update(command=[p["command"][0], "--version"]),
            "command-zero": lambda p: p["command"].__setitem__(0, "/usr/bin/true"),
            "cwd": lambda p: p.update(working_directory=str(self.root)),
            "tool": lambda p: p["executable"].update(sha256="a" * 64),
            "deadline": lambda p: p.update(timeout_seconds=99),
            "output": lambda p: p["stdout"].update(sha256="a" * 64),
            "drain": lambda p: p["cleanup"].update(drained=False),
        }
        for name, change in changes.items():
            with self.subTest(name=name):
                item = assembly.run_owned(self.custody, name, self.selected, str(self.source), self.environment, 10)
                path = assembly.check_ref(self.custody, item["receipt"])
                process = assembly.read(path)
                change(process)
                write_json(path, process)
                item["receipt"] = assembly.ref(self.custody, path)
                with self.assertRaises(ValueError):
                    assembly.check_owned(self.custody, item, self.selected, str(self.source), 10)

    def test_owned_runner_rejects_a_dispatch_identity_changed_after_preflight(self):
        original = assembly.gate_process.run

        def substituted(*args, **kwargs):
            receipt = original(*args, **kwargs)
            receipt["executable"]["sha256"] = "0" * 64
            return receipt

        with patch.object(assembly.gate_process, "run", substituted):
            with self.assertRaisesRegex(ValueError, "dispatch differs"):
                assembly.run_owned(self.custody, "changed-dispatch", self.selected,
                                   str(self.source), self.environment, 10)
        retained = assembly.read(self.custody / "changed-dispatch/process.json")
        self.assertEqual(retained["command"][0], self.selected[0])
        self.assertEqual(retained["executable"]["sha256"], "0" * 64)

    def test_owned_verifier_rejects_a_rehashed_substitute_executable(self):
        item = assembly.run_owned(self.custody, "substitute-executable", self.selected,
                                  str(self.source), self.environment, 10)
        replacement = self.custody / "different-executable"
        replacement.write_bytes(b"synthetic substitute; never executed\n")
        item["executable"] = assembly.ref(self.custody, replacement)
        with self.assertRaisesRegex(ValueError, "executable is unbound"):
            assembly.check_owned(self.custody, item, self.selected, str(self.source), 10)

    def test_rehashed_substitute_stdout_does_not_belong_to_original_process(self):
        item = assembly.run_owned(self.custody, "substitution", self.selected, str(self.source), self.environment, 10)
        output = assembly.check_ref(self.custody, item["stdout"])
        output.write_bytes(b"replaced with a claimed pass")
        item["stdout"] = assembly.ref(self.custody, output)
        with self.assertRaisesRegex(ValueError, "original process output"):
            assembly.check_owned(self.custody, item, self.selected, str(self.source), 10)

    def test_arbitrary_copied_archive_and_opaque_pass_do_not_establish_repeat_assembly(self):
        (self.custody / "one.tar.gz").write_bytes(b"same bytes")
        (self.custody / "two.tar.gz").write_bytes(b"same bytes")
        attempt = self.custody / "attempt.json"
        write_json(attempt, {"schema": assembly.SCHEMA, "status": "passed", "report": "two equal archives"})
        with self.assertRaisesRegex(ValueError, "fields differ"):
            assembly.verify(self.custody, assembly.ref(self.custody, attempt))

    def test_declaration_and_inputs_reject_symlinks_and_unbound_python_imports(self):
        linked = self.root / "linked.py"
        linked.symlink_to(self.program)
        with self.assertRaisesRegex(ValueError, "canonical"):
            assembly_inputs.file_identity(linked)
        with self.assertRaisesRegex(ValueError, "unbound module"):
            assembly_inputs.consumed({"roots": {"cargo-registry": str(self.root)}}, self.source,
                                    {"packages": []}, {})

    def test_metadata_dependency_outside_declared_registry_is_rejected(self):
        foreign = self.root / "foreign"
        foreign.mkdir()
        (foreign / "Cargo.toml").write_text('[package]\nname="outside"\n')
        with self.assertRaisesRegex(ValueError, "undeclared package root"):
            assembly_inputs.consumed({"roots": {"cargo-registry": str(self.root / "registry")}}, self.source,
                                    {"packages": [{"manifest_path": str(foreign / "Cargo.toml")}]}, {})

    def test_environment_excludes_ambient_overrides_and_selects_exact_rustc(self):
        inputs = {"tools": {"cargo": {"path": "/native/bin/cargo"}, "rustc": {"path": "/native/bin/rustc"}},
                  "cargo_home": "/owned/cargo-home"}
        environment = assembly_inputs.environment(inputs, self.root)
        self.assertEqual(environment["RUSTC"], "/native/bin/rustc")
        self.assertNotIn("RUSTC_WRAPPER", environment)
        self.assertNotIn("PYTHONPATH", environment)
        self.assertNotIn("RUSTUP_TOOLCHAIN", environment)
        self.assertEqual(environment["CARGO_NET_OFFLINE"], "true")
        self.assertEqual(assembly.probe_commands({"tools": {k: {"path": "/native/bin/" + k}
                                                          for k in assembly_inputs.TOOLS}})["cargo-version"],
                         ["/native/bin/cargo", "-Vv"])

    def test_exact_native_version_host_and_complete_probe_roster_are_required(self):
        target = "aarch64-apple-darwin"
        inputs = {"target": target, "tools": {name: {"path": "/native/bin/" + name}
                                           for name in assembly_inputs.TOOLS}}
        probes = []
        outputs = {"cargo-version": "cargo 1.97.1 (commit 2026-09-01)\nhost: " + target + "\n",
                   "rustc-version": "rustc 1.97.1 (commit 2026-09-01)\nhost: " + target + "\n",
                   "python-version": "Python 3.12.0\n"}
        for name, data in outputs.items():
            path = self.custody / (name + ".log")
            path.write_text(data)
            probes.append({"id": name, "stdout": assembly.ref(self.custody, path)})
        assembly.check_probe_outputs(self.custody, probes, inputs)
        for name, replacement in (("cargo-version", outputs["cargo-version"].replace("1.97.1", "1.96.0")),
                                  ("rustc-version", outputs["rustc-version"].replace(target, "x86_64-unknown-linux-gnu")),
                                  ("python-version", "Python 3.10.0\n")):
            with self.subTest(name=name):
                changed = copy.deepcopy(probes)
                path = self.custody / (name + "-changed.log")
                path.write_text(replacement)
                next(item for item in changed if item["id"] == name)["stdout"] = assembly.ref(self.custody, path)
                with self.assertRaises(ValueError):
                    assembly.check_probe_outputs(self.custody, changed, inputs)
        with self.assertRaisesRegex(ValueError, "roster"):
            assembly.check_probe_outputs(self.custody, probes[:-1], inputs)

    def test_input_snapshot_requires_direct_tools_host_evidence_and_unchanged_hashes(self):
        native = self.root / "native"
        (native / "bin").mkdir(parents=True)
        python = self.root / "runtime"
        python.mkdir()
        (python / "stdlib.py").write_bytes(b"synthetic library")
        cargo_home = self.root / "cargo-home"
        (cargo_home / "registry").mkdir(parents=True)
        (cargo_home / "registry/cache").mkdir()
        (cargo_home / "registry/cache/crate").write_bytes(b"synthetic crate")
        tools = {}
        for name in assembly_inputs.TOOLS:
            path = native / "bin" / name
            path.write_bytes(b"synthetic executable declaration, never executed")
            path.chmod(0o755)
            tools[name] = {"path": str(path), "sha256": sha256(path)}
        host = self.root / "host-library"
        host.write_bytes(b"synthetic native dependency declaration")
        evidence = self.root / "host-inventory"
        evidence.write_bytes(b"unit fixture only, never native acceptance evidence")
        inputs = {"schema": assembly_inputs.SCHEMA, "target": "aarch64-apple-darwin", "tools": tools,
                  "roots": {"python-runtime": str(python), "rust-sysroot": str(native),
                            "cargo-registry": str(cargo_home / "registry")}, "cargo_home": str(cargo_home),
                  "host_files": [{"path": str(host), "sha256": sha256(host)}],
                  "host_inventory": {"path": str(evidence), "sha256": sha256(evidence)}}
        observed = assembly_inputs.observe(inputs)
        self.assertIn(str(python / "stdlib.py"), observed)
        self.assertIn(str(host), observed)
        for changed in ("wrapper", "host-empty", "hash", "configuration"):
            with self.subTest(changed=changed):
                value = copy.deepcopy(inputs)
                if changed == "wrapper":
                    value["tools"]["cargo"] = value["tools"]["python"]
                elif changed == "host-empty":
                    value["host_files"] = []
                elif changed == "hash":
                    value["host_files"][0]["sha256"] = "0" * 64
                else:
                    (cargo_home / "config.toml").write_text('[build]\nrustc-wrapper="unbound"\n')
                with self.assertRaises(ValueError):
                    assembly_inputs.observe(value)

    def test_frozen_roster_rejects_omitted_transitive_inputs_and_unrelated_blobs(self):
        functional = {"python_executable": {"artifact": "tools/python"}, "gates": [
            {"name": "format", "log": "format.log", "process": "format-process.json",
             "resources": "format-resources.json"},
            {"name": "production", "log": "production.log", "process": "production-process.json",
             "resources": "production-resources.json", "executables": {"release/kasumid": {}}},
        ]}
        source_files = {"Cargo.lock": {}, ".cargo/config.toml": {}}
        production = functional["gates"][1]
        expected = {"evidence.json", "source-files.json", "source.tar", "tools/python",
                    "format.log", "format-process.json", "format-resources.json",
                    "production.log", "production-process.json", "production-resources.json",
                    "target/release/kasumid", "source/Cargo.lock", "source/.cargo/config.toml"}
        frozen = {name: {} for name in expected}
        assembly.check_frozen_input_roster(frozen, functional, production, source_files)
        for missing in ("format.log", "format-process.json", "format-resources.json",
                        "target/release/kasumid", "source/.cargo/config.toml", "tools/python", "source.tar"):
            with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, "frozen input roster differs"):
                assembly.check_frozen_input_roster({name: {} for name in expected - {missing}},
                                                   functional, production, source_files)
        with self.assertRaisesRegex(ValueError, "frozen input roster differs"):
            assembly.check_frozen_input_roster({**frozen, "target/debug/unrelated": {}},
                                               functional, production, source_files)

    def test_documented_frozen_dispatch_binds_imports_and_rejects_checkout_dispatch(self):
        docs = Path(__file__).resolve().parents[1] / "docs/release-artifacts.md"
        documented = docs.read_text()
        self.assertIn("python3 -I -B -S /absolute/evidence/final-functional/source/scripts/run_repeatable_assembly_owned.py", documented)
        self.assertNotIn("python3 -B -S /absolute/evidence/final-functional/source/scripts/repeatable_assembly.py", documented)
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/release-candidate.yml").read_text()
        self.assertEqual(workflow.count("source/scripts/run_repeatable_assembly_owned.py"), 2)
        self.assertNotIn("source/scripts/repeatable_assembly.py", workflow)
        self.assertIn("--output /evidence/repeatable-assembly", workflow)
        self.assertIn('--output "$KASUMI_RUN/repeatable-assembly"', workflow)
        self.assertIn("${{ runner.temp }}/${{ env.KASUMI_RUN_NAME }}/repeatable-assembly/**", workflow)
        source_scripts = Path(__file__).resolve().parent
        # Actual subprocesses import identical module bytes from two locations.
        # Only the declared frozen source is admissible. No native tool or Cargo
        # process is run, and these are not full candidate assembly fixtures.
        checkout = self.root / "checkout"
        frozen = self.root / "frozen-source"
        for directory in (checkout, frozen):
            scripts = directory / "scripts"
            scripts.mkdir(parents=True)
            for name in ("run_repeatable_assembly_owned.py", "repeatable_assembly.py", "assembly_inputs.py",
                         "package_release.py", "release_gate.py", "gate_process.py",
                         "verify_release_acceptance.py", "attempt_index.py"):
                if (source_scripts / name).exists():
                    original = source_scripts / name
                else:
                    original = Path(assembly.gate_process.__file__).parent / name
                shutil.copyfile(original, scripts / name)
            (scripts / "probe.py").write_text(
                "from pathlib import Path\nimport sys\nimport run_repeatable_assembly_owned, repeatable_assembly, assembly_inputs\n"
                "source=Path(sys.argv[1]).resolve()\n"
                "runtime=Path(sys.base_prefix).resolve()\nfiles={}\n"
                "for module in tuple(sys.modules.values()):\n"
                " name=getattr(module, '__file__', None)\n"
                " if name and not name.startswith('<'):\n"
                "  path=Path(name).resolve()\n"
                "  if path.is_relative_to(runtime):files[str(path)]=assembly_inputs.file_identity(path)\n"
                "assembly_inputs.consumed({'roots': {}}, source, {'packages': []}, files)\n"
                "print('frozen dispatch bound before any native child')\n")
        for directory, passes in ((frozen, True), (checkout, False)):
            command = [self.inputs["tools"]["python"]["path"], "-B", "-S", str(directory / "scripts/probe.py"), str(frozen)]
            item = assembly.run_owned(self.custody, directory.name, command, str(checkout), self.environment, 10)
            process = assembly.read(assembly.check_ref(self.custody, item["receipt"]))
            self.assertEqual(process["exit_code"] == 0, passes)
            self.assertTrue(process["cleanup"]["drained"])
            if passes:
                self.assertIn(b"bound before any native child", assembly.check_ref(self.custody, item["stdout"]).read_bytes())
            else:
                self.assertIn(b"Python imported unbound module", assembly.check_ref(self.custody, item["stderr"]).read_bytes())


if __name__ == "__main__":
    unittest.main()
