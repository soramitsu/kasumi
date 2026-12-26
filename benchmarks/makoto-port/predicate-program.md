# Flat programs for filters

In the release profile, `makoto-predicate` tests one document against a filter
**1.25×** as fast as the current Rust code, scans 10,000 prepared documents
**1.21×** as fast and runs complete queries **1.04×** as fast, geometric means over 32, 11
and 11 cases. Seven of 69 cases are below one, and the lowest has 0.88×.

**A query that tests few documents costs the same with and without the feature.** The first
version built a program for every filter and was slower there: 0.67× for one document and
0.87× for 32, as the [independent check](#independent-check-2026-12-24) found. A program is
now built only [where the documents repay it](#few-documents). The numbers for 1, 4 and
32 documents in the tables of cases are wrong as a comparison with Rust, since both
of their sides build the program.

**The gain comes from comparing without copies, not from Makoto.** The Rust code
copies every text and turns every number into a `BigDecimal` before it compares.
Rust that borrows the text and compares numbers as words is as fast as the port:
against it the port has 0.99× on documents, 0.98× on scans and 0.99× on queries.
[The comparison](#a-faster-rust-side) matters for the decision to turn the feature on.

Ratios divide Rust thread CPU time by Makoto thread CPU time. **Above one
favors Makoto.** Each figure is the median of seven process runs.

## What moved to Makoto

`makoto-predicate` changes how a query tests documents that it has to read: scans
without an index, filters that remain after an index and narrow ranges. The host turns
the prepared filter into a flat program with one instruction for each test. The nodes
`and`, `or` and `not` become jumps. For each test the host reads the field and calls
the [Makoto function](../../crates/kasumi-query/makoto/predicate/README.md) `step`,
which compares the value and returns the next test or the result.

Null, booleans and numbers compare as 64-bit words. `number` makes a word from the
text of a number, and two words are ordered as the numbers are. Texts compare as bytes.

These stay in Rust, so their cost is the same with the feature:

- Membership in an array, and constants without a word.
- Numbers with more than 17 digits, 16 decimal places or an exponent. The kernel looks
  at them first, which costs 3%.
- Filters that only test presence, booleans or membership in an array. An earlier build of
  the port ran those at 0.86–0.96, one process each.
- The scan over a learned field, which has a path of its own.

Results, errors and their order, every cancellation check and every memory
reservation are the same as before. [The plan](../../docs/makoto-port.md)
describes how that is proved and tested.

## Release profile

| Work | Cases | Shipping, geometric mean (lowest–highest) | LTO off, 16 units | Library check | Improved Rust | One call for a field |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One document | 32 | 1.246 (0.883–1.848) | 1.269 (0.864–2.126) | 1.253 (0.895–1.838) | 0.987 (0.837–1.330) | 1.231 (0.845–2.156) |
| Scan of 10,000 documents | 11 | 1.214 (0.878–1.416) | 1.216 (0.902–1.377) | 1.223 (0.889–1.384) | 0.983 (0.872–1.148) | 1.200 (0.842–1.440) |
| **Biased:** scan of 1, 4 or 32 documents, with the program built on both sides | 15 | 1.161 (0.999–1.398) | 1.176 (0.999–1.422) | 1.165 (0.998–1.407) | 0.978 (0.871–1.028) | 1.142 (0.998–1.377) |
| Complete query over 10,000 documents | 11 | 1.043 (0.966–1.146) | 1.043 (0.980–1.144) | 1.049 (0.979–1.153) | 0.994 (0.961–1.011) | 1.041 (0.966–1.124) |
| All | 69 | 1.188 (0.878–1.848) | 1.202 (0.864–2.126) | 1.194 (0.889–1.838) | 0.985 (0.837–1.330) | 1.174 (0.842–2.156) |

- **The biased row** does not compare the feature with a build without it. The means of
  *All* contain it. Without its 15 cases they are 1.195, 1.209 and 1.203 in the first
  three columns. The first row leaves out the program, which a query builds once.
- **Shipping** is the workspace release profile, with thin LTO and one codegen
  unit.
- **LTO off, 16 units** is the profile of the older reports.
- **Library check** is the release profile with the cancellation check that ships.
  In test builds, which the harness uses, `QueryCancellation::check` reads a
  second flag. Both sides make the same checks, so it favors neither.
- **Improved Rust** is a [faster Rust side](#a-faster-rust-side), with the library check.
- **One call for a field** is [another form of the port](#one-call-for-each-field), with
  the library check.

The spread of the controls, which time Rust against itself, and the machine load were:

- Shipping: 7 of 69 cases below 1; control medians 0.985–1.020, single processes
  0.727–1.445; pairs on P, E and both 70%, 4%, 27%; load 44–79
- LTO off, 16 units: 7 of 69 cases below 1; control medians 0.990–1.021, single
  processes 0.817–1.169; pairs on P, E and both 72%, 3%, 25%; load 44–79
- Library check: 8 of 69 cases below 1; control medians 0.993–1.012, single processes
  0.838–1.139; pairs on P, E and both 84%, 0%, 16%; load 32–38
- Improved Rust: 37 of 69 cases below 1; control medians 0.989–1.008, single processes
  0.871–1.133; pairs on P, E and both 83%, 0%, 16%; load 32–38
- One call for a field: 5 of 69 cases below 1; control medians 0.992–1.005, single
  processes 0.921–1.042; pairs on P, E and both 91%, 0%, 9%; load 19–33

### Cases below one

- **`missing`** (0.883 on one document, 0.878 on a scan, 0.966 in a query) compares a
  number with a field that no document has. Rust then returns before it
  converts anything. The port makes a call for the same answer, which costs 3 ns
  of 24 ns. The filter does not show that a field is absent, so it cannot choose the
  Rust code in advance.
- **`long_number`** (0.973) compares numbers of 20 digits. The kernel finds no word and
  Rust starts over.
- **`contains`** (0.999), **`exists`** (0.997 on a scan of 10,000 and 0.999 on one of
  32) run the Rust code on both sides. The difference is noise.

In the other profile, and with the library check, the same shapes are below one, with
`exists` in a query (0.996 and 0.997) and `eq_flag` (0.999), which run Rust
on both sides too.

### Cases

A document has nested fields, texts, numbers, a flag and arrays. Each shape runs over the
same documents, whose values for it pass, fail or vary. `and_8_early` fails at the first
of eight tests and `or_4_early` passes at the first of four. `and_128_hit` runs 128
tests. The time of a document is that of the filter alone.

#### One document

| Case | Makoto ns | Rust ns | Shipping | LTO off | Library check | Improved Rust | One call |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `eq_number_miss` | 37.0 | 53.5 | 1.454 | 1.563 | 1.430 | 0.975 | 1.363 |
| `eq_number_mixed` | 68.5 | 72.1 | 1.048 | 1.035 | 1.049 | 0.960 | 1.014 |
| `eq_decimal` | 55.7 | 66.5 | 1.193 | 1.239 | 1.195 | 1.023 | 1.154 |
| `eq_text_mixed` | 58.7 | 79.5 | 1.338 | 1.358 | 1.355 | 0.943 | 1.320 |
| `eq_text_miss` | 37.6 | 58.8 | 1.571 | 1.585 | 1.556 | 0.879 | 1.466 |
| `eq_flag` | 33.2 | 33.2 | 1.000 | 1.000 | 0.999 | 0.999 | 1.000 |
| `eq_null` | 49.3 | 57.5 | 1.162 | 1.130 | 1.162 | 0.837 | 1.157 |
| `ne_text` | 59.8 | 82.8 | 1.361 | 1.388 | 1.396 | 0.983 | 1.361 |
| `range_number` | 43.1 | 53.9 | 1.253 | 1.320 | 1.253 | 0.940 | 1.206 |
| `range_decimal` | 61.2 | 69.9 | 1.139 | 1.174 | 1.154 | 0.935 | 1.120 |
| `range_time` | 49.9 | 63.3 | 1.269 | 1.322 | 1.256 | 1.096 | 1.212 |
| `range_text` | 49.1 | 69.5 | 1.411 | 1.468 | 1.454 | 0.865 | 1.369 |
| `exists` | 36.1 | 36.4 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 |
| `missing` | 27.2 | 24.0 | 0.883 | 0.864 | 0.895 | 0.872 | 0.845 |
| `mistyped` | 49.8 | 73.8 | 1.457 | 1.466 | 1.497 | 0.929 | 1.411 |
| `in_numbers_3` | 76.4 | 77.8 | 1.033 | 1.083 | 1.023 | 0.879 | 1.004 |
| `in_numbers_16` | 51.3 | 82.6 | 1.584 | 1.813 | 1.579 | 0.920 | 1.529 |
| `in_numbers_256` | 62.6 | 115.8 | 1.848 | 2.126 | 1.838 | 0.897 | 1.800 |
| `in_texts_3` | 68.4 | 86.2 | 1.249 | 1.312 | 1.277 | 1.019 | 1.268 |
| `in_texts_16` | 72.8 | 89.1 | 1.219 | 1.275 | 1.251 | 1.141 | 1.230 |
| `in_texts_256` | 83.7 | 96.9 | 1.116 | 1.181 | 1.167 | 1.330 | 1.124 |
| `contains` | 126.3 | 126.8 | 0.999 | 1.000 | 0.999 | 1.000 | 1.000 |
| `long_number` | 310.6 | 301.8 | 0.973 | 0.976 | 0.971 | 0.977 | 0.970 |
| `same_field` | 76.4 | 110.1 | 1.421 | 1.379 | 1.428 | 1.081 | 2.156 |
| `and_2_hit` | 86.4 | 123.1 | 1.399 | 1.350 | 1.401 | 1.032 | 1.328 |
| `and_4_hit` | 179.6 | 247.5 | 1.352 | 1.326 | 1.355 | 1.071 | 1.290 |
| `and_8_hit` | 390.3 | 525.5 | 1.341 | 1.323 | 1.393 | 0.998 | 1.270 |
| `and_8_early` | 37.1 | 45.3 | 1.219 | 1.250 | 1.199 | 1.005 | 1.152 |
| `and_128_hit` | 6,143.2 | 8,314.8 | 1.327 | 1.308 | 1.337 | 0.991 | 1.251 |
| `or_4_early` | 37.2 | 40.6 | 1.079 | 1.100 | 1.073 | 1.070 | 1.016 |
| `or_4_late` | 181.3 | 248.1 | 1.367 | 1.311 | 1.346 | 1.049 | 1.290 |
| `nested` | 203.3 | 277.5 | 1.334 | 1.288 | 1.348 | 1.026 | 1.431 |

#### Scan of 10,000 documents

| Case | Makoto ns | Rust ns | Shipping | LTO off | Library check | Improved Rust | One call |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `eq_number_miss_10000` | 396,333.0 | 558,833.0 | 1.416 | 1.377 | 1.384 | 0.981 | 1.346 |
| `eq_text_mixed_10000` | 750,750.5 | 877,958.5 | 1.273 | 1.313 | 1.317 | 0.934 | 1.309 |
| `range_decimal_10000` | 725,937.5 | 861,333.0 | 1.145 | 1.157 | 1.157 | 0.941 | 1.106 |
| `range_text_10000` | 684,604.0 | 883,125.5 | 1.338 | 1.348 | 1.352 | 0.872 | 1.347 |
| `exists_10000` | 452,708.5 | 463,125.0 | 0.997 | 0.998 | 1.001 | 1.005 | 1.000 |
| `missing_10000` | 291,656.2 | 265,635.4 | 0.878 | 0.902 | 0.889 | 0.885 | 0.842 |
| `in_texts_16_10000` | 904,000.0 | 1,086,750.0 | 1.214 | 1.267 | 1.217 | 1.148 | 1.231 |
| `and_8_hit_10000` | 3,987,041.5 | 5,408,021.0 | 1.346 | 1.315 | 1.354 | 0.989 | 1.266 |
| `and_8_early_10000` | 462,958.0 | 549,687.5 | 1.203 | 1.220 | 1.206 | 1.014 | 1.154 |
| `or_4_late_10000` | 2,002,958.5 | 2,604,896.0 | 1.316 | 1.290 | 1.328 | 1.047 | 1.294 |
| `nested_10000` | 2,105,937.5 | 3,040,041.5 | 1.354 | 1.287 | 1.367 | 1.025 | 1.440 |

#### Scan of 1, 4 or 32 documents, with the program built

| Case | Makoto ns | Rust ns | Shipping | LTO off | Library check | Improved Rust | One call |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `eq_number_miss_1` | 222.0 | 236.1 | 1.056 | 1.084 | 1.062 | 0.976 | 1.044 |
| `range_text_1` | 179.0 | 198.2 | 1.110 | 1.146 | 1.102 | 0.939 | 1.077 |
| `exists_1` | 110.3 | 110.5 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 |
| `and_8_hit_1` | 1,050.8 | 1,171.5 | 1.108 | 1.123 | 1.118 | 1.005 | 1.077 |
| `nested_1` | 1,040.0 | 1,104.0 | 1.064 | 1.074 | 1.067 | 1.006 | 1.052 |
| `eq_number_miss_4` | 353.6 | 406.9 | 1.160 | 1.226 | 1.180 | 0.977 | 1.132 |
| `range_text_4` | 335.5 | 421.7 | 1.255 | 1.289 | 1.265 | 0.900 | 1.210 |
| `exists_4` | 227.2 | 227.9 | 1.000 | 0.999 | 1.000 | 1.000 | 0.998 |
| `and_8_hit_4` | 2,263.2 | 2,826.3 | 1.224 | 1.230 | 1.229 | 0.996 | 1.163 |
| `nested_4` | 1,679.8 | 1,974.0 | 1.166 | 1.166 | 1.169 | 1.017 | 1.187 |
| `eq_number_miss_32` | 1,478.3 | 2,059.9 | 1.372 | 1.422 | 1.359 | 0.969 | 1.299 |
| `range_text_32` | 1,990.7 | 2,685.3 | 1.398 | 1.417 | 1.407 | 0.871 | 1.360 |
| `exists_32` | 1,356.9 | 1,328.9 | 0.999 | 1.000 | 0.998 | 1.002 | 1.000 |
| `and_8_hit_32` | 13,650.8 | 18,409.3 | 1.317 | 1.315 | 1.321 | 0.992 | 1.251 |
| `nested_32` | 7,751.1 | 10,053.3 | 1.293 | 1.267 | 1.308 | 1.028 | 1.377 |

#### Complete query over 10,000 documents

| Case | Makoto ns | Rust ns | Shipping | LTO off | Library check | Improved Rust | One call |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `scan_eq_number_miss` | 2,356,000.0 | 2,551,437.5 | 1.066 | 1.075 | 1.103 | 0.975 | 1.089 |
| `scan_range_decimal` | 8,482,646.0 | 8,462,812.5 | 1.016 | 1.012 | 1.022 | 0.989 | 1.014 |
| `scan_exists` | 21,886,166.5 | 21,580,854.5 | 1.021 | 0.996 | 0.997 | 1.004 | 1.002 |
| `scan_missing` | 2,331,958.5 | 2,093,625.0 | 0.966 | 0.980 | 0.979 | 0.961 | 0.966 |
| `scan_same_field` | 18,563,937.5 | 17,733,750.0 | 1.022 | 1.030 | 1.027 | 1.001 | 1.048 |
| `scan_and` | 8,836,250.0 | 9,280,062.5 | 1.029 | 1.044 | 1.033 | 1.011 | 1.024 |
| `scan_or` | 3,442,312.5 | 3,917,041.5 | 1.141 | 1.122 | 1.153 | 1.006 | 1.120 |
| `residual_and` | 454,250.0 | 469,478.5 | 1.030 | 1.028 | 1.033 | 1.001 | 1.025 |
| `residual_or` | 208,020.8 | 244,838.6 | 1.146 | 1.144 | 1.145 | 1.009 | 1.124 |
| `residual_leaf` | 209,161.5 | 220,640.6 | 1.050 | 1.047 | 1.056 | 0.987 | 1.051 |
| `narrow_range` | 308,416.5 | 309,298.7 | 1.004 | 1.007 | 1.006 | 0.995 | 1.005 |

The cases that end in `_1`, `_4` and `_32` are biased. `Filter::new` built the program on
both sides and dropped it on the Rust side, and `Scan::prepare` was outside the timed
part. They do not show that one document repays the program. It does not, for any of the
filters of the [independent check](#independent-check-2026-12-24). [Few documents](#few-documents)
has the corrected cases.

In a complete query the documents come from memory, and the rest of the query costs the
same on both sides. The scan for a decimal range takes 0.86 ms in Rust and the query with
that filter 8.5 ms.

## Few documents

`candidates` tests all documents of a list whose length it knows. The port compares that
length with a price of the filter before it builds anything: 12 documents, one more for each
test and each text, 20 for each number and 40 for each number of an `in` list. Below the
price the filter runs in Rust. The prices come from the time to build a program, about
90 ns and 110 to 200 ns for each number, and from the 8 to 50 ns that a document saves
for each test. So one number needs 33 documents, a range of numbers 53, a text 14, and a list of 256
numbers 10,253. The rule reads only the prepared filter and the length, and the program is built at
the same point as before or not at all. No flag read and no reservation moves.

Rust here builds no program, and `Scan::prepare` is in the timed part. Geometric means
and extremes of nine filters, seven processes, before and after the rule:

| Documents | Before, release | With the rule, release | With the rule, LTO off |
| ---: | ---: | ---: | ---: |
| Scan of 1 | 0.46 (0.27–0.68) | 0.99 (0.97–1.00) | 0.99 (0.98–1.00) |
| 4 | 0.68 (0.28–0.94) | 1.00 (0.99–1.00) | 1.00 (0.99–1.00) |
| 16 | 0.91 (0.32–1.19) | 1.03 (1.00–1.18) | 1.04 (1.00–1.23) |
| 32 | 1.00 (0.38–1.26) | 1.05 (1.00–1.26) | 1.06 (1.00–1.32) |
| 64 | 1.06 (0.46–1.30) | 1.10 (1.00–1.29) | 1.13 (1.00–1.42) |
| 256 | 1.18 (0.83–1.37) | 1.21 (1.00–1.35) | 1.25 (1.00–1.49) |
| 1,024 | 1.27 (0.99–1.40) | 1.22 (1.00–1.37) | 1.26 (1.00–1.53) |
| Query over 1 | 0.77 (0.33–0.97) | 1.00 (1.00–1.00) | 1.00 (1.00–1.00) |
| 4 | 0.85 (0.37–0.99) | 1.00 (1.00–1.00) | 1.00 (1.00–1.00) |
| 32 | 0.95 (0.55–1.05) | 1.00 (1.00–1.02) | 1.00 (1.00–1.01) |
| 256 | 1.03 (0.96–1.10) | 1.04 (1.00–1.09) | 1.03 (1.00–1.10) |

The rule gives some gains up. A list of 256 numbers had 1.36× over 1,024 documents and now
stays in Rust. What its search saves depends on the values, down to nothing, so its price
is the time to build it over the smallest saving. A lower price would win this case
and lose others.

The first document pays for the decision itself: the scan of one document that only tests
presence has 0.97×, a few nanoseconds. The 53 cases over one prepared document and over 10,000
are unchanged within the noise ([raw](predicate-rule-shipping.txt)).

## A faster Rust side

[predicate-trial.py](predicate-trial.py) puts [other Rust
code](predicate-improved.rs) in a copy of the tree. It walks the same tree with the
same checks. A prepared test keeps its constants as words or borrowed texts, and a
value is compared without a copy, with the function `number` written in Rust.
The random filters and single tests of the differential test pass with it. On 69 cases
the port has 0.985× of its speed, 0.837–1.330, and 37 are below one.

- **One test** favors this Rust code, at 0.84–1.02 except for `range_time` with 1.10. The
  port executes 69–122 more instructions, for the call and what it passes.
- **Several tests** are equal, at 0.99–1.08. The port executes 30–45 more
  instructions for each test and does not recurse.
- **`in` with texts** favors the port, at 1.02, 1.14 and 1.33 with 3, 16 and 256 texts,
  although it executes more instructions. It keeps the texts in one buffer and ends the
  search at the first equal one. Which of the two matters was not separated.

Instructions on P cores, with the library check:

| Test | Rust today | Port | Improved Rust |
| --- | ---: | ---: | ---: |
| `eq_text_miss` | 982 | 632 | 520 |
| `range_text` | 1,188 | 708 | 585 |
| `range_number` | 866 | 630 | 537 |
| `in_numbers_256` | 1,803 | 705 | 607 |
| `and_8_hit` | 8,245 | 6,155 | 5,837 |

What the port adds over such Rust code is the proof, not speed. This code is not in the
tree.

## One call for each field

A second form of the kernel runs all consecutive tests of one field in one call and
returns the number of checks that the host owes. It has 1.174× over all cases, where
the port has 1.194× with the same check. It gains where a filter has several
conditions on one field, 2.16 instead of 1.43 for `same_field` with three, and in
`nested`, 1.43 instead of 1.35. Of the 69 cases 56 are slower, by at most 9%.

It also reads the cancellation flag for all these tests after the comparisons instead of
between them. The outcome is the same and the order is not.
The port therefore keeps one call for each test. [predicate-loop.patch](predicate-loop.patch)
has the other form.

## Cancellation and memory

Every point where the two sides read the flag while they test a document:

| Point | Rust | Port |
| --- | --- | --- |
| A node `and`, `or`, `not`, all or a test | One read in `Scan::evaluate` before anything else | One read for each node on the way of a jump, before the next field is read |
| A test, after its field is read | One read in `PreparedTest::evaluate` | One read before the kernel is called |
| Membership in an array | One more read for each element | The same Rust code |
| A number without a word | – | None: the read of the test is already made, and Rust evaluates it with a flag that is never set |

The sequences are identical, also against the reads of fields. The checks around them, one on
entry to `candidates` and those of the reader of each document, are the same code.
Neither side reserves memory here.

Preparing differs in two ways.

- **Time.** Rust prepares the operands without a check, and the port then builds the program
  without one, where the documents repay it. The figures of this paragraph are those of the
  version that built every program. It takes 27 µs of CPU time for 255 tests of one number, where
  `Scan::prepare` takes 21 µs. For 255 lists of 256 numbers it takes 5.8–6.3 ms with
  integers and 12.0–12.7 ms with 17 digits. `Scan::prepare` takes 2.0 ms for the integers.
  A query can notice a cancellation that much later. The longest time between two
  reads was 8.2–8.3 ms with integers, against 2.0–2.1 ms in Rust, and 44–64 ms against
  15–42 ms with 16 decimal places, wall time under load.
- **Memory.** The operands of Rust are charged: `prepared_bytes` in `lib.rs` is reserved before
  they are prepared. The program is not. It has at most 256 instructions of 56 bytes, 8 bytes for
  each listed value and 64 KiB of texts. For the largest filter it keeps 0.91 MB. Its vector
  doubled while it grew, which raised the peak heap of the query by 1.37 MB. It is now
  reserved at its exact size.

The [rule for few documents](#few-documents) bounds both. A scan refuses more than
`max_query_candidates` documents before the program is built, 100,000 by default, and those
repay at most 2,499 listed numbers. So the filter of 255 lists of 256 numbers never gets a program under the
default limits. [Measured again](predicate-rule-latency.txt) with [the harness of the
check](predicate-rule-latency.rs), over one document:

| Filter | Longest time between reads, without the feature | With it | Peak heap |
| --- | ---: | ---: | --- |
| 255 single tests | 10.2–22.5 µs | 10.2–22.5 µs | equal |
| 255 lists of 256 integers | 2.04–2.07 ms | 2.03–2.06 ms | equal |
| 255 lists, 16 decimal places | 23–52 ms | 13–50 ms | equal |

Over 100,000 documents, nine lists of 256 numbers are the most that still get a program. The
peak heap rises by 9 KB there, and by 344 KB for 120 lists of 256 texts of two bytes. These
bytes are not charged. The time that such a build adds is not measured: at a load of
280–314 the longest gap in a scan of that size is an interruption, also where no program is
built.

## Method

- **Pairs.** Release builds, four warm-up pairs and thirty measured pairs in
  alternating order, 15 control pairs of Rust against itself, seven processes
  for each column. A figure is the median of the seven medians of paired ratios
  of thread CPU time.
- **Same code on both sides.** Both sides of a pair run the same machine code of the
  loop and choose by their prepared filter. Before the timing both must give the same result for
  each document.
- **Load.** One or two processes ran at once, together with unrelated work, at loads
  of 19–79.
- **Source.** All executables come from one frozen copy. Its `kasumi-query` is that of the
  tree, except for a file of tests that was extended later and is in none of them. The
  SHA-256 over its sources, by file, is
  `95f10fc89c04736db8a2cdcc9bf7b77032f680fd995345d2b8a86b5648ef34e5`.

## Reproduce

```sh
cargo test --release --locked --offline -p kasumi-query --features makoto-predicate --lib \
  -- --ignored --nocapture --test-threads=1 bench_makoto_predicate
python3 -B benchmarks/makoto-port/summarize.py --predicate
python3 -B benchmarks/makoto-port/summarize.py --predicate shipping
```

The cases for [few documents](#few-documents) are `bench_makoto_predicate_short`, in
[before](predicate-short-before.txt), [release](predicate-short-shipping.txt) and [other
profile](predicate-short-established.txt), at loads of 187–252
([log](predicate-short-load.txt)).

The first form of `summarize.py` prints the tables above, the second every case
of one column with times, ranges, instructions and controls. For the other profile set
`CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`.
[predicate-trial.py](predicate-trial.py) turns a copy of the tree into the three
trials. The raw files are the [release](predicate-shipping.txt), [other
profile](predicate-established.txt), [library check](predicate-plain.txt), [improved
Rust](predicate-improved.txt) and [one call](predicate-loop.txt) runs. The [load
log](predicate-load.txt) has the times, exit codes and load averages of all processes
and the SHA-256 of the executables.

Measured on 24 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1
and Apple clang 21.0.0. All results are the implementer's, except where the text names the
independent check.

## Independent check, 2026-12-24

[An independent check](../../docs/makoto-port-source-checks/predicate-independent-OWN-RESULTS.md) repeated the
measurements with a harness of its own. It found the results, errors, flag reads and charges
of a query equal to those of Rust in 3,415,484 instrumented runs of a library that is not
built for tests. It contradicts this report on short scans, on the cost of the program and on
its memory. The sentences above are corrected. The tables of cases are as they were, with the biased
ones marked. What follows describes the version before [the rule for few
documents](#few-documents).

**Short scans are slower.** Rust here builds no program, as in a build without the feature.
Seven filters, release profile, seven processes ([raw](../../docs/makoto-port-source-checks/predicate-independent-short-ship.txt)):

| Documents | Scan with `Scan::prepare` | The same with the program built on both sides | Whole query |
| ---: | ---: | ---: | ---: |
| 1 | 0.368 (0.209–0.844) | 1.025 (0.994–1.129) | 0.669 (0.325–0.921) |
| 4 | 0.555 (0.264–0.986) | 1.088 (0.999–1.328) | 0.738 (0.334–1.003) |
| 8 | 0.660 (0.267–1.211) | 1.131 (0.995–1.455) | – |
| 32 | 0.856 (0.292–1.534) | 1.206 (0.995–1.626) | 0.869 (0.418–1.111) |
| 128 | 1.022 (0.370–1.651) | 1.253 (0.981–1.697) | – |
| 256 | – | – | 0.999 (0.724–1.123) |
| 1,000 | 1.212 (0.658–1.682) | 1.292 (0.936–1.686) | – |

Separate executables with and without the feature gave 0.681, 0.748, 0.872 and 0.996 for whole
queries over 1, 4, 32 and 256 documents. A list of 256 integers costs about 25 µs to
build. A filter that only tests presence pays for a program that is then dropped, since
the port asks last whether the program gains anything.

**Other groups agree in direction.** The harness of the check measured 1.198 for one
document without the program, 1.155 for scans of 10,000 and 1.015 for complete queries over
10,000, and 0.944 and 0.980 against its own Rust without copies. The harness
of this report gave it 1.188 over the same 69 cases again.

**The contracts say less than the function does.** The contract of `step` bounds the jump
and does not say which way a test decides. The Lean models and the tests carry that.
The Lean theorem gives the same result for every number of checks before the
cancellation. It has no field reads, so that a check comes before or after a field is
tested and not proved.
