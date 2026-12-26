# Primary directory

On complete queries over a 512-document directory, switching one
decision at a time measured **0.999–1.002× Rust** in the
[full suite](results.txt) and **0.998–1.003×** in the
[focused repeat](primary-replay.txt). Switching all grouped operations
together measured 1.000–1.001× and 0.999–1.003×.

Adding IDs to a persistent set has a small reproducible cost. It
measured about 0.5% slower than Rust in prepared walks.
See [set admission](#set-admission).

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Each range gives the lowest and highest
case medians. The host was heavily loaded throughout, so small
differences around one can reflect timing noise.

## What moved to Makoto

A selected source can lend its document IDs in ascending order. With
`makoto-counts`, [`CollectionIndexes::fallback_candidates`](../../crates/kasumi-query/src/structured.rs)
and [`QueryIndexes::indexed_candidate_ids_in`](../../crates/kasumi-query/src/lib.rs)
use [six decisions](../../crates/kasumi-query/src/structured/posting/primary.rs).
Rust still visits the source, polls for cancellation, reserves
workspace and owns the vector and set. The default build keeps the
Rust decisions.

1. **Admission.** [`admit`](../../crates/kasumi-query/makoto/primary/src/primary.mkt)
   compares each ID with the previous one, then checks the candidate
   limit, then whether the vector is full. A repeated or reversed ID is
   corruption even when no slot remains. Set and vector admission are
   switched separately.
2. **Buffer growth.** `grow` doubles the vector, starting at 32 slots
   and stopping at the limit. It compares with half the limit first,
   so the largest inputs cannot overflow.
3. **Completion.** A source that declines after lending an ID is a
   partial directory. One that declines earlier falls back to the
   logical row roots or the stored postings.
4. **Candidate universe.** A restriction from the caller comes first,
   then the directory, then the collection's own IDs.
5. **Resident set.** Only the collection's own nonempty ID set can use
   its field postings as a complete answer.

## Results by component

The [415 comparisons](README.md#primary-directory) comprise 44 inline
operations, 27 calls to generated C, 303 prepared walks and 41 complete
queries. The harness verifies that each isolated case reaches its
decision. The other grouped operations stay on Makoto.

### Full suite

| Decision | Inline | Prepared walk | Complete query |
| --- | ---: | ---: | ---: |
| Set admission | 0.958–1.145 | 0.992–1.007 | 0.999–1.001 |
| Vector admission | 0.990–1.001 | 0.997–1.003 | 0.999–1.000 |
| Buffer growth | 1.001–1.357 | 0.998–1.004 | 1.000 |
| Directory completion | 1.000 | 0.981–1.001 | 0.999–1.002 |
| Candidate universe | 1.000 | 0.996–1.001 | 0.999–1.001 |
| Resident set | 0.999–1.000 | 0.998–1.001 | 0.999–1.000 |

### Focused repeat

| Decision | Inline | Prepared walk | Complete query |
| --- | ---: | ---: | ---: |
| Set admission | 0.955–1.142 | 0.991–1.007 | 0.998–1.001 |
| Vector admission | 0.989–1.002 | 0.978–1.004 | 1.000–1.001 |
| Buffer growth | 1.001–1.356 | 0.997–1.007 | 1.000–1.001 |
| Directory completion | 0.999–1.000 | 0.992–1.001 | 1.000–1.001 |
| Candidate universe | 0.999–1.000 | 1.000–1.003 | 0.998–1.001 |
| Resident set | 0.999–1.001 | 0.998–1.000 | 0.999–1.003 |

### Longer samples

A [patch](primary-long.patch) raised the scalar batches to 512 passes,
the queries to 64 or 256 and the walks to 4,096, or 256 for directories
of 4,096 IDs. The [seven longer runs](primary-long.txt) measure the same
415 comparisons in a separate executable.

| Decision | Inline | Prepared walk | Complete query |
| --- | ---: | ---: | ---: |
| Set admission | 0.955–1.144 | 0.967–1.009 | 0.978–1.001 |
| Vector admission | 0.983–1.012 | 0.981–1.060 | 0.998–1.001 |
| Buffer growth | 1.002–1.357 | 0.980–1.025 | 1.000–1.002 |
| Directory completion | 0.999–1.001 | 0.974–1.030 | 0.994–1.028 |
| Candidate universe | 1.000 | 0.968–1.005 | 0.999–1.008 |
| Resident set | 0.999–1.000 | 0.999–1.006 | 0.998–1.014 |

**The longer runs were noisier.** Completion and source selection run
once per walk and take under a nanosecond, so on walks of at least
500 ns their ratios should be one. They give a measure of the noise:

| Runs | Once-per-walk decisions, walks of 500 ns or more |
| --- | ---: |
| Full suite | 0.998–1.001 |
| Focused repeat | 0.997–1.001 |
| Longer samples | 0.968–1.030 |

Each longer process used about 437 s of CPU time over an hour. A longer
batch is more likely to be interrupted or moved to another core, which
would explain the wider spread. For the walks and queries, the full
suite and repeat are the better evidence.

### Mixed scalar inputs

The [scalar tests](../../crates/kasumi-query/src/structured/posting/kernels/primary.rs)
run 32 passes over 4,096 inputs per batch. Each mixed case cycles through
eight inputs covering every outcome.

| Decision | Rust ns | Makoto ns | Full | Repeat | Longer |
| --- | ---: | ---: | ---: | ---: | ---: |
| Set admission | 9.118 | 9.190 | 0.994 | 0.992 | 0.990 |
| Vector admission | 9.892 | 10.030 | 0.990 | 0.989 | 0.997 |
| Buffer growth | 0.708 | 0.681 | 1.038 | 1.053 | 1.041 |
| Directory completion | 0.427 | 0.426 | 1.000 | 1.000 | 1.000 |
| Candidate universe | 0.430 | 0.430 | 1.000 | 1.000 | 1.000 |
| Resident set | 0.427 | 0.427 | 1.000 | 0.999 | 1.000 |

Times are median thread CPU nanoseconds per operation from the full
suite. The ratio is calculated within each pair before taking medians,
so dividing these times can give a different result.

## Set admission

These inline calls admit one ID after a previous one. The `long` cases
share a 1,024-byte prefix. Times come from the longer samples, and
parentheses give the lowest and highest process.

| Input | Rust ns | Makoto ns | Full | Repeat | Longer |
| --- | ---: | ---: | ---: | ---: | ---: |
| next | 3.993 | 4.179 | 0.997 (0.986–1.000) | 1.000 (0.995–1.000) | 0.998 (0.925–1.002) |
| first | 0.568 | 0.497 | 1.145 (1.143–1.163) | 1.142 (1.128–1.146) | 1.144 (1.142–1.147) |
| full | 3.976 | 4.017 | 1.000 (1.000–1.001) | 0.999 (0.995–1.000) | 1.000 (0.994–1.014) |
| equal | 3.974 | 3.817 | 1.000 (0.995–1.001) | 1.000 (0.999–1.002) | 1.002 (0.950–1.025) |
| reverse | 3.465 | 3.404 | 0.998 (0.989–1.000) | 1.000 (0.997–1.000) | 1.000 (0.940–1.002) |
| long | 30.964 | 32.398 | 0.959 (0.943–0.975) | 0.955 (0.950–0.965) | 0.955 (0.933–0.974) |
| long_equal | 30.058 | 31.219 | 0.958 (0.953–1.228) | 0.967 (0.959–1.189) | 0.968 (0.926–0.997) |
| utf8 | 3.505 | 3.728 | 1.000 (0.999–1.000) | 0.999 (0.995–1.000) | 0.989 (0.912–1.004) |
| mixed | 11.173 | 11.593 | 0.994 (0.994–0.996) | 0.992 (0.986–1.002) | 0.990 (0.907–1.081) |

Two inputs trail Rust in every set of runs: `long` by 4–5% and
`long_equal` by 3–4%. The `utf8` case measured 1.000 and 0.999 before
the longer samples, so an earlier single run showing a gap there was
not reproduced. The first ID, which needs no comparison, favors Makoto.

The cost also appears in the walks that build a set. In 20 of them,
every process of the full suite and the repeat measured below one, with
case medians of 0.992–0.996. For directories of 20 to 200 short IDs this is
0.2–0.7 ns per ID. The same directories copied into a vector
differ by at most 0.13 ns per ID. The complete queries isolating set
admission measured 0.999–1.001× in the full suite and
0.998–1.001× in the repeat, which does not resolve this cost.

### Cause on ARM64

The set returns `Option<&str>` for its largest ID. Rust tests the pointer
once and reads the string. The Makoto function takes a slice and a
count, so the binding substitutes an empty slice when no ID exists:

```text
cbz   x4, first        // count == 0
cmp   x0, #0           // no previous ID?
csel  x8, xzr, x1, eq  // use length zero
csinc x0, x0, xzr, ne  // use a dangling pointer
```

The Rust version has only `cbz x0, first`. Everything after this is the
same `memcmp` and comparison. The vector path has no such cost. Its last
element and its length come from the same vector, and a standalone build
of that call gave the same 29 instructions for both versions.

A standalone reproduction uses the same pattern in an unrelated
Makoto package. Rust compiled to 26 instructions and the binding with an
empty slice to 29. A third version accepted the optional slice directly.
It compiled to the same 26 instructions and measured 0.995–1.008×,
against 0.923–0.979× for the binding on the inputs that compare equal or
ascending IDs. Makoto 0.2 cannot express this parameter because it
rejects `Option<&[u8]>`. Splitting `admit` to let Rust choose the
comparison would also remove the cost, but would move the failure order
out of the verified function.

## Buffer growth

The first version of `grow` used the posting package's saturating
addition and measured 0.82–0.88× on most inputs in a trial run. The
current version measured at least 1.001× on every input.

| Slots and limit | Rust ns | Makoto ns | Full | Repeat | Longer |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0, 4,096 | 0.683 | 0.681 | 1.001 | 1.001 | 1.004 |
| 0, 20 | 0.683 | 0.683 | 1.001 | 1.002 | 1.002 |
| 32, 4,096 | 0.683 | 0.681 | 1.002 | 1.003 | 1.005 |
| 64, 100 | 0.682 | 0.680 | 1.002 | 1.002 | 1.003 |
| 0, 0 | 0.682 | 0.680 | 1.002 | 1.003 | 1.003 |
| 2⁶², maximum | 0.685 | 0.686 | 1.004 | 1.001 | 1.004 |
| 2⁶³, maximum | 0.925 | 0.682 | 1.356 | 1.356 | 1.357 |
| maximum − 1, maximum | 0.924 | 0.681 | 1.357 | 1.355 | 1.357 |
| all eight | 0.708 | 0.681 | 1.038 | 1.053 | 1.041 |

Rust saturates when doubling at least 2⁶³ slots, which takes a separate
branch. No real buffer reaches that size.

## Generated C

These cases call the exported C function and compare it with inlined
Rust. They include the cost of an external call. Kasumi does not use
this path.

| Function | Full | Repeat | Longer |
| --- | ---: | ---: | ---: |
| `admit` for a vector | 0.863–1.030 | 0.861–1.007 | 0.864–1.033 |
| `admit` for a set | 0.260–0.918 | 0.260–0.916 | 0.227–0.915 |
| `grow` | 0.554–0.751 | 0.553–0.751 | 0.554–0.751 |

## All grouped operations switched together

These comparisons include earlier grouped-count components reached by
the same workload.

| Workload | Full | Repeat | Longer |
| --- | ---: | ---: | ---: |
| Vector from a direct source | 0.998–1.002 | 0.998–1.002 | 0.973–1.013 |
| Vector through logical rows | 0.993–1.004 | 0.995–1.007 | 0.986–1.039 |
| Persistent set | 0.988–1.004 | 0.993–1.008 | 0.973–1.009 |
| Complete queries | 1.000–1.001 | 0.999–1.003 | 0.994–1.006 |

### Prepared walks

The [walks](../../crates/kasumi-query/src/structured/posting/primary_walks.rs)
collect IDs through three paths. Two copy them into a vector, from the
source or through a collection with logical rows, and one builds a
persistent set. A separate model predicts the first failure, every
workspace peak and the retained bytes. The tests stop at every poll and
refuse every new peak by one byte. These ratios are from the full suite.

| Shape | Direct Rust ns | Direct | Logical | Set |
| --- | ---: | ---: | ---: | ---: |
| clamp | 4,208.3 | 1.000 | 1.000 | 0.994 |
| double | 2,027.3 | 0.999 | 1.002 | 0.996 |
| edge | 2,046.9 | 1.002 | 0.999 | 0.997 |
| empty | 157.6 | 1.000 | 1.000 | 1.000 |
| end | 3,747.4 | 0.999 | 0.999 | 0.995 |
| equal | 1,968.7 | 1.000 | 1.000 | 0.995 |
| exact | 3,320.3 | 1.000 | 0.999 | 0.993 |
| exact_cancel | 1,039.7 | 0.999 | 1.001 | 0.993 |
| fallback | 343.8 | 1.000 | 0.997 | 0.995 |
| fallback_short | 212.2 | 1.000 | 0.993 | 0.999 |
| fault | 714.2 | 1.000 | 1.000 | 0.998 |
| fault_empty |  |  |  | 1.000 |
| full_equal | 1,948.6 | 0.999 | 0.999 | 0.993 |
| full_reverse | 1,965.5 | 1.000 | 1.002 | 0.995 |
| large | 226,822.3 | 1.000 | 1.001 | 0.988 |
| large_over | 250,427.7 | 1.000 | 1.001 | 0.999 |
| middle | 1,934.2 | 1.001 | 1.002 | 0.993 |
| near | 4,056.7 | 1.000 | 0.999 | 0.999 |
| none | 188.1 | 1.000 | 1.004 | 1.000 |
| one | 238.3 | 1.000 | 1.000 | 1.004 |
| over | 1,942.7 | 1.000 | 1.000 | 0.994 |
| partial | 269.5 | 0.998 | 0.995 | 1.000 |
| partial_equal | 615.2 | 0.999 | 1.002 | 0.995 |
| partial_full | 653.7 | 1.002 | 0.997 | 0.993 |
| partial_many | 2,476.5 | 0.999 | 1.000 | 0.997 |
| prefix | 4,136.1 | 0.998 | 1.000 | 1.000 |
| short | 1,317.1 | 0.999 | 1.001 | 0.994 |
| small | 2,647.8 | 0.999 | 1.001 | 0.997 |
| start | 285.2 | 1.000 | 1.002 | 1.000 |
| utf8 | 528.7 | 0.999 | 1.000 | 0.992 |
| wide | 11,535.8 | 1.001 | 1.000 | 0.994 |
| wide_cancel | 6,048.8 | 1.000 | 1.000 | 0.993 |

- `exact`, `edge`, `clamp` and `wide` hold 32, 33, 70 and 200 IDs and
  cross zero to three buffer growths after the first allocation.
- `over`, `short`, `none` and `large_over` exceed the limit.
- `equal`, `start`, `middle`, `end` and `near` contain a repeated or
  reversed ID. `full_equal` and `full_reverse` also reach the limit.
- `partial` cases decline after lending IDs, `fallback` cases before.
  `fault` cases return a source error.

### Completion on longer walks

Completion runs once per request. A single trial run measured 0.945 and
0.958 on two of its 4,096-ID walks. After that run, 39 completion walks
were removed from the suite because the decision is so small beside
them. They were restored before this campaign and are reported here as
measured:

| Runs | Case medians | Median spread across processes | Widest spread | Walks whose processes fall on both sides of one |
| --- | ---: | ---: | ---: | ---: |
| Full suite | 0.994–1.001 | 0.006 | 0.136 | 39 of 39 |
| Focused repeat | 0.992–1.001 | 0.007 | 0.178 | 39 of 39 |
| Longer samples | 0.974–1.030 | 0.063 | 0.183 | 39 of 39 |

In all three sets every one of these walks has processes on both sides
of one, or exactly at one. A decision of about 0.4 ns cannot be resolved
inside walks of this length, and none of the 39 shows a reproducible
difference.

On an empty directory, completion alone measured 0.981, 1.000 and 0.990×.
The seven longer processes agree closely at 0.987–0.991. This is
about 0.7 ns in a 65 ns walk. Switching all grouped operations on the
same walk measured 1.000, 1.008 and 1.005×, so the
difference does not carry over to the combined path. Its cause has not been found.

### Complete queries

The [queries](../../crates/kasumi-query/src/structured/posting/primary_queries.rs)
use a 512-document collection without indexed fields. The tests compare
each response with a scan, then check a limit one candidate short, a
source that declines after the first or next-to-last ID and a repeated
ID.

- `page` returns documents. `all`, `equal`, `absent` and `declined`
  count them. The last falls back to the logical row roots.
- `ids`, `ids_logical` and `ids_rows` copy the IDs from the source,
  through logical rows, or from the row roots after the source declines.
  `ids_declined` falls back to the resident set.

| Query | Rust ns | Makoto ns | Full | Repeat | Longer |
| --- | ---: | ---: | ---: | ---: | ---: |
| absent | 169,203 | 169,570 | 1.000 | 1.000 | 1.000 |
| all | 62,091 | 62,076 | 1.000 | 1.001 | 0.999 |
| declined | 73,107 | 73,271 | 1.001 | 1.000 | 1.000 |
| equal | 171,750 | 171,060 | 1.000 | 1.000 | 0.994 |
| ids | 28,027 | 27,786 | 1.001 | 1.001 | 1.000 |
| ids_declined | 16,619 | 16,628 | 1.000 | 1.001 | 1.000 |
| ids_logical | 28,305 | 28,234 | 1.000 | 0.999 | 1.001 |
| ids_rows | 39,600 | 39,686 | 1.001 | 1.000 | 1.006 |
| page | 296,870 | 295,326 | 1.000 | 1.003 | 0.998 |

## Cases outside 0.99–1.01

Parentheses give the lowest and highest of the seven processes. These
10 cases left the range in the full suite or the repeat.

| Case | Full | Repeat | Longer |
| --- | ---: | ---: | ---: |
| primary_append_mixed | 0.990 (0.983–0.993) | 0.989 (0.986–0.993) | 0.997 (0.950–1.041) |
| primary_insert_first | 1.145 (1.143–1.163) | 1.142 (1.128–1.146) | 1.144 (1.142–1.147) |
| primary_insert_long | 0.959 (0.943–0.975) | 0.955 (0.950–0.965) | 0.955 (0.933–0.974) |
| primary_insert_long_equal | 0.958 (0.953–1.228) | 0.967 (0.959–1.189) | 0.968 (0.926–0.997) |
| primary_grow_wide | 1.356 (1.271–1.359) | 1.356 (1.251–1.357) | 1.357 (1.356–1.363) |
| primary_grow_max | 1.357 (1.326–1.358) | 1.355 (1.247–1.362) | 1.357 (1.352–1.359) |
| primary_grow_mixed | 1.038 (1.037–1.058) | 1.053 (1.038–1.303) | 1.041 (1.038–1.049) |
| primary_finish_collect_walk_empty | 0.981 (0.980–1.000) | 1.000 (0.980–1.008) | 0.990 (0.987–0.991) |
| primary_list_logical_walk_large | 1.001 (0.968–1.025) | 0.978 (0.941–1.093) | 0.989 (0.963–1.019) |
| primary_collect_walk_large | 0.988 (0.914–1.079) | 1.000 (0.894–1.017) | 0.984 (0.958–1.005) |

- `grow_wide`, `grow_max`, `grow_mixed` and `insert_first` favor Makoto
  in every process.
- `insert_long` and `insert_long_equal` are the [set admission](#set-admission) cost.
- `append_mixed` measured about 1% slower in every process of the first
  two sets. The longer samples fall on both sides of one, and the cause
  has not been found.
- `finish_collect_walk_empty` is discussed [above](#completion-on-longer-walks).
- `list_logical_walk_large` and `collect_walk_large` have processes on
  both sides of one in every set.

Another large walk, `collect_walk_large_over`, showed 0.904 in a trial
run. It measured 0.999, 0.996 and 0.997×, with processes from 0.944–1.073.

Another 64 cases left the range only in the longer samples. All of
them were inside it in both earlier sets.

| Case | Full | Repeat | Longer |
| --- | ---: | ---: | ---: |
| primary_append_long | 0.990 (0.962–1.013) | 1.002 (0.976–1.126) | 1.012 (0.786–1.049) |
| primary_append_long_equal | 0.998 (0.991–1.008) | 1.001 (1.000–1.001) | 0.983 (0.961–1.027) |
| primary_insert_utf8 | 1.000 (0.999–1.000) | 0.999 (0.995–1.000) | 0.989 (0.912–1.004) |
| primary_set_query_page | 1.001 (0.997–1.006) | 1.001 (0.996–1.006) | 0.978 (0.899–1.015) |
| primary_finish_query_page | 1.002 (0.994–1.008) | 1.000 (0.986–1.006) | 1.028 (0.941–1.080) |
| primary_resident_query_page | 0.999 (0.992–1.005) | 1.003 (1.001–1.009) | 1.014 (0.944–1.091) |
| primary_set_query_absent | 1.000 (0.998–1.003) | 1.000 (0.994–1.006) | 0.985 (0.882–1.031) |
| primary_set_collect_walk_small | 0.995 (0.990–0.998) | 0.994 (0.993–0.998) | 0.989 (0.947–1.010) |
| primary_list_logical_walk_exact_cancel | 1.000 (0.996–1.006) | 1.000 (0.998–1.000) | 0.987 (0.891–1.002) |
| primary_finish_collect_walk_exact | 1.000 (0.999–1.004) | 1.000 (0.998–1.003) | 0.983 (0.953–1.050) |
| primary_universe_collect_walk_exact | 1.001 (0.997–1.002) | 1.000 (0.999–1.004) | 0.968 (0.938–1.065) |
| primary_collect_walk_exact | 0.993 (0.990–0.997) | 0.995 (0.988–0.998) | 0.986 (0.934–0.989) |
| primary_grow_direct_walk_edge | 1.000 (0.994–1.001) | 1.000 (0.998–1.002) | 0.983 (0.964–1.068) |
| primary_direct_walk_edge | 1.002 (0.998–1.005) | 0.999 (0.982–1.001) | 1.011 (0.954–1.076) |
| primary_set_collect_walk_edge | 0.998 (0.995–1.000) | 0.995 (0.987–0.999) | 0.976 (0.948–1.059) |
| primary_collect_walk_edge | 0.997 (0.991–1.000) | 0.998 (0.989–1.002) | 0.988 (0.896–1.012) |
| primary_collect_walk_double | 0.996 (0.989–0.997) | 0.995 (0.993–0.999) | 0.989 (0.975–1.071) |
| primary_set_collect_walk_clamp | 0.994 (0.993–0.997) | 0.995 (0.993–0.996) | 0.972 (0.926–1.033) |
| primary_collect_walk_clamp | 0.994 (0.982–0.997) | 0.994 (0.992–0.996) | 0.986 (0.948–1.042) |
| primary_finish_direct_walk_wide | 0.999 (0.999–1.003) | 1.000 (0.996–1.002) | 0.976 (0.960–1.018) |
| primary_finish_direct_walk_wide_cancel | 1.000 (0.997–1.002) | 1.000 (0.999–1.003) | 0.974 (0.937–1.016) |
| primary_direct_walk_wide_cancel | 1.000 (0.983–1.003) | 1.001 (0.997–1.004) | 0.973 (0.954–1.071) |
| primary_finish_logical_walk_wide | 0.999 (0.994–1.001) | 1.000 (0.995–1.024) | 0.982 (0.963–1.046) |
| primary_finish_logical_walk_wide_cancel | 1.001 (0.999–1.004) | 1.001 (0.998–1.005) | 1.013 (0.972–1.069) |
| primary_logical_walk_wide_cancel | 1.000 (0.999–1.001) | 1.001 (0.997–1.003) | 1.039 (0.936–1.069) |
| primary_collect_walk_wide | 0.994 (0.993–0.998) | 0.993 (0.991–0.997) | 0.981 (0.963–1.030) |
| primary_set_collect_walk_wide_cancel | 0.993 (0.992–0.996) | 0.994 (0.993–0.995) | 0.976 (0.916–1.003) |
| primary_finish_collect_walk_wide_cancel | 1.000 (0.999–1.001) | 0.999 (0.998–1.000) | 1.030 (0.971–1.045) |
| primary_grow_direct_walk_prefix | 1.000 (0.998–1.003) | 1.000 (0.997–1.005) | 0.989 (0.962–1.010) |
| primary_list_logical_walk_prefix | 1.000 (1.000–1.001) | 0.999 (0.997–1.001) | 1.039 (0.970–1.108) |
| primary_set_collect_walk_prefix | 1.001 (0.999–1.008) | 1.001 (0.999–1.004) | 0.977 (0.952–1.009) |
| primary_collect_walk_prefix | 1.000 (0.996–1.002) | 1.000 (1.000–1.002) | 0.983 (0.944–0.998) |
| primary_list_direct_walk_over | 1.000 (0.997–1.016) | 0.999 (0.998–1.005) | 0.981 (0.937–1.068) |
| primary_grow_logical_walk_over | 0.998 (0.997–1.007) | 1.002 (0.999–1.004) | 1.025 (0.987–1.056) |
| primary_logical_walk_over | 1.000 (0.999–1.002) | 0.997 (0.994–1.001) | 0.988 (0.951–1.079) |
| primary_set_collect_walk_over | 0.993 (0.984–0.999) | 0.992 (0.988–1.000) | 0.980 (0.942–1.015) |
| primary_collect_walk_over | 0.994 (0.990–0.999) | 0.994 (0.989–0.998) | 0.989 (0.964–1.088) |
| primary_list_direct_walk_full_equal | 1.000 (0.999–1.002) | 0.999 (0.997–1.003) | 1.013 (0.944–1.128) |
| primary_collect_walk_full_equal | 0.993 (0.992–0.997) | 0.993 (0.984–0.996) | 0.973 (0.953–1.105) |
| primary_list_direct_walk_full_reverse | 1.000 (0.999–1.001) | 1.000 (0.995–1.001) | 1.060 (0.981–1.119) |
| primary_grow_logical_walk_full_reverse | 1.001 (0.997–1.002) | 0.999 (0.997–1.001) | 0.988 (0.951–0.997) |
| primary_logical_walk_full_reverse | 1.002 (0.998–1.006) | 1.001 (0.995–1.004) | 1.014 (0.980–1.081) |
| primary_set_collect_walk_full_reverse | 0.996 (0.983–0.999) | 0.994 (0.992–1.000) | 0.967 (0.941–1.081) |
| primary_direct_walk_equal | 1.000 (0.998–1.002) | 0.999 (0.995–1.003) | 0.987 (0.943–1.022) |
| primary_logical_walk_equal | 1.000 (0.998–1.004) | 1.001 (0.998–1.002) | 1.034 (0.939–1.071) |
| primary_set_collect_walk_equal | 0.996 (0.989–1.000) | 0.993 (0.987–1.000) | 0.985 (0.964–1.056) |
| primary_collect_walk_equal | 0.995 (0.992–0.998) | 0.995 (0.987–0.999) | 0.987 (0.974–1.020) |
| primary_list_direct_walk_middle | 0.999 (0.998–1.001) | 1.002 (0.997–1.002) | 1.014 (0.959–1.071) |
| primary_grow_direct_walk_middle | 1.002 (0.997–1.003) | 1.000 (0.998–1.002) | 0.980 (0.941–1.077) |
| primary_direct_walk_middle | 1.001 (0.998–1.006) | 1.001 (0.998–1.002) | 0.988 (0.939–1.036) |
| primary_collect_walk_middle | 0.993 (0.988–0.997) | 0.994 (0.982–0.997) | 0.987 (0.933–1.033) |
| primary_list_direct_walk_end | 0.999 (0.995–1.000) | 1.000 (0.998–1.001) | 1.022 (0.962–1.045) |
| primary_logical_walk_end | 0.999 (0.991–1.003) | 1.000 (0.999–1.004) | 1.019 (0.957–1.125) |
| primary_set_collect_walk_end | 0.994 (0.990–0.998) | 0.994 (0.992–0.997) | 0.978 (0.949–1.037) |
| primary_collect_walk_end | 0.995 (0.991–1.000) | 0.995 (0.992–0.998) | 0.978 (0.932–1.021) |
| primary_list_direct_walk_near | 1.000 (0.997–1.004) | 0.998 (0.991–1.004) | 1.015 (0.943–1.131) |
| primary_direct_walk_near | 1.000 (0.998–1.002) | 1.000 (0.996–1.001) | 0.981 (0.948–1.030) |
| primary_list_logical_walk_near | 1.001 (0.998–1.003) | 1.001 (0.999–1.003) | 1.016 (0.993–1.030) |
| primary_finish_collect_walk_partial_many | 0.999 (0.995–1.002) | 1.001 (1.000–1.005) | 1.020 (0.952–1.035) |
| primary_finish_direct_walk_large | 1.000 (0.994–1.007) | 1.001 (0.995–1.055) | 0.989 (0.956–1.022) |
| primary_direct_walk_large | 1.000 (0.993–1.045) | 1.000 (0.967–1.024) | 1.013 (0.974–1.037) |
| primary_grow_direct_walk_large_over | 1.001 (0.998–1.002) | 0.997 (0.919–1.001) | 1.012 (0.961–1.058) |
| primary_list_logical_walk_large_over | 1.000 (0.998–1.005) | 1.001 (0.987–1.082) | 1.012 (0.961–1.055) |
| primary_logical_walk_large_over | 1.001 (0.993–1.053) | 0.999 (0.991–1.016) | 0.986 (0.965–1.046) |

**Repeat on a quiet machine** every case in the second table, and
`append_mixed`, `insert_long_equal`, `insert_utf8`,
`finish_collect_walk_empty`, `list_logical_walk_large`, `collect_walk_large`
and `collect_walk_large_over` from the first runs. The findings above rest
on the other cases, except that `insert_long_equal` is one of the two
slower set admission inputs.

### Repeat at lower load

[Seven sequential processes](primary-quiet.txt) of the same executable ran
on 2026-12-23 from 07:34 to 07:39. The one-minute load average was 17–21
for the first two processes and rose to 95 as other builds resumed. The
[load record](primary-quiet-load.txt) has each process. This is lower
load, not a quiet machine.

| Level | Full suite | Focused repeat | Lower load |
| --- | ---: | ---: | ---: |
| Inline (44) | 0.958–1.357 | 0.955–1.356 | 0.957–1.357 |
| Prepared walks (303) | 0.981–1.007 | 0.978–1.008 | 0.980–1.008 |
| Complete queries (41) | 0.999–1.002 | 0.998–1.003 | 0.999–1.001 |

Eight of the 388 production cases were outside 0.99–1.01. The 64 cases
that left the band only in the longer samples were all inside it.

| Case | Full | Repeat | Longer | Lower load (process range) | Reading |
| --- | ---: | ---: | ---: | ---: | --- |
| `insert_long` | 0.959 | 0.955 | 0.955 | 0.957 (0.948–0.960) | The set admission cost, in all four sets |
| `insert_long_equal` | 0.958 | 0.967 | 0.968 | 0.960 (0.761–0.965) | The same cost |
| `finish_collect_walk_empty` | 0.981 | 1.000 | 0.990 | 0.980 (0.980–1.016) | Below one in three of four sets. Cause not found |
| `collect_walk_large_over` | 0.999 | 0.996 | 0.997 | 0.985 (0.971–0.995) | Outside the band only here. Unresolved |
| `grow_mixed` | 1.038 | 1.053 | 1.041 | 1.036 (1.035–1.302) | Favors Makoto, carried by the two wide inputs |
| `insert_first` | 1.145 | 1.142 | 1.144 | 1.144 (1.143–1.149) | Favors Makoto in all four sets |
| `grow_max` | 1.357 | 1.355 | 1.357 | 1.357 (1.334–1.357) | Favors Makoto for 2^63 slots or more |
| `grow_wide` | 1.356 | 1.356 | 1.357 | 1.357 (1.329–1.358) | The same |

`append_mixed` measured 0.990 (0.986–0.995), the same 1% as in the first
two sets. `insert_utf8`, `collect_walk_large` and
`list_logical_walk_large` measured 1.000, 0.994 and 1.004. Walks that
build a set measured 0.991–1.002.

```sh
python3 -B benchmarks/makoto-port/summarize.py --primary-quiet
```

## Earlier cases

The full suite also repeats the 3,735 [earlier cases](before-primary.txt).
Their medians moved in both directions. 79 left 0.99–1.01 and 71
entered it. For 58 cases, including three queries, the process ranges of
the two suites do not overlap. Of these, 34 rose and 24 fell. The generated
Rust and C of the earlier packages did not change, so this is no evidence
of a compiler improvement or regression. The two suites used different
executables under different load, and the cause was not isolated.

## Host load

The host had 24 cores and ran unrelated builds throughout. Loads are
one-minute averages. The [raw log](primary-load.txt) also has the five- and
fifteen-minute values.

| Runs | Process | Started | Ended | Load at start | Load at end | CPU s | Elapsed s |
| --- | ---: | --- | --- | ---: | ---: | ---: | ---: |
| Full suite | 1 | 22:57:10 | 23:08:53 | 229.47 | 240.24 | 71.8 | 702.5 |
| Full suite | 2 | 22:57:10 | 23:08:32 | 229.47 | 242.47 | 71.1 | 682.1 |
| Full suite | 3 | 22:57:10 | 23:08:53 | 229.47 | 240.24 | 72.3 | 702.6 |
| Full suite | 4 | 22:57:10 | 23:08:52 | 229.47 | 240.24 | 72.0 | 701.8 |
| Full suite | 5 | 22:57:10 | 23:08:50 | 229.47 | 240.24 | 71.8 | 700.0 |
| Full suite | 6 | 22:57:10 | 23:08:49 | 229.47 | 238.52 | 71.5 | 698.4 |
| Full suite | 7 | 22:57:10 | 23:08:50 | 229.47 | 240.24 | 72.0 | 699.5 |
| Focused repeat | 1 | 22:57:10 | 23:01:42 | 229.47 | 237.70 | 24.8 | 272.3 |
| Focused repeat | 2 | 23:01:42 | 23:05:51 | 237.70 | 238.87 | 25.5 | 248.8 |
| Focused repeat | 3 | 23:05:51 | 23:09:26 | 238.87 | 221.66 | 25.1 | 214.2 |
| Focused repeat | 4 | 23:09:26 | 23:13:52 | 221.66 | 278.07 | 25.2 | 265.8 |
| Focused repeat | 5 | 23:13:52 | 23:18:08 | 278.07 | 254.38 | 24.4 | 256.5 |
| Focused repeat | 6 | 23:18:09 | 23:21:56 | 254.38 | 253.73 | 24.7 | 227.1 |
| Focused repeat | 7 | 23:21:56 | 23:26:45 | 253.73 | 294.19 | 24.6 | 288.9 |
| Longer samples | 1 | 23:08:56 | 00:10:06 | 235.98 | 250.54 | 436.2 | 3670.4 |
| Longer samples | 2 | 23:08:56 | 00:10:01 | 235.98 | 252.85 | 437.2 | 3665.3 |
| Longer samples | 3 | 23:08:56 | 00:10:15 | 235.98 | 253.62 | 437.9 | 3678.6 |
| Longer samples | 4 | 23:08:56 | 00:09:21 | 235.98 | 230.31 | 437.1 | 3625.2 |
| Longer samples | 5 | 23:08:56 | 00:10:23 | 235.98 | 252.90 | 438.5 | 3687.0 |
| Longer samples | 6 | 23:08:56 | 00:10:15 | 235.98 | 253.62 | 437.9 | 3679.1 |
| Longer samples | 7 | 23:08:56 | 00:10:20 | 235.98 | 252.29 | 437.3 | 3683.9 |

## Verification

Regeneration replays the [directory contracts](../../crates/kasumi-query/makoto/primary/src/primary.spec.mkt)
and the [ID contract](../../crates/kasumi-query/makoto/rank/src/rank.spec.mkt),
checks 18 mutated functions, verifies the release and rebuilds with its lock.
The [Lean proof](../../verification/lean/Kasumi/GroupPrimary.lean) covers
the ID order, both functions, all 64 selector combinations, the first
failure and the workspace peaks. It does not cover the generated C,
allocation or the paging of logical rows. See the
[proof boundary](../../verification/lean/README.md#proof-boundary) for
its assumptions.

## Reproduce

The host was an Apple M2 Ultra running macOS 27.3 and Rust 1.97.1.
The [paired harness](../../crates/kasumi-query/src/paired_bench.rs)
discards four warm-up pairs and alternates call order for 30 measured
pairs. The tables use the median of seven process medians. The seven
single-threaded full suites ran concurrently from one executable. The
focused runs repeated sequentially, starting alongside them. The seven
longer runs started together after the full suites. Thread CPU time
excludes scheduler delays. The query timings exclude index
construction, disk I/O and network traffic.

From the Kasumi root with [the Makoto tools](../../crates/kasumi-query/makoto/README.md#reproduce)
on the path, use the following commands or the [full suite recipe](README.md#reproduce).

```sh
set -eu
export KAMOTSU_EVIDENCE_CACHE=off
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
features=makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
python3 -B crates/kasumi-query/makoto/regenerate.py --primary
python3 -B crates/kasumi-query/makoto/regenerate.py --rank
python3 -B verification/lean/check.py
cargo test --release --locked --offline -p kasumi-query --features "$features" --lib
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_primary -- --ignored --nocapture --test-threads=1 >"target/primary-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --primary target/primary-[1-7].log
python3 -B benchmarks/makoto-port/summarize.py --primary
python3 -B benchmarks/makoto-port/summarize.py --primary --clock wall
python3 -B benchmarks/makoto-port/summarize.py --primary-replay
python3 -B benchmarks/makoto-port/summarize.py --before-primary
```

To regenerate the longer samples, run the following in a disposable
copy of the same source tree with the feature and profile settings above.

```sh
set -eu
git apply benchmarks/makoto-port/primary-long.patch
mkdir -p target
for i in 1 2 3 4 5 6 7
do
    cargo test --release --locked --offline -p kasumi-query --features "$features" --lib \
        bench_makoto_primary -- --ignored --nocapture --test-threads=1 >"target/primary-long-$i.log" 2>&1
done
python3 -B benchmarks/makoto-port/summarize.py --primary-long target/primary-long-[1-7].log
```
