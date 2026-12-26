# Independent check of milestone 57 (flat programs for filters)

Checked on 24 December 2026 on an Apple M2 Ultra, from a frozen copy of the tree
([hashes](predicate-independent-hashes.txt)). The checker wrote no code of the crate. Results are measured
unless they are marked "read". The implementer's documents were opened after the checks of
behaviour and proofs and before the short scans were measured.

**Results, errors, flag reads and charges are the same as in Rust. The claim that short scans
are faster is wrong.** With the feature on, a query that tests 1, 4 or 32 documents takes longer than in a
build without it, at 0.67×, 0.74× and 0.87× over seven filters, with 0.33× as the lowest.

## Cancellation and accounting

An instrumented copy of the library, built as other crates build it, logs every read of the
query's flag, field read, document loan, header read and reservation
([patch](predicate-independent-instrumentation.patch), [harness](predicate-independent-differential.rs)).
Builds with and without the feature ran the same 48,000 seeded queries: plain, cancelled at each read
(at most 400 evenly spaced reads for one query) and refused at each reservation, 3,415,484 runs in all.
[The outputs](predicate-independent-differential.txt) are identical.

- Flag reads have the same number and position, also against field reads.
- Reservations have the same number, position and size. Results, errors and their order agree.
- **Work before the first document is not the same.** The port builds its program without a flag read.

Longest time between two flag reads of a query, three processes of 15 queries
([raw](predicate-independent-latency.txt)):

| Filter | Without the feature | With it |
| --- | ---: | ---: |
| One list of 256 integers | 7.5–7.8 µs | 31.3–31.8 µs |
| 255 single tests | 10.3–10.9 µs | 32.0–32.2 µs |
| 255 lists of 256 integers | 2.0–2.1 ms | 8.2–8.3 ms |
| 255 lists, 16 decimal places | 15–42 ms | 44–64 ms |
| 255 lists of integers, each with one `1e300` | 2.1 ms | 10–25 ms |

These are wall times under load. In [CPU time](predicate-independent-preparation.txt) the program takes 5.8–6.3 ms
for the integers and 12.0–12.7 ms for numbers of 17 digits. The report gives 6.0 ms as the
cost of the largest filter, which holds for integers only.

**Two statements about memory are wrong.**

- The report and the plan say that the operands of Rust are not charged either. They are:
  `prepared_bytes` is reserved in `lib.rs` before they are prepared (read, and a test of the crate fails
  without it). Only the program is uncharged.
- The plan gives at most 0.6 MB for the program. Its vector doubles, so it keeps 0.91 MB for 255
  lists of 256 numbers and needs 1.37 MB while it grows. The peak heap of the query rose by 1.37 MB.

## Short scans

`Filter::new` builds the program and then `tests::selected` drops it when a test asks for Rust. **The Rust
side of the implementer's benchmark therefore pays for a program that a build without
the feature never makes.** `Scan::prepare` is outside its timed part, although the report says
that it is included.

[The harness](predicate-independent-short.rs) times both forms of the Rust side, seven filters, in the
release profile ([raw](predicate-independent-short-ship.txt), [other profile](predicate-independent-short-est.txt)):

| Documents | Rust as in a build without the feature | Rust as in the implementer's harness | Whole query |
| ---: | ---: | ---: | ---: |
| 1 | 0.368 (0.209–0.844) | 1.025 (0.994–1.129) | 0.669 (0.325–0.921) |
| 4 | 0.555 (0.264–0.986) | 1.088 (0.999–1.328) | 0.738 (0.334–1.003) |
| 8 | 0.660 (0.267–1.211) | 1.131 (0.995–1.455) | – |
| 32 | 0.856 (0.292–1.534) | 1.206 (0.995–1.626) | 0.869 (0.418–1.111) |
| 128 | 1.022 (0.370–1.651) | 1.253 (0.981–1.697) | – |
| 256 | – | – | 0.999 (0.724–1.123) |
| 1,000 | 1.212 (0.658–1.682) | 1.292 (0.936–1.686) | – |

