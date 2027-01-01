# Learned scans for numeric fields

This experimental optimization targets data such as events whose arrival
sequence usually tracks their event day. It keeps a small in-memory model of
where values occur in primary ID order. This is a form of secondary
indexing. It needs no index declaration, per-document posting list, training
service or new on-disk format.

## Try it

Build the server with a 64-bit target and Clang or GCC. The default build
leaves the feature off.

```sh
cargo build --release --locked -p kasumi-server --features learned-scan
```

An embedded application can enable the same feature on `kasumi-engine` or
`kasumi-query`. Use a collection without declared indexes. For example,
store event bodies such as `{"day":42,"region":"jp"}` with increasing,
zero-padded IDs such as `evt-00001`. The ordinary request is sufficient.

```json
{
  "collection": "events",
  "allow_scan": true,
  "filter": {"/day": {"gte": 42, "lt": 45}, "/region": "jp"}
}
```

The planner can predict an ID interval from `/day`. It still tests both
conditions on every candidate using the normal JSON evaluator. Ordinary
sorting, selection, aggregation and snapshot cursors follow. The client
sees the same request and response format. Omitting `allow_scan` still
gives `INDEX_REQUIRED`.

## Eligibility and fallback

- All document IDs must have one common prefix and the same number of
  trailing ASCII digits (1–10), representing unsigned 32-bit integers.
  The prefix may be empty. Gaps and deletions are allowed.
- The model selects up to four unsigned 32-bit fields among the first 32
  members of the first observed object. Only top-level names up to 64 bytes
  containing neither `/` nor `~` qualify. Missing and nonnumeric values never
  match numeric tests. Other numeric encodings, including fractional or
  out-of-domain numbers, disable that field. A change of ID shape or an
  archived record disables the model for the generation and its deltas.
- A necessary equality or range test on a learned field enables prediction.
  For an AND the smallest predicted span wins. A predicate inside OR or NOT
  cannot by itself restrict the candidate set. Unsupported filters, sources
  that cannot seek and predictions covering over half the ID span use the
  original query planner. An error after selecting a source is propagated.
- At least 256 rows are needed. The original scan must fit the tenant's
  `max_query_candidates` budget (100,000 by default). A small page limit
  does not lift that restriction. Existing bounds and cancellation apply.
  [Full-text search and seek paging](query-language.md) retain their
  existing index requirements.

## Why an exact match cannot be skipped

Each numeric field owns at most 64 ordered, disjoint value intervals. The
prediction for each interval is the smallest ID range accumulated for its
ordinary observations. Each insertion either extends that range, creates
a point interval, or records the value and ID as an exception. To stay
within 64 intervals, the learner merges the adjacent pair with the least
combined ID span. The merged range includes both inputs. A point farther
than 4,096 IDs and four interval widths from its prediction can occupy
one of 16 exception slots. Once these fill, the learner widens the range.

Every matching ID therefore lies in a leaf whose value interval intersects
the predicate or in the matching exceptions. The planner takes the enclosing
ID interval of all overlapping leaves, adds disjoint exception IDs, and
checks the original filter on live bodies. Numeric order equals lexical
order under the checked ID encoding. Gaps in the ID space cost no body
reads. A prediction can include extra documents, which the filter removes.

The [learner](../crates/kasumi-query/src/learned.rs) runs while the
database already holds the input document for validation. Writes use
copy-on-write model state in the unpublished index generation. Replacements
add their final values. Old bounds and old exceptions can stay conservative
because the active primary ID owner supplies only current documents. A full
rebuild or snapshot restore fits the intervals again. Rebuild order can
change performance. No model goes into the mutation log or snapshot bytes.

The [Makoto field package](../crates/kasumi-query/makoto/field/README.md) fits
a separate piecewise interval model for each numeric field. It finds and
updates the leaves, records exceptions, merges at capacity, predicts the ID
interval and lists the windows. A [second package](../crates/kasumi-query/makoto/README.md)
extends the range of all IDs. Its fitted ReLU computes a saturating difference. Recording local bounds
directly lets a write update one interval without retraining a network or
recomputing errors for earlier rows. Model choice follows the fields present
in the data and the span of the current query. Kasumi keeps no query history.

Makoto checks that every fitted pair stays covered and that the windows
include every matching exception. Rust still owns field discovery, number and
ID parsing, completeness of the input stream, generation binding, the filter
walk and final evaluation. The Rust and C backends and their host toolchains remain trusted.

## Verification

The [benchmark](../benchmarks/learned-scan/README.md) compares complete
results and timings. The regression suite checks changes, deleted and
backdated rows, overflow of the exception list, restore, source selection,
error propagation, permissions to scan and cancellation.

```sh
cargo test --locked --release -p kasumi-query --features learned-scan --lib
cargo test --locked --release -p kasumi-engine --features learned-scan --lib learned_scan_retains_cursor
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" \
    python3 -B crates/kasumi-query/makoto/regenerate.py
XDG_CACHE_HOME="$PWD/target/kamotsu-cache" \
    python3 -B crates/kasumi-query/makoto/regenerate.py --field
```

