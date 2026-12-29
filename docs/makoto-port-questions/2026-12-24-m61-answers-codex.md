**Verdict — milestone 61 looks sound for valid, retained tables, with qualifications on the proof and benchmark claims.** I found no incorrect public kernel, observable reversal of error order, or production switch back to the Rust joint table. The strongest finding is that two benchmark cases measure a different operation from their names.

This was a read-only review. I ran no builds, tests, benchmarks or verification scripts. The proposed mutations and performance diagnosis are predictions.

### 1. Contracts — All 13 public kernels specify decisions and resulting values. One private helper has an incomplete contract.

- `makoto/joint/src/joint.spec.mkt:67–71,95–101,160–165,295–300` specify placement, loading and row movement.
- Lines `435–449,528–548,602–611` specify counts, totals, ranks, status codes and unchanged words. Lines `684–693,845–848,1542–1550` specify all accumulated words, returned masks, bins and matched totals.
- **Private `copy` is the exception.** `joint.mkt:48–52` permits corrupting any subsequent row. `load` overwrites that suffix at `85–102`, so this does not invalidate the public result.
- The binding supplies the insertion rank (`src/joint_counts/makoto.rs:244–259`). An incorrectly chosen rank can satisfy `add`'s contract.

**Rerun** — Mutate `copy` to overwrite the following row, then separately corrupt an earlier row. Verify which proof rejects each. Independently recompute ranks after slot reuse.

### 2. Lean — Substantial conditional proofs over handwritten transcriptions, with no mechanically checked translation.

- `joint_table.py:306–313,396–425,687–689` checks names, definitions and statement digests. `makoto_package.py:237–246` pins package sources and generated output. Neither establishes semantic correspondence.
- `JointTable.lean:27–44` even omits the no-change clauses on rejected loads, opens and closes, and the preserved tail of a successful close.
- `JointTable.lean:140–150,255–257,284–288` assumes valid joined counts, supplied class totals, bounds and room for additions. `Holds` excludes ranks.
- `JointFold.lean:129–133,519–546,621–624` assumes prior ranking, correct insertion position, dictionary agreement, valid masks and one Rust visit per selected bit. `426–432` models cancellation by a remaining-check budget.
- The trusted release, access safety, compiler and ABI boundaries are acknowledged in `verification/lean/README.md:1183–1199`. The actual join, lookup, mask construction and candidate limits remain outside the proof.

**Rerun** — Reproduce generated files and audit Lean, then compare actual binding transitions against independently computed states. A mechanically checked correspondence would require additional work beyond replaying these proofs.

### 3. Benchmark — Fair for steady-state operations, with a material new-class measurement error.

The ordinary comparator uses the actual `JointCounts` methods selected by a feature-off build (`joint_counts.rs:423–436`, `joint_counts/table.rs:9–43`). The port pays for totals and ranks during timed updates, and published cases include copying and binding (`makoto/bench.rs:169–209,296–321`, `makoto.rs:236–275`).

**The overlooked problem is preflight mutation.** `paired_bench.rs:530–542` runs the comparison before timing on the same state. `bench.rs:259–271` alternates insertion and removal of the same new class. Both implementations retain its key at zero (`joint_counts.rs:235–257,283–293`, `makoto.rs:285–305,329–338`).

Consequently, batch `new_class` and `class_to_new` measure **reactivation**, skipping first placement and key allocation. The reported 1,499 versus 1,112 instructions (`joint-shipping.txt:751`) describe that warmed operation. Published cases genuinely introduce the key.

Other qualifications:

- Test dispatch and the extra cancellation flag remain (`paired.rs:51–80,94–97`, `cancellation.rs:34–47`). The final library-check campaign stopped after one process (`joint-load.txt:12`).
- The fold benchmark consumes only `matched` and two bins (`bench.rs:114–115`), leaving potential optimization differences.

**Rerun** — Compare separate final feature-off/on release libraries, consume every bin, distinguish fresh keys from reactivation, and time complete private batches through their final `bind_order`.

### 4. Visit order — No observable difference for identical poll outcomes, but literal poll placement differs.

Rust extracts and clears its lowest bit **before** polling (`joint_counts.rs:395–398`). Makoto polls **before** choosing its highest bit (`makoto.rs:429–433,445–448`).