The first two columns time a scan with `Scan::prepare`. Controls are 0.997–1.002. The other profile gives 0.375,
0.574, 0.867 and 1.020 for 1, 4, 32 and 128 documents, and 0.690, 0.753, 0.874 and 1.002 for whole queries.

[Separate executables](predicate-independent-off-against-on.txt) with and without the feature, seven processes
each, give 0.681, 0.748, 0.872 and 0.996 for whole queries of 1, 4, 32 and 256 documents.

- A list of 256 integers costs 25 µs to build. Its scan is still at 0.66 with 1,000 documents.
- `exists` is at 0.38 for one document. The port builds its program and drops it, since
  `gains` is asked last.
- `ROWS` is 1, with the comment that fewer documents do not repay the program. The value fits
  the biased measurement.

## Long scans and queries

[The checker's harness](predicate-independent-bench.rs), release profile, seven processes, median of 30
paired ratios of thread CPU time. The library is built as other crates build it, and the Rust side builds no
program ([raw](predicate-independent-bench-ship.txt)). The first group times prepared filters only.

| Work | Cases | Port against Rust | Below one | Port against improved Rust |
| --- | ---: | ---: | ---: | ---: |
| One document, program ready | 35 | 1.198 (0.911–1.472) | 7 | 0.944 (0.630–1.305) |
| Scan of 10,000, with the program built | 14 | 1.155 (0.955–1.415) | 3 | 0.980 (0.848–1.112) |
| Complete query over 10,000 documents | 14 | 1.015 (0.983–1.056) | 2 | – |

- Control medians are 0.999–1.001, 0.995–1.006 and 0.995–1.011.
- Below one on a document: a missing number (0.911), one missing deeper (0.939), a number with an exponent
  (0.945) and a list with one (0.954). Three more are at 0.999–1.000, which is noise.
- Below one on a scan: the exponent (0.955), the missing number (0.971) and `exists` (0.996, Rust on both sides).
- Below one in a query: the missing number (0.983) and a query without rows (1.000 rounded).
- The [improved Rust](predicate-independent-bench-hook.rs) was written by the checker. It borrows texts and
  compares numbers as words. The gain of the port thus comes from avoided copies, as the report says.

In [the other profile](predicate-independent-bench-est.txt), LTO off and 16 units, the three groups are at 1.231
(0.960–1.616), 1.166 (0.980–1.493) and 1.018 (0.983–1.051), and against the improved Rust at 0.965 and 0.993. Six, three and
two cases are below one, the same shapes as above. Control medians are 0.992–1.005.

The implementer's harness gives the implementer's numbers again: 1.188 (0.875–1.849) over 69 cases
in the [release profile](predicate-independent-rerun-ship.txt) and 1.202 (0.865–2.122) in
[the other](predicate-independent-rerun-est.txt), seven processes each. Pairs ran on P cores in 92% and 90% of cases.

| Work | Release profile | LTO off, 16 units |
| --- | ---: | ---: |
| One document | 1.246 | 1.268 |
| Scan of 10,000 documents | 1.222 | 1.231 |
| Scan of 1, 4 or 32 documents, with the biased Rust side | 1.157 | 1.173 |
| Complete query | 1.042 | 1.039 |

Load averages were 37–204 in the checker's runs, 102–147 and 71–97 in the reruns. The machine was shared throughout.

## Behaviour and tests

- The differential run above found no difference. It does not reach filters of exactly 256 nodes or 16
  levels, does not log the field reads of the narrow range path and has no archived records.
- [The crate's tests](predicate-independent-tests.txt) pass, in parallel and with one thread: 229 with the feature, 218
  without any, 474 with all, and 7 integration tests each time. The [release builds](predicate-independent-frozen-tests.txt)
  of the frozen tree pass the 229 as well.
- [Planted defects](predicate-independent-mutants.txt): of 55 in the binding and the generated C, the tests catch 46.
  One more, number 33, turned out to change nothing and is not counted.

The nine that survive:

- **Two change what a caller can observe.** Number 18 reads the flag before the field instead of after it. Number 35
  makes one read where a program that starts with nested nodes owes several, only in the build that ships.
- Three send work back to Rust without a failure: single tests on a narrow range (27), numbers of 19 bytes (42) and of 17 digits (46).
- Four are equivalent or cannot be reached: 15, 45, 47 and 51.

## Proofs and regeneration

- `regenerate.py --predicate` with the frozen compiler `v3` passes with the evidence cache off: 372
  obligations searched and replayed, 49 examples in the interpreter and natively, and 41 negative controls. The C is
  identical byte for byte ([log](predicate-independent-regenerate.log)).
- `verification/lean/check.py` passes: 332 jobs, 17,084 theorems checked for axioms, kernel replay
  ([log](predicate-independent-lean-check.log)).

Read, not measured:

- The contracts say less than the function does. That of `step` bounds the jump and does not say which
  way a test decides. A kernel that never finds a text or list value would satisfy them. The models in Lean and the tests carry this.
- The Lean models are transcriptions by hand, tied to the code by digests. They leave out the words of an instruction, the
  packed jumps and the layout of texts and lists.
- Field reads are not in the model. The README of the package says "the same number of checks before every field". The
  theorem gives the same result for every number of checks before the cancellation. The tests cover the rest.

## Source check

[110 hostile edits](predicate-independent-source-edits.py) were applied one at a time to a private copy.
`predicate_program.py` refuses 75 and accepts 35 ([raw](predicate-independent-source-edits.txt)). The crate's tests then ran
on 26 of the accepted ones ([raw](predicate-independent-accepted.txt)):

- **15 fail a test.** One makes `fallback_candidates` evaluate scans in Rust and so bypasses the port. Only
  `complete_queries_agree_at_every_check` notices it. One of the 15, the reversed order of texts, also hung a test, which was stopped after five minutes.
- 6 change no behaviour, such as an unused import or a longer Lean proof.
- **5 change behaviour and pass every test of the crate.** None is code of this milestone:
  `BoundSource` without its identity check, `validate_test` accepting arrays, `fallback_candidates`
  ignoring `allow_index_reads`, a smaller charge in `reserve_posting_id` and `RANGE_ESTIMATE_BUDGET` of 4,095.

Of the other 9, four do not build: both `extern crate ... as std`, a second file for the library test and another
version of `bigdecimal` in the lock. Four change only comments or documents. One, a definition in an unused Lean module, was not classified.

## Disagreements with the implementer's documents

1. "Scan of 1, 4 or 32 documents" at 1.16× is not the feature against a build without it. That is 0.37, 0.56 and 0.86.
2. "One document already repays the program, so every scan uses one" is wrong for every filter measured.
3. The time of a short scan does not include the preparation of the filter.
4. The memory of Rust's operands is charged.
5. The program can take 0.91 MB and 1.37 MB while it grows, not 0.6 MB.
6. The largest filter costs up to 12.7 ms of CPU time to build, not 6.0 ms, if its numbers have 17 digits.
7. The geometric mean over all 69 cases, 1.19, contains the 15 biased ones. The one-document group leaves out the
   program, which for `in` with 256 numbers takes 25 µs against 30–50 ns saved for each document.

## Not done

- Asking for the assembly behind each gain. Only the size of the kernel was looked at.
- Field reads of the narrow range path, archived records, and filters at exactly 256 nodes in the differential run.
- A repair of the threshold. A larger `ROWS` alone does not help the lists, whose cost grows with their length.
- The checker shared one target directory between three source copies for the test builds. The release builds above, from
  a directory of their own, confirm the 229 tests.
