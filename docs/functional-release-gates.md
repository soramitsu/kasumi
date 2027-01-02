# Frozen functional release gates

Run the functional checks from a committed checkout with Python 3.11 or newer and
the pinned Rust toolchain installed. Use a new output directory outside the checkout:

```sh
python3 scripts/release_gate.py \
  --output /absolute/evidence/kasumi-functional-run-001 \
  --execution-description 'macOS ARM64 native execution' \
  --jobs 2
```

For a release candidate, run the primary build under the native host's attempt
journal. Set `custody` to an existing absolute evidence directory outside the
checkout. Use the host ID from the reservation, the actual native target and
an unused attempt ID. Preserve the same journal for subsequent attempts on
that host.

```sh
python3 -B scripts/attempt_index.py create --root "$custody" \
  --journal-id "$journal_id" --host "$host_id" --target "$target"
python3 -B scripts/release_gate.py --repository "$checkout" \
  --output "$custody/$attempt_id" --attempt-root "$custody" \
  --attempt-id "$attempt_id" --execution-description "$execution" --jobs 2
python3 -B scripts/attempt_index.py head --root "$custody"
```

The journal records admission before dispatch. Keep the original
`attempts/` directory and the attempt's `evidence.json`, `outcome.json`,
`runner/`, `tools/`, source, compiler products and gate receipts. The
operator retains the journal head and original absolute custody path separately
from the transferred evidence. Each retry gets a new attempt ID and directory.

The runner archives the exact commit and extracts only regular files and
directories into an exclusive source directory. Builds use a new target directory.
It checks formatting, Python tests, vendored dependency patches and upstream
tests, the complete workspace (all targets and a separate documentation-test
gate), strict Clippy, the production dependency feature
graph and production binaries. Production graphs containing Kasumi fixture
features fail. The production gate must report all three executable targets.

Each functional gate has its own process group and an original four-hour timeout.
Use `--gate-timeout-seconds` to set an explicit per-gate timeout between one second
and 24 hours; the chosen value is recorded before dispatch. Silent output does
not suspend that deadline. Timeout, SIGINT and SIGTERM trigger owned-group
cleanup. A surviving child after its leader exits makes the gate fail, even if
cleanup succeeds. Uncertain cleanup or cancellation stops further dispatch.
Process receipts retain the original command, group, timeout, signals and exact
terminal membership observations. A SIGKILL of the runner cannot run cleanup;
inspect its retained group in the enclosing environment before another run.
If process inspection fails, the runner still attempts termination of its
original group and records uncertainty. It does not parse a potentially growing
log or hash potentially changing executables until ownership has drained.

`evidence.json` records individual exit codes, raw log hashes and the executable
hashes reported by Cargo immediately after each gate. Failed checks remain in the
record and later independent checks still run. A crash or interruption leaves a
running or interrupted record, which cannot be interpreted as a pass. Source
content, added files and executable permission changes invalidate the run. The
archive, its file inventory, Cargo.lock hash, raw logs, target files and earlier
failed runs are retained. Never reuse or manually edit an evidence directory.
Packaging requires matching successful process receipts with no survivors,
forced termination, missing observations or cleanup errors. Earlier evidence
without these records remains historical and cannot satisfy this contract.
The executing release runner and process helper must match the archived source
before any gate dispatch. Their recorded hashes also form part of packaging
verification, including when `--repository` names a different checkout.

This runner establishes functional results for its recorded inputs and host
execution description. It does not establish a hermetic or bit-for-bit reproducible
compiler environment; the installed compiler, system linker, dependency cache and
host still require the release workflow's pinned platform provenance. It does not
run the live OpenBao/MinIO gates, real 3 GiB capacity workloads, recovery drills,
performance matrix, or the 24-hour HA soak. A functional pass does not complete
production acceptance. Bind those separate results and their actual configurations
to the same final source and executable hashes before publishing release artifacts.

## Host restart during a functional gate

An interrupted attempt counts as a failure. Keep the original admission,
logs and process records, including any earlier failing gates. Never resume
the attempt. Give a retry a fresh ID and output directory.

If a reboot left both the functional runner and one active gate marked
`running`, stop all journal writers on the original host. Use the latest
independently retained head for that journal, including later admissions.
Check the original output in place. The command reads the native boot time
from `kern.boottime` on macOS or `/proc/stat` on Linux.

~~~sh
python3 -IBS scripts/attempt_index.py interrupt-after-reboot \
  --root "$custody" --attempt-id "$attempt_id" --expected-head "$head_file" --check
~~~

Review the boot observation and the interrupted gate. If they match the
incident, repeat the command without `--check`. Retain the new head separately
alongside the old one. The command creates an outcome and an interrupted
receipt and appends one terminal row under the journal lock. It leaves the
process observations unchanged. Completion times, exit codes and cleanup for
the two unfinished processes remain unknown. No product from the run can
qualify. This procedure does not resolve a missing admission, a torn write,
an unexplained lost process or an interruption on the current boot.
