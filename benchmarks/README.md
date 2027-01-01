# Kasumi benchmark protocol

Benchmark output under `benchmarks/results/` and `benchmarks/indexer-kv/results/`
stays on the machine that produced it and is not tracked in the repository.
Paths to result files in these documents name that local output.

[Runtime comparisons](runtime.md) cover embedded queries, mutation preparation,
staged uploads, storage registration, ordered scans and post-flush reads. Each
comparison checks its results as well as reporting timing.

The [Polkaswap storage comparison](indexer-kv/RESULTS.md) separately measures
durable indexing and sealed historical reads on a reproducible Stats workload.

The [learned scan comparison](learned-scan/README.md) measures resident
numeric queries with a full scan, a Makoto interval model and a conventional
numeric index. It includes backdated and shuffled events.

The [Makoto port benchmarks](makoto-port/README.md) compare ordered tuples,
seek validation, decimal parsing, exact aggregation, search result ordering,
grouped-count planning and learned-scan arithmetic directly with Rust. The
suite includes full resident queries over 2,048 invoices, ranked searches
returning 512 hits and filtered counts over 4,096 indexed orders.
It also times candidate lookups and classification across six ID shapes,
ordered string counts, partial selection and ranked pages over selective
filters and whole collections. [Packed membership](makoto-port/README.md#packed-membership)
includes individual bit operations, building and probing sets, and grouped
queries that accept or decline a temporary bitset.
[Classifier ID comparisons](makoto-port/README.md#classifier-id-comparisons)
cover individual words, overlapping loads, tree lookups and complete
queries with multibyte keys and mixed widths. A [matched compiler comparison](makoto-port/pair.md)
measures predictable and shuffled first-word ties.
[Forward cursors](makoto-port/README.md#classifier-forward-cursors)
cover eligibility, lookahead, single and paired runs, and nine queries
with clustered IDs, interleaved groups and workspace limits.
The [window and lookahead comparison](makoto-port/window.md) measures
eight-byte keys and bounded cursor lookahead. [Grouped-count cutoffs](makoto-port/README.md#grouped-count-cost-cutoffs)
cover deduplicated filters, posting walks and full queries on both sides
of the planner's cost thresholds. The [budget comparison](makoto-port/budget.md)
isolates the compiler change for guarded products.
[Whole-collection bounds](makoto-port/README.md#whole-collection-count-bounds)
cover 128-bit pair counts, ranked page selection and complete queries
over balanced and skewed groups, including after deletions.
The [widened product comparison](makoto-port/product.md) isolates the
change to pair counting. [Winner counting and early stopping](makoto-port/README.md#winner-counting-and-early-stopping)
cover individual postings, bounded probes in both tie directions and
complete requests at the probe limit.
The [active counter comparison](makoto-port/counter.md) measures the
effect of checking the limit once per probe. [Lowest-count heap decisions](makoto-port/README.md#lowest-count-heap-decisions)
cover the singleton cutoff and strict replacement, with eight matching
pages and requests in both tie directions.
The [predicate comparison](makoto-port/predicate.md) isolates native
Boolean results for the two heap comparisons. [Heap admission and growth](makoto-port/README.md#heap-admission-and-capacity-growth)
cover empty groups, partial pages, replacements and clipped growth.
[Remaining matches](makoto-port/README.md#remaining-matches-and-exhaustion)
cover checked subtraction, exhaustion and cases where skipped postings
must leave enough room for a later winner.
[Count sort eligibility and tie direction](makoto-port/README.md#count-sort-eligibility-and-tie-direction)
cover individual keys, resolved sort lists, page selection and
complete requests with repeated aliases, conflicting directions and
orders that require a scan.
The [two-byte match comparison](makoto-port/tie.md) isolates the
compiler change for ties. [Count request and posting eligibility](makoto-port/README.md#count-request-and-posting-eligibility)
covers raw sort fields, joint counts at budget boundaries and full queries.
The [guarded predicate comparison](makoto-port/guarded.md) measures
the lazy prefix and Boolean quotient exports. [Direct IN classification](makoto-port/README.md#direct-in-classification)
covers raw operands, scalar and array filters, duplicate postings,
dictionary sizes and complete queries.
[Posting run scheduling](makoto-port/schedule.md) compares probe decisions,
backoff and seed counts across posting walks and complete grouped queries,
including fallback after eight singletons. [Sampling](makoto-port/README.md#eight-seed-sampling)
checks both sides of the eight-candidate cutoff and a hit on the final seed.
The [string bin and count benchmarks](makoto-port/totals.md) cover per-slot
updates, overflow across count aliases, posting walks and grouped queries.
The [deferred string benchmarks](makoto-port/ordinal.md) cover nonempty
counts, the rank cutoff and winner selection in both tie directions.
The [ordered ID page benchmarks](makoto-port/runpage.md) compare prepaid
workspace admission and sort selection through complete grouped queries.
The [sparse range benchmarks](makoto-port/sparse.md) cover the rounded
one-eighth cutoff, early fallback and the minimum average posting length.
The [grouped posting benchmarks](makoto-port/posting.md) compare the
match bounds, shared unique-field rejection and scalar field check.
The [posting coverage benchmarks](makoto-port/coverage.md) isolate
equality length, the range posting limit and final row count, including
fallback and a second page of postings.
The [page refill benchmarks](makoto-port/refill.md) measure capacity
and resume decisions, iteration across as many as four pages and
grouped queries on the sparse and ordinary paths.
The [compiler comparison](makoto-port/probe.md#compiler-comparison)
measures slot validation, reuse and native ordering. The
[intersection cases](makoto-port/probe.md#range-intersections)
exercise both sides of the choice between a sorted merge and direct
posting probes.
The [stored leaf benchmarks](makoto-port/leaf.md) measure candidate
limits after restriction, selection of the ordering rule, strict ID
comparison and partial visits in prepared walks and complete counts.
The [stored candidate benchmarks](makoto-port/stored.md) measure
intersection stops, posting adoption and new-ID capacity on selected
sources. They also compare the compiler changes for unknown ranks
and missing-field estimates.
The [conjunct ordering comparison](makoto-port/conjunct.md) measures
pass selection, budget updates and rank comparisons. It also checks
the compiler changes for existence selection and empty OR estimates.
The [cardinality comparison](makoto-port/card.md) measures seven
decisions for AND, OR, IN and existence tests in isolation, in
prepared estimates and in complete resident queries.
The [range estimate comparison](makoto-port/estimate.md) covers
the budget cap, posting sum, stopping rule and broad estimate.
It also compares both compiler versions of the one-eighth cutoff.
The [narrow subset comparison](makoto-port/narrow.md) measures the
strict one-eighth cutoff and posting estimate check for range filters
over surviving IDs. It includes live, archived and mixed records.
The [Boolean candidate comparison](makoto-port/boolean.md) covers
six decisions for unions, complements and conjunctions. It also
compares the two NEON implementations of short slot validation.
The [field candidate comparison](makoto-port/candidate.md) covers
whole-set unions, subset intersections and candidate budgets. It also
compares short slot batches with the portable loop and checked Rust.
The [row count comparison](makoto-port/row-count.md) measures eight
decisions in batched walks and excluded tails. It also compares
compiler schedules for validating independent slot pairs.
The [scalar range comparison](makoto-port/scalar-range.md) measures
visit limits, row and value counts and the final row check. It also
compares fresh slot validation across different batch sizes.
The [compiler comparison](makoto-port/scaling.md) holds the host code
fixed and changes the generated scaling and document cost functions.

The [measured v1 results](RESULTS.md) cover all fifteen required cases and 99,000
successful operations. The cohort manifest (`benchmarks/results/release-cohort-macos-arm64-20260905-listener/cohort.json`)
retains twelve unchanged embedded observations and three corrected-network
observations at their original source identities. The portable report tools (`benchmarks/results/release-cohort-macos-arm64-20260905-listener/tooling/COHORT-RENDERING.md`)
regenerate the derived report. Shared-host and sample limitations are explicit;
these measurements establish no Redis speed ratio or production SLA.

These are development measurements, not launch SLAs. Raw map lookup, embedded
access, authenticated gRPC, MCP, local durable writes, and quorum durable writes
have different guarantees and are reported separately. No Redis speed ratio is
inferred. External comparisons require matched payloads, replication,
persistence, indexing, authentication, concurrency, hardware and audit settings.
The [Redis comparison](REDIS-COMPARISON.md) is such a run: standalone Kasumi
against Redis 8 with matched TLS, client certificates, durability, key space and
document bytes, using `benchmarks/redis-comparison/run.py`.
The [audited read benchmark](STRICT-READ.md) measures a node of many tenants
whose reads each wait for their own durable audit record.

## Build and run

Use a quiet machine, a stable checkout and the same Cargo.lock. Keep the warm
Cargo target directory. The default local harness has one million exact 1 KiB
JSON documents total, 1/100/1,000 tenant configurations, and 10,000 operations
per measured workload:

```sh
cargo build --release -p kasumi-bench --features embedded-fixture
./target/release/kasumi-bench --output benchmarks/results/local/release.json
```

For independent memory estimates, run each mode and tenant count in a separate
process. This also avoids allocator retention between cases:

```sh
./target/release/kasumi-bench --documents 1000000 --tenants 100 \
  --operations 10000 --modes local --output benchmarks/results/local/local-100.json
```

The `--smoke` option uses 100 documents, 1/3 tenants and 32 operations. Explicit
arguments after it override smoke defaults. `--work-parent` selects the parent
for temporary encrypted database files. Each case closes all groups and removes
its own temporary data. The harness does not touch other project data.

Modes:

| Mode | What runs |
| --- | --- |
| `raw` | Borrowed Rust HashMap lookup, no body clone, identity, index or durability |
| `local` | Actual Database API and one OpenRaft voter backed by encrypted Kasumi storage |
| `replicated` | Three real OpenRaft voters, separate encrypted Kasumi storage files, in-process transport |
| `text` | Local engine with English and Japanese Tantivy indexes, including indexed writes |

The replicated benchmark and server use the same explicit v1 Raft timing
profile: heartbeats every 250 ms, randomized election timeouts of 1,500–3,000 ms,
and a 30,000 ms snapshot-install timeout. Each case records its actual settings
in `raft_timing_milliseconds`. Embedded one-voter startup retains OpenRaft's
local defaults. Application read-barrier and write deadlines remain 5 and 10
seconds; no timed operation is automatically retried. Longer election intervals
reduce idle per-tenant traffic and tolerate scheduler/persistence variance but
also lengthen leader-loss detection. These are disclosed runtime settings, not
a guarantee against overload or network partitions.

The three-voter mode runs on one machine. It measures local quorum persistence;
it does not claim independent hardware failure domains or real network costs.
The local harness uses an explicitly test-only wrapping provider with real
authenticated encryption, excluding Transit requests. Successful-read strict
auditing is disabled; mutation audits, receipt persistence and current RBAC are
active. Each node also owns the mandatory separately encrypted service audit
store, using a wrapping key distinct from the customer data keys. The
`security_audit_stores` field declares that additional store count; capacity
reports include its memory and disk cost without counting it as another Raft
group. Older reports without that declaration retain their historical topology.
`shutdown_seconds` measures complete database closure and fixture-store release. The separate `recovery_seconds` timer starts after shutdown and includes
reopen, index reconstruction, key access, readiness and a checked point read for
every tenant. Final cleanup is excluded. Crash recovery and fault injection have
separate acceptance tests.

Each database case loads batches of up to 256 documents, then measures owned and shared-handle point
reads (separately), single-document durable writes, 90/10 and 50/50 read/write mixes, and
structured indexed equality. Ratios are distributed evenly and truncated to the
nearest achievable operation count. Text measurements add phrase, prefix,
bounded fuzzy and Japanese term queries. Text tokens are distributed within each
tenant; rare terms keep candidate counts inside the same deterministic limits
at every dataset size. Queries consume every historical page before the next
query begins. Writes change an indexed revision token, including Tantivy
commit/reload work. A workload stops at its first failed attempt without retrying. Its successful
samples, failed-attempt duration/code, attempted count and unattempted count
remain in the report. Later independent workloads can continue: mutations use
unique idempotency keys and unconditional replacements that preserve ordinal
identity, so an unknown prior write does not create a false CAS failure. Each
workload/phase checkpoints its progress. After-workload RSS, disk size and the
available process peak are saved before closing, then successful shutdown timing
is saved before reopening. An incomplete load, failed shutdown or failed recovery
retains earlier progress and measurements. Any failure produces a nonzero exit;
no success is inferred for unattempted work.

The installed matrix driver (`kasumi-bench-network --installed-matrix`) differs
only in its corpus load. It follows the client contract for an uncertain write.
It looks up the retained receipt, then resends the identical batch under the
same idempotency key, principal and incarnation within bounds its plan declares.
`load-batches.jsonl` records every send, lookup and backoff, so the report keeps
first-attempt deadline misses, resends and end-to-end batch latency. Its timed
workloads keep the first-attempt rule above. See
[release acceptance](../docs/release-acceptance-manifest.md#corpus-load-and-uncertain-batches).

Latencies are sequential closed-loop samples measured with a monotonic clock.
Success percentiles exclude failed attempts, whose durations are reported
separately. Success throughput divides completed successes by the whole elapsed
workload interval, including any failed-attempt delay. When there are no
successes, the success latency distribution is null.
p50/p99 use the nearest-rank percentile. Timers include the actual API call;
throughput also includes driver setup and leader selection. No pipelining or
concurrent load is claimed. Raw sub-microsecond measurements include timer
cost. RSS and disk bytes are physical process/file observations. For database
cases, `peak_rss_bytes` samples the OS process peak after the workloads and before
shutdown; it is not refreshed after recovery. It covers the process lifetime up
to that checkpoint, not the final whole-run peak. Separately reported
`after_recovery_rss_bytes` can exceed it. Raw cases sample their peak after map
lookups; network fixtures do not report a server lifetime peak. Allocators may
retain pages after a case. Capacity planning must include shared dictionary/runtime overhead and
node memory admission headroom; fit is never inferred from document bytes alone.

## Actual authenticated TLS network measurements

The historical loopback fixture requires a server built with explicit fixture
capabilities. Fetch the verified OpenBao fixture binary and build in a separate
target directory:

```sh
python3 scripts/fetch_openbao.py
CARGO_TARGET_DIR=target/fixture-bench cargo build --release -p kasumi-server -p kasumi-bench \
  --features kasumi-bench/loopback-fixture --bins
./target/fixture-bench/release/kasumi-bench-loopback --documents 100 --tenants 1,3 \
  --operations 32 --output-prefix benchmarks/results/network-smoke
```

The loopback fixture creates an ephemeral CA and Ed25519 issuer, serves real
TLS JWKS, starts actual OpenBao 2.6.2 with TLS and distinct wrapping keys, and
launches a separate `kasumid` process that accepts the test-only local serving
capability. This fixture cannot certify production binaries. Bearer credentials
are private files read afresh for subsequent requests; no system trust is
changed. Native administration creates the collection and native mutations load
the dataset. The client measures both native mTLS+OAuth and current MCP
2026-07-28 with OAuth. Service authentication auditing and mutation auditing are
real durable writes. This is a single-voter, loopback network workload. These
costs are not interchangeable with the in-process wrapping fixture or a remote
production deployment. Its temporary service, issuer and key material are
removed on exit. Use 1,000,000 documents and 1/100/1,000 tenants for the larger
matrix; ensure RAM and audit budgets fit before doing so.

The independent endpoint runner can also use operator-provided test services:

```sh
CARGO_TARGET_DIR=target/production-bench cargo build --locked --release \
  -p kasumi-bench --no-default-features --features network --bin kasumi-bench-network
./target/production-bench/release/kasumi-bench-network network-config.json output.json
```

The independent driver depends on the native client protocol and contains no
server, engine, storage or fixture capabilities. The frozen release gate records
its actual compiled dependency graph and executable hash, and rejects fixture
features. Build the server separately using the production release commands.
`embedded-fixture` and `loopback-fixture` must never be enabled for a production
server build. The existing matrix script explicitly records its fixture scope;
final production process and capacity acceptance use installed production
services and the independent driver.

An example config is [network.example.json](network.example.json). It accepts
only HTTPS, requires native client certificates and a server certificate SHA256
pin, and reads a fresh private `token_file` for every request. Relative paths are
resolved beneath the configuration file's directory. Files must be owner-only
regular files owned by the current user; publish replacements by atomic rename.
Missing or malformed replacements fail the request without reusing an older
token. Environment-token configuration is unsupported. Run the installed
credential renewal watcher separately for long experiments. Renewal changes
subsequent requests and does not modify an existing request's deadline.
Tokens, document bodies and query values never enter reports. Connection setup
and one warmup read per configured credential source are reported separately;
measured request latency includes the fresh credential-file read.

Reads are the default. Dedicated benchmark targets can specify exact JSON
replacement files using `mutation_body`; adding `--allow-writes` then enables
write and mixed workloads. Every target must have a replacement body for those
workloads. These updates persist in the configured service. The runner never
creates or deletes an external tenant. Query definitions are optional; when all
targets have one, it measures complete paginated results. No automatic retries
hide uncertain outcomes. Disclose the endpoint's mode, hardware, audit policy,
KMS, dataset and server build alongside its report.

For bounded corpus loading and exhaustive point-read verification against an
installed production service, see [native capacity tooling](NATIVE-CAPACITY.md).
It retains original commands and receipt observations across failed runs; its
configuration is separate from a measured capacity result.

## Publication gate

Check in reproducible commands, source-tree/executable identity, build profile,
OS/CPU, payload size, dataset and tenant counts, logical quotas, throughput,
p50/p99, RSS, disk use, group opening time and recovery time. Record errors and
incomplete modes, and publish all runs rather than only the best sample. The
agreed matrix is one million 1 KiB documents at 1/100/1,000 tenants across the
separate paths below. A run with permitted competing host load must retain that
qualification. Stop only this task's validation/build workloads; unrelated
projects must remain untouched.

Before using these observations to set production capacity policy, repeat on
the selected Linux hardware and add concurrent-client and sustained
admission-pressure experiments. Those follow-up experiments provide different
evidence from this sequential matrix; the matrix alone does not establish
saturation throughput or a maximum safe capacity. Preliminary and incomplete
runs in `results` do not substitute for the complete agreed matrix.

## Gated full matrix

The matrix driver requires Python 3.11 or later. It builds the server and all benchmark binaries once, checks the
source and executable identities, screens the host for competing builds/VMs,
and runs every mode and tenant count in its own process. Its minimum matrix uses
1,000 measured operations per workload. At that count p99 has roughly ten tail
observations; it does not establish a confidence interval or repeatability.

```sh
python3 scripts/fetch_openbao.py
python3 scripts/run_benchmark_matrix.py \
  --output-directory benchmarks/results/release-matrix \
  --documents 1000000 --tenants 1,100,1000 --operations 1000
```

Use a fresh output directory for each run. `matrix.json` records the exact
commands, source/executable hashes, dirty/untracked Git status and outcome.
`host-samples.jsonl` records CPU/load, raw OS memory counters, disk space and
process names/PIDs/RSS every five seconds. It never captures command arguments,
environment values or data payloads. Executable metadata is monitored during a
case and its hash rechecked at completion, avoiding repeated hashing of large
binaries inside measured workloads. Source changes, replaced binaries, disk
pressure stop the driver and preserve its partial evidence. A failed case records
its exit code and result hash, then independent cases continue. The overall
matrix ends as `completed_with_failures` with a nonzero exit when any case failed.
Only this driver's own process groups and temporary data are cleaned up.

The default screening rejects compiler/linker/VM processes and excessive
background load. It is a screening method, not proof of exclusive hardware.
Unrelated projects must not be stopped to improve a result. If a quiet interval
is unavailable, `--allow-host-load` records every detected violation and labels
the matrix `completed_under_host_load`. Such measurements do not justify an
external speed comparison or a claim of isolated performance. Thresholds and
sample counts are recorded so readers can judge the limits directly. A full
matrix can take an hour or more, depending on storage, text indexing, and group
startup costs. `--operations 10000` provides a longer follow-up run.

The [capacity protocol](CAPACITY.md) explains memory stages and all six API
layers. The matrix also writes `capacity.json`/`capacity.md`, binding derived
observations to the recorded result and executable hashes. Empty groups and
empty indexes are sampled before documents load. Network `shutdown_seconds`
measures SIGTERM through successful server process exit; `recovery_seconds`
starts after shutdown and runs from a fresh server process spawn through one
verified authenticated read per tenant while the issuer and key service remain
running. Shared API footprints are referenced once;
missing observations are never filled with estimates.
