# Count requests, posting eligibility and ordered ID pages

The [planner](../../src/group_counts.rs) can sometimes use joint
counts before it materializes candidate IDs. Four [Makoto decisions](src/request.mkt)
guide this choice under `makoto-counts`.

| Export | Returns one when |
| --- | --- |
| `ranks` | The request is unlimited or its first sort field starts with `/values/` |
| `complete` | There are zero matches or every document matches |
| `within` | The estimate is at most the budget, including equality |
| `selective` | Count planning is allowed and the selection covers at most half the collection |

The [binding](../../src/group_counts/request.rs) supplies the first
field as a callback. The generated prefix comparison calls it only
for a limited request, including a limit of zero. It checks the first
eight bytes against the big-endian literal. Short or missing fields
fail that test. The generated `selective` predicate takes a Boolean
rank flag directly. The [compiler comparison](../../../../benchmarks/makoto-port/guarded.md)
measures both changes using identical workloads.
The [later page decision](../direction/README.md) uses validated sort
keys and a group bound to decide whether a heap can prune the page.

Empty and whole selections qualify immediately. Otherwise the planner
tests the ordered upper bound against the cost of reading documents.
If that fails, it tries a classifier estimate only for eligible
selective requests. Other requests continue to the ordinary planner,
which can inspect ID shape and workspace limits.

## Ordered ID pages

After eight singleton seeds, [`OrderedRunIds::from_page`](../../src/group_counts/runs.rs)
can gather the selected IDs in a vector of borrowed references. The
executor already reserved space for the candidate set. Two decisions
control whether the page fits and how to sort it.

* `within(bytes, prepaid)` compares the full 64-bit charge from
  [`vec_bytes`](../../src/allocation.rs) with the allowance. An exact
  fit admits the page. If the charge exceeds the allowance, the caller
  uses the candidate set. A size overflow returns an error before either
  branch reads a posting.
* `small_page(ids)` accepts up to and including 1,024 gathered IDs.
  Rust checks cancellation while gathering and again after the small
  sort. For 1,025 or more IDs the [cancellable sort](../../src/cancellation.rs)
  also checks before comparisons.

On this 64-bit target the charge for 1,024 references is 8,256 bytes.
The next reference takes the charge to 16,448 bytes because the
allocator rounds the requested bytes up to a power of two before
adding 64 bytes. The empty page costs zero.

The [page proof](../../../../verification/lean/Kasumi/GroupRunPage.lean)
covers the byte charge, admission, sort cutoff and cancellation under
the stated host assumptions. [Page tests](../../src/group_counts/runs/runpage.rs)
check the order and identity of borrowed IDs. The [query tests](../../src/group_counts/makoto/ordered_pages/runpage.rs)
observe the sort path and compare the results with a scan.
The [benchmark report](../../../../benchmarks/makoto-port/runpage.md)
separates the two decisions from page construction and complete requests.

## Reproduce

With the [Makoto tools](../README.md#reproduce) on the path, run from
the Kasumi root.

```sh
KAMOTSU_EVIDENCE_CACHE=off python3 -B crates/kasumi-query/makoto/regenerate.py --request
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib request
cargo test --release --locked --offline -p kasumi-query --features makoto-counts --lib runpage
python3 -B benchmarks/makoto-port/summarize.py --runpage
python3 -B benchmarks/makoto-port/summarize.py --runpage-replay
python3 -B verification/lean/check.py
```

Regeneration checks 65 [obligations](src/request.spec.mkt) and 27
examples, rejects ten mutations and reproduces the [Rust](inline.rs)
and [C](request.c) files. The [Lean checks](../../../../verification/lean/Kasumi/GroupRequest.lean)
take the cost estimates as inputs. They assume available classification
estimates have one to eight dictionary entries. The [source checks](../../../../verification/lean/scripts/group_request.py)
bind the decisions to the generated and host functions.

The [benchmarks](../../../../benchmarks/makoto-port/README.md#count-request-and-posting-eligibility)
measure the four scalar decisions, raw field projection, posting plans
and complete requests against Rust.
