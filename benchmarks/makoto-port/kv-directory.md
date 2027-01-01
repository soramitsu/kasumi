# KV directory pages

In the release profile that ships, validating a page without its hash measures
**1.559–2.896× Rust** (17.574 and 18.495 for nearly empty pages). A search
in one page measures **1.471–2.450×** and reads of a directory in memory
**1.023–2.432×**. Of 103 cases 102 are above 1. The other finds an
entry by number on a branch with few entries. It measures 0.999× and makes no
Makoto call for most entries.

Much of this gain is not particular to Makoto. The Rust searches check every
table name for UTF-8 again, the validator tests the zero tail one byte at a time,
and two reads scan from the first entry of a page.
[Against a Rust version without that work](#a-faster-rust-side) the same three
groups measure **1.388–2.056×**, **1.099–1.489×** and
**1.037–1.365×**. `makoto-directory` stays off by default.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Each figure is the median of seven process runs.

## What moved to Makoto

With `makoto-directory`, the [directory](../../crates/kasumi-kv/src/directory.rs)
of kasumi-kv calls six [Makoto functions](../../crates/kasumi-kv/makoto/README.md).
One validates a 16 KiB page after its SHA-256 check. The others find an entry by
key, number or rank, add up child counts and compare a page with the keys of its
parent. Each makes one C call per page. Rust keeps the hash, the page loads, the
cache, the errors and the loops over pages.

Before this change, no benchmark called kasumi-kv directly. The new
[one](../../crates/kasumi-kv/src/directory_bench.rs) has 67 cases for single
operations and 36 for complete reads.

## Release profile

The workspace builds releases with thin LTO and one codegen unit. The table has
geometric means over the cases of a group, with the lowest and highest case. The
columns for P cores use only pairs in which both halves ran on performance cores.
The last two columns come from [a trial](#a-faster-rust-side) in the release profile.

| Operations | Cases | Shipping, geometric mean (lowest–highest) | On P cores | LTO off, 16 units | On P cores | Faster Rust | On P cores |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Validate a page | 11 | 2.832 (1.559–18.495) | 2.830 (1.559–18.396) | 3.320 (1.978–18.196) | 3.319 (1.977–18.303) | 1.582 (1.388–2.056) | 1.580 (1.388–2.053) |
| Search a page | 22 | 2.028 (1.471–2.450) | 2.032 (1.451–2.458) | 2.268 (1.569–2.644) | 2.275 (1.564–2.656) | 1.345 (1.099–1.489) | 1.348 (1.101–1.491) |
| Select a child by key | 4 | 1.732 (1.290–2.036) | 1.735 (1.276–2.041) | 1.893 (1.385–2.185) | 1.898 (1.382–2.211) | 1.283 (1.098–1.427) | 1.284 (1.098–1.427) |
| Select a child by rank | 4 | 1.786 (1.585–2.173) | 1.787 (1.600–2.167) | 2.550 (1.986–3.123) | 2.533 (1.994–3.119) | 1.024 (0.964–1.059) | 1.027 (0.991–1.055) |
| Add up child counts | 4 | 2.058 (1.666–2.521) | 2.048 (1.658–2.522) | 2.895 (2.483–3.307) | 2.870 (2.445–3.305) | 1.090 (1.065–1.150) | 1.084 (1.052–1.161) |
| Compare with the parent's keys | 11 | 3.711 (3.300–4.771) | 3.711 (3.301–4.768) | 3.440 (3.021–4.424) | 3.448 (3.021–4.424) | 2.736 (2.502–3.088) | 2.728 (2.494–3.078) |
| Find an entry by number | 11 | 1.547 (0.999–2.854) | 1.542 (0.999–2.836) | 2.298 (1.005–3.889) | 2.296 (1.004–3.882) | 1.187 (0.956–1.360) | 1.189 (0.954–1.360) |
| Point reads | 12 | 1.479 (1.352–1.564) | 1.480 (1.351–1.566) | 1.535 (1.395–1.640) | 1.537 (1.395–1.639) | 1.189 (1.059–1.289) | 1.192 (1.059–1.290) |
| Next and previous record | 8 | 1.794 (1.416–2.432) | 1.796 (1.418–2.432) | 1.870 (1.451–2.622) | 1.872 (1.452–2.622) | 1.218 (1.134–1.365) | 1.221 (1.129–1.365) |
| Reads by rank | 8 | 1.264 (1.183–1.399) | 1.262 (1.183–1.393) | 1.277 (1.186–1.423) | 1.276 (1.186–1.423) | 1.128 (1.088–1.198) | 1.131 (1.095–1.208) |
| Walks | 8 | 1.403 (1.023–2.012) | 1.404 (1.023–2.007) | 1.369 (1.024–1.935) | 1.369 (1.024–1.935) | 1.123 (1.037–1.223) | 1.125 (1.037–1.227) |
| All | 103 | 1.927 (0.999–18.495) | 1.928 (0.999–18.396) | 2.156 (1.005–18.196) | 2.157 (1.004–18.303) | 1.358 (0.956–3.088) | 1.359 (0.954–3.078) |

- **Shipping**: control medians 0.995–1.010, single processes 0.807–1.358, pairs on P, E and both 72%, 5%, 23%, load 92–244.
- **Established**: control medians 0.989–1.012, single processes 0.794–1.246, pairs on P, E and both 71%, 4%, 24%, load 176–282.
- **Trial**: control medians 0.988–1.027, single processes 0.815–1.187, pairs on P, E and both 67%, 4%, 30%, load 228–347.

### Operations on one page

The shapes give the kind of page and of row keys: 8-byte counters, 16-byte
identifiers, the same behind a shared prefix of 24 bytes, 40 to 80 random letters, or
short tables of about twelve entries with names outside ASCII. `half` pages are
half full, and `few` pages hold a few hundred bytes. Every other page is full. Each
shape has 64 pages and 30,720 probes from a fixed seed.

| Operation | `leaf-counter` | `leaf-identifier` | `leaf-prefixed` | `leaf-text` | `leaf-tables` | `leaf-half` | `leaf-few` | `branch-counter` | `branch-prefixed` | `branch-text` | `branch-few` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `validate` | 1.642 | 1.647 | 1.559 | 2.074 | 1.804 | 2.896 | 17.574 | 1.738 | 1.645 | 2.215 | 18.495 |
| `search-hit` | 2.139 | 2.091 | 1.907 | 2.406 | 2.278 | 2.061 | 1.669 | 2.089 | 1.857 | 2.312 | 1.471 |
| `search-miss` | 2.153 | 2.099 | 1.951 | 2.450 | 2.281 | 2.066 | 1.769 | 2.104 | 1.917 | 2.348 | 1.568 |
| `range` | 3.774 | 3.786 | 3.402 | 3.594 | 4.771 | 3.751 | 3.788 | 3.861 | 3.300 | 3.448 | 3.533 |
| `nth` | 1.694 | 1.610 | 1.416 | 1.981 | 2.854 | 1.536 | 1.027 | 1.470 | 1.336 | 1.802 | 0.999 |
| `child` | – | – | – | – | – | – | – | 1.935 | 1.772 | 2.036 | 1.290 |
| `rank` | – | – | – | – | – | – | – | 1.840 | 1.607 | 2.173 | 1.585 |
| `sum` | – | – | – | – | – | – | – | 1.864 | 1.666 | 2.290 | 2.521 |

- **`validate`** checks the page. The two `few` pages are nearly all zero tail,
  which Makoto tests 64 bytes at a time and Rust one byte at a time.
- **`search`** finds the last entry at or before a key, which is on the page
  (`hit`) or not (`miss`). `child` does the same on a branch and reads the
  reference and its bounds.
- **`nth`** finds an entry by number. On `few` pages the wanted entry is mostly one of the
  stored offsets. Both sides then run the same Rust code and make no call.
- **`rank`** finds the child that holds a rank, and `sum` adds up the counts
  before a child.
- **`range`** compares the first and last key with those of the parent.

### Reads of a directory

A directory lies in memory with pages 70 percent full. The name gives the row keys and
the number of entries. A reader finds its pages in the validated page cache, except
in `get-uncached`, where it copies, hashes and validates each page.

| Read | `counter-200k` | `prefixed-200k` | `text-50k` | `counter-2k` |
| --- | ---: | ---: | ---: | ---: |
| `get-hit` | 1.547 | 1.421 | 1.518 | 1.556 |
| `get-miss` | 1.556 | 1.448 | 1.561 | 1.564 |
| `get-uncached` | 1.393 | 1.352 | 1.407 | 1.445 |
| `next` | 2.432 | 1.867 | 2.131 | 2.292 |
| `previous` | 1.556 | 1.416 | 1.449 | 1.513 |
| `descend-100` | 1.077 | 1.095 | 1.091 | 1.023 |
| `ascend-leaf` | 2.012 | 1.743 | 1.713 | 1.902 |
| `at-ordinal` | 1.276 | 1.218 | 1.218 | 1.183 |
| `ordinal-after` | 1.399 | 1.274 | 1.322 | 1.236 |

`next` and `ascend-leaf` gain most, because Makoto starts at the nearest stored
offset where the Rust code starts at the first entry. `descend-100` reads 100
records backwards. Its cursor stays in Rust and only its start calls Makoto, so
it gains least.

The lowest cases are `nth/branch-few` at 0.999, `descend-100` at 1.023–1.095 and
`nth/leaf-few` at 1.027.

## A faster Rust side

The Rust searches decode every entry in full, which checks its table name for UTF-8
again although the page is validated. The Rust validator tests the zero tail one byte at a time.
`next` and `leaf_after` do not use the stored offsets. None of that needs another
language to repair. A [private copy](kv-directory-trial.py) of the tree drops the
check, tests the tail in blocks of 64 bytes and starts both functions at the
stored offsets. Its 129 directory tests pass. The Makoto side is the same.

| Operation | `leaf-counter` | `leaf-identifier` | `leaf-prefixed` | `leaf-text` | `leaf-tables` | `leaf-half` | `leaf-few` | `branch-counter` | `branch-prefixed` | `branch-text` | `branch-few` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `validate` | 1.472 | 1.472 | 1.388 | 1.915 | 1.670 | 1.443 | 1.577 | 1.529 | 1.442 | 2.056 | 1.567 |
| `search-hit` | 1.489 | 1.469 | 1.355 | 1.365 | 1.099 | 1.475 | 1.265 | 1.459 | 1.336 | 1.346 | 1.113 |
| `search-miss` | 1.488 | 1.460 | 1.368 | 1.376 | 1.108 | 1.476 | 1.319 | 1.461 | 1.355 | 1.361 | 1.174 |
| `range` | 2.874 | 2.705 | 2.522 | 2.648 | 3.088 | 2.828 | 2.876 | 2.886 | 2.502 | 2.584 | 2.643 |
| `nth` | 1.162 | 1.196 | 1.223 | 1.280 | 1.204 | 1.255 | 0.956 | 1.201 | 1.287 | 1.360 | 1.002 |
| `child` | – | – | – | – | – | – | – | 1.427 | 1.317 | 1.312 | 1.098 |
| `rank` | – | – | – | – | – | – | – | 1.059 | 1.036 | 1.038 | 0.964 |
| `sum` | – | – | – | – | – | – | – | 1.076 | 1.065 | 1.071 | 1.150 |

| Read | `counter-200k` | `prefixed-200k` | `text-50k` | `counter-2k` |
| --- | ---: | ---: | ---: | ---: |
| `get-hit` | 1.262 | 1.208 | 1.222 | 1.272 |
| `get-miss` | 1.289 | 1.205 | 1.239 | 1.276 |
| `get-uncached` | 1.098 | 1.059 | 1.089 | 1.088 |
| `next` | 1.186 | 1.138 | 1.134 | 1.145 |
| `previous` | 1.365 | 1.282 | 1.213 | 1.300 |
| `descend-100` | 1.088 | 1.084 | 1.068 | 1.037 |
| `ascend-leaf` | 1.220 | 1.143 | 1.134 | 1.223 |
| `at-ordinal` | 1.153 | 1.088 | 1.106 | 1.095 |
| `ordinal-after` | 1.198 | 1.134 | 1.127 | 1.123 |

About two thirds of the time that Makoto saves in `search` and in the reads is thus
open to Rust as well. What remains was not split up by cause.
Two cases are below 1, `nth/leaf-few` at 0.956 (7.9 against 7.5 ns) and
`rank/branch-few` at 0.964 (25.5 against 25.4 ns). These pages have seven and five
entries on average. Probably a call costs more there than it saves.
These seven runs had the highest load of the campaign, 228–347, and wider ranges.

## Without cross-unit inlining

The port's older benchmarks set `lto=off` and 16 codegen units. That profile
slows Rust and leaves the generated C as it is, so most of its ratios are
higher than what ships.

| Operation | `leaf-counter` | `leaf-identifier` | `leaf-prefixed` | `leaf-text` | `leaf-tables` | `leaf-half` | `leaf-few` | `branch-counter` | `branch-prefixed` | `branch-text` | `branch-few` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `validate` | 2.105 | 2.089 | 1.978 | 2.329 | 2.163 | 3.293 | 17.598 | 2.239 | 2.094 | 2.495 | 18.196 |
| `search-hit` | 2.437 | 2.409 | 2.172 | 2.644 | 2.508 | 2.387 | 1.862 | 2.413 | 2.112 | 2.534 | 1.569 |
| `search-miss` | 2.439 | 2.409 | 2.208 | 2.602 | 2.537 | 2.387 | 1.975 | 2.399 | 2.153 | 2.517 | 1.677 |
| `range` | 3.561 | 3.496 | 3.227 | 3.082 | 4.424 | 3.588 | 3.589 | 3.596 | 3.150 | 3.021 | 3.307 |
| `nth` | 2.690 | 2.578 | 2.323 | 3.099 | 3.889 | 2.552 | 1.143 | 2.413 | 2.243 | 3.068 | 1.005 |
| `child` | – | – | – | – | – | – | – | 2.172 | 1.953 | 2.185 | 1.385 |
| `rank` | – | – | – | – | – | – | – | 2.795 | 2.439 | 3.123 | 1.986 |
| `sum` | – | – | – | – | – | – | – | 2.815 | 2.483 | 3.307 | 3.039 |

| Read | `counter-200k` | `prefixed-200k` | `text-50k` | `counter-2k` |
| --- | ---: | ---: | ---: | ---: |
| `get-hit` | 1.640 | 1.484 | 1.579 | 1.607 |
| `get-miss` | 1.629 | 1.488 | 1.599 | 1.637 |
| `get-uncached` | 1.457 | 1.395 | 1.430 | 1.505 |
| `next` | 2.622 | 1.995 | 2.194 | 2.490 |
| `previous` | 1.603 | 1.465 | 1.451 | 1.535 |
| `descend-100` | 1.079 | 1.090 | 1.084 | 1.024 |
| `ascend-leaf` | 1.935 | 1.689 | 1.640 | 1.763 |
| `at-ordinal` | 1.302 | 1.207 | 1.228 | 1.186 |
| `ordinal-after` | 1.423 | 1.289 | 1.350 | 1.245 |

## Is search alone worth a call?

Against the Rust code of today it is. A search takes 161–292 ns instead of 332–667 ns on
pages that are at least half full, and 39–50 ns instead of 66–82 ns on pages with a
few entries. A point read in the cache passes two or three pages and measures
1.421–1.564×. Most of that does not need another language. If Rust stopped checking table
names again, a Makoto search would measure 1.099–1.489× and a point read in the
cache 1.205–1.289×. Selection by rank would be even, at 0.964–1.059×, and would not
be worth a C boundary by itself.

These point reads find pages that the other side has just read for the same keys.
An [independent benchmark](../../docs/makoto-port-source-checks/directory-independent-OWN-RESULTS.md)
with new keys each time and a build without the feature measured them at 1.01–1.18×
against the faster Rust. They come to 0.92–1.09× if Rust also skips the
length checks of validated entries.

Validation keeps 1.388–2.056× against the faster Rust. But a page is validated only
when it is loaded. Reads without the cache also copy and hash each page. They measure
1.352–1.445× today and 1.059–1.098× against the faster Rust.

## Method

- **Pairs.** Each case alternates the order of the two sides, discards four pairs and
  reports the median ratio of 30 pairs. Each pair times one of 1, 3, 5 or 15 parts of the
  inputs, so that a batch is short enough to stay on one core.
- **Inputs in the cache.** An untimed batch of the other side precedes each
  pair. In a first campaign the second half of a pair found the inputs in the
  cache and the first did not. One read then gave 1.2 in one order and 1.6 in the
  other. Its seven [release runs](kv-directory-first.txt) finished, and it was
  stopped in the first run of the other profile.
- **A change after the second campaign.** The trial of that campaign had `rank` and `sum`
  below 1 in every shape, down to 0.669. The C read the count of each child one byte at a
  time, with a branch for each byte. Makoto now computes its place from the
  start of the entry and gets [one load](../../docs/makoto-port-compiler-notes.md#findings-of-milestone-55).
  Against the current Rust code `rank` went from 1.118–1.784 to
  1.585–2.173 and `sum` from 1.265–1.802 to 1.666–2.521.
  The [release](kv-directory-second.txt) and [other](kv-directory-second-established.txt)
  runs and three complete [trial](kv-directory-second-trial.txt) runs of that
  campaign are kept. The tables use only the third campaign.
- **Control.** After the pairs, 16 pairs time Rust against itself.
- **Core types.** The harness asks the kernel on which cores a batch ran. Batches that
  used both types are in the medians and not in the columns for P cores.
- **Results.** Before timing, every input must give the same result on both sides.

Differences within the spread of a case's control say nothing.

## Reproduce

```sh
cargo bench --locked --offline -p kasumi-kv --features makoto-directory,test-utils \
  --bench directory -- operations
cargo bench --locked --offline -p kasumi-kv --features makoto-directory,test-utils \
  --bench directory -- reads
python3 -B benchmarks/makoto-port/summarize.py --kv-directory
python3 -B benchmarks/makoto-port/summarize.py --kv-directory shipping
```

The first form of `summarize.py` prints the tables above. The second prints every case of
one profile with times, ranges, core types and controls. For the other profile
build with `CARGO_PROFILE_BENCH_LTO=off CARGO_PROFILE_BENCH_CODEGEN_UNITS=16`.
[kv-directory-trial.py](kv-directory-trial.py) makes the faster Rust side in a copy
of the tree. The raw files are the [release](kv-directory-shipping.txt), [other](kv-directory-established.txt)
and [trial](kv-directory-trial.txt) runs. The [load log](kv-directory-load.txt) has the times, exit codes and
load averages of all processes and the SHA-256 of the executables.

Measured on 24 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1 and
Apple clang 21.0.0. Unrelated work kept the one-minute load average at
92–347.