The last two commands require the [Makoto development tools](../crates/kasumi-query/makoto/README.md#reproduce)
on the path. See the [porting plan](makoto-port.md) for the limits of the
current language profile.

## Multi-field intersection experiment

The standalone [native Makoto intersection library](../crates/kasumi-query/makoto/intersection/README.md)
combines up to four required numeric predictions and their matching exceptions.
The [comparison](../benchmarks/learned-scan/intersection/README.md) measures
ID selection on resident numeric data. The server continues to select one
prediction for an AND.

## Adaptive geometric partitioning experiment

The [native Makoto partitioner](../crates/kasumi-query/makoto/partition/README.md)
learns cuts in primary ID order and stores numeric bounds for each block.
The [eight-plan benchmark](../benchmarks/learned-scan/partition/README.md)
measures when these local bounds help and when the same space spent on
equal-size blocks is enough. It also checks a combination with learned
range intersection. These packages run independently of the server.

## Choosing a plan from calibration data

The [native Makoto selector](../crates/kasumi-query/makoto/selector/README.md)
fits a separate cost model for each of eight numeric access paths. It can use
existing model summaries, block bounds and index cardinalities without reading
source rows. The [held-out benchmark](../benchmarks/learned-scan/selector/README.md)
separates the cost of the chosen executor from the cost of deciding which
executor to run. This is an offline experiment on prebuilt snapshots.

A [follow-up on scattered reads](../benchmarks/learned-scan/scatter/README.md)
samples up to 16 neighboring posting pairs per field. The
[native cost model](../crates/kasumi-query/makoto/scatter/README.md) learns
separate prices for scattered source reads and repeated bitmap updates.
Only the layout with four dispersed fields beat the work-count rule in
all three paired timing runs.

The [native sampling gate](../crates/kasumi-query/makoto/gate/README.md)
learns when to pay for the neighboring IDs, use a model without addresses,
count work, or take an index directly. Its [paired benchmark](../benchmarks/learned-scan/gate/README.md)
checks both the original eight layouts and eight fresh ones, including the
same records in two storage orders. This remains an offline experiment.

The [direct selector](../crates/kasumi-query/makoto/executor/README.md)
learns when to choose an executor immediately and how to rank all eight
plans on harder queries. Its [three-panel test](../benchmarks/learned-scan/executor/README.md)
found large savings on some scattered queries and losses on interleaved
streams. Work counts remain the comparison baseline.

[Selective overrides](../benchmarks/learned-scan/savings/README.md) start
from the work winner and estimate whether another executor saves enough
time to cover the extra planning cost. On the original panel the shared
tree improved all three changes on the dispersed layout and slowed all
five on the interleaved layout. Keep the work rule as the default.

[Checking physical order](../benchmarks/learned-scan/ordering/README.md)
can catch a poor bitmap switch. One test learned to inspect adjacent row
IDs only when the alternative would read records through the shortest
posting list. This fixed the five interleaved mistakes on the original
timing table, but rejected useful switches on other layouts.

## Self-organizing scans on unordered rows

The [native Makoto bit-sliced index](../crates/kasumi-query/makoto/slices/README.md)
starts with one ordinary scan, then spends a fixed memory budget on the
numeric fields that leave the most rows uncertain. It reclaims precision from
idle fields when the workload changes. The [experiment](../benchmarks/learned-scan/slices/README.md)
charges for construction during queries and checks the resulting ID masks on
shuffled events, wide integers, outliers and public cartographic data.
The library requires an immutable snapshot and runs separately from the
server and the eight-plan selector.

The newer [online selector](../crates/kasumi-query/makoto/slices/online/README.md)
samples nearby values to choose block bounds or packed range keys. It groups
neighboring blocks to prune large runs and can cache short equality bitmaps.
A single scattered field can use 15-bit offsets for mixed points and ranges.
For wide scattered points it collects the first answer while building links.
With less workspace the first scan can save 16-bit fingerprints for later keys.
An empty workspace selects a block scan for one-off equality on a single field.
The separate [column lookup](../crates/kasumi-query/makoto/slices/column/README.md)
accepts one field of unsorted keys in ID order. Its adaptive path saves tags
during the first scan and turns them into links on the second request.
The [column experiment](../benchmarks/learned-scan/slices/race/packed/README.md)
measures emitting the first bitmap while writing packed links, with and
without the cost of extracting keys from four-wide rows.
A [second method](../benchmarks/learned-scan/slices/race/block-masks/README.md)
turns tags into block masks in the same buffers, without bucket heads.
The [read-only index](../benchmarks/learned-scan/slices/race/ready/README.md)
chooses the upper or lower half of the keys independently in each bank.
It uses the first scan's tags directly for every later probe.
The [comparison with sorted postings](../benchmarks/learned-scan/slices/race/ready/README.md#all-33-workloads)
times organization on every pass and reports results with and without
charging for building the conventional indexes.