Both normalize operands in input order, retain partial sums privately, and check excluded candidates before matched candidates after folding (`joint_counts.rs:359–419`, `makoto.rs:392–466`). The consumer sees completed bins in dictionary order and reserves workspace afterward (`group_counts.rs:708–728,897–911`).

The sequence evidence is weaker than advertised. `joint-sequences.sh:14,22,46–51` normalizes caller filenames. `tests/joint/mod.rs:51–57,285–298` records peak increases, sorts output and reduces errors to messages. It cannot establish identical poll locations, output ordering or every internal reservation.

**Rerun** — Record phase-tagged polls, raw ordered responses, error codes, every reserve/release and candidate check. Measure maximum inter-poll latency and the final-poll-to-limit interval separately.

### 5. Class-move slowdown — The leading hypothesis is a dependent memory access across the C call.

`makoto.rs:55–71,96–102,236–241` constructs a temporary pointer-and-length descriptor and passes its address. `joint.c:532–572,578–619` reloads that descriptor, derives cell addresses, checks counts and totals, and performs four stores.

That creates a potential stack store-to-load dependency followed by indexed loads, with lost inlining and possible register spills. The same-layout Rust directly accesses the row (`bench/improved.rs:35–45`). The fixture guarantees live classes (`makoto/tests.rs:11–16`), excluding rank maintenance on this path.

Two corrections to the report:

- The C source **does** contain modulo guards at `joint.c:569,593,606,610`. Valid inputs avoid their division arms. The report's machine-code observation is plausible.
- Saved P-core measurements show **+32 instructions against current Rust and +50 against same-layout Rust** (`joint-shipping.txt:505,507,717,720`).

**Rerun** — Compare inline Rust, out-of-line Rust with identical checks, current C, and C receiving pointer and length directly. Inspect caller and callee assembly, cycles, load stalls, branch misses and slow-path frequency. The exact cause remains unmeasured.

### 6. Production fallback — No hidden reference-table fallback found. The call test has meaningful blind spots.

Production fixes `Kept` to `JointTable` (`joint_counts.rs:423–436`). The Rust join is intentional (`makoto.rs:155–182`), and a refused `shift` proceeds through compiled remove/add (`236–242`).

However, the ordinary planner can discard computed joint counts and use classification or documents (`group_counts.rs:744–769`, `lib.rs:1668–1724`). A concrete `DeferredDocuments` case already exists in `group_counts/request_queries.rs:28–44,125–142`. The claim that matching grouped queries never read documents needs qualification.

`tests/joint_calls.rs:213–222,266–292` verifies selected C calls, discards some query logs, and cannot establish execution of the four inline kernels or consumption of every returned result.

**Rerun** — Instrument actual library kernels and perturb their outputs individually. Exercise ready, deferred, limited, dropped and rebuilt tables, including queries after writes.

### 7. Source check — Three consequential edits I expect it to accept

| Hostile edit | Why it matters and why I expect acceptance |
|---|---|
| Remove `disk_ids.is_none()` from `src/lib.rs:1055` | An external selection could incorrectly use the full resident table. `execute_in` is absent from `joint_table.py:239–280`. The existing functional test at `joint_counts/tests.rs:282–359` should expose this. |
| Change `>` to `>=` at `src/structured.rs:1383` | Rejects a legal 256-element `IN` or `NIN`. `joint_table.py:326` pins the constant, while `plan_condition`'s body is unpinned. |
| Change the measured pair to `[&control, &rust]` at `src/paired_bench.rs:441` | Times Rust against itself while the preflight still compares implementations. `makoto_package.py:1101–1129` pins the selector and `compare_inputs`, but omits `measure`. |

The distinction between whole-function digests and header-only coverage is visible in `makoto_package.py:594–622,635–660`. Incidentally, `joint_calls.rs` itself **is** pinned through the shared helper at `103,307–308`.

**Rerun** — Apply each mutation independently to a frozen copy and record source-check acceptance separately from functional-test detection.

---

**One additional correction.** The milestone says the comparison against a fresh table and documents runs after each of 3,600 changes (`docs/makoto-port.md:1189–1190`). The two maintained forms are compared after each update, but `compare_sums` runs every sixtieth change (`makoto/tests.rs:97–103,414–416`). That is **60 checkpoints**, not 3,600.

I would prioritize correcting the benchmark interpretation, testing the three source-check gaps, and strengthening the production-path evidence. The existing mathematical work remains valuable within its stated assumptions.