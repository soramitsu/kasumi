# Row blocks of frozen runs

In the release profile that ships, encoding a block measures **0.851–2.256× Rust**
and decoding one **0.938–2.494×**, geometric means 1.397 and 1.422. Building key
heads measures **0.842–5.697×**, a search with heads **0.878–1.223×** and one
without them **1.089–1.299×**. Checking and indexing a plain block measures
**0.779–1.070×**, 0.952 in the mean, and so costs time. Of 83 cases 56 are above 1.

In [complete stores](#complete-stores) none of this shows. Loads, commits and reads
measure 1.001–1.104×, and Rust against a second copy of itself 0.976–1.076×. Imports
measure 0.96×, which their control does not support either.

The gains are not particular to Makoto. Coding gains from copying short runs in blocks
of 16 bytes, which Rust can do as well, [even without
`unsafe`](#independent-check-2026-12-24). Searches and key heads
gain where two loops of the Rust code could be better, in safe Rust. [Against such
Rust code](#a-faster-rust-side) encoding measures **0.911** in the mean, decoding **0.900**,
key heads 1.041 and searches 0.947 and 0.987. `makoto-blocks` stays off by default.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Each figure is the median of seven process runs.

## What moved to Makoto

With `makoto-blocks`, [kasumi-frozen-run](../../crates/kasumi-frozen-run/src/read.rs)
calls five [Makoto functions](../../crates/kasumi-frozen-run/makoto/README.md).
They encode and decode the prefix coding of a block, check and index a plain
one, build the four-byte key heads and search a block. Each makes one C call per
block. Rust keeps the files, SHA-256, LZ4 and Zstandard, the directory, the buffers
and the errors.

The crate had no benchmark of these functions. The new
[one](../../crates/kasumi-frozen-run/src/blocks_bench.rs) has 83 cases.

## Release profile

The workspace builds releases with thin LTO and one codegen unit. The table has
geometric means over the cases of a group, with the lowest and highest case. The
column for P cores uses only pairs in which both halves ran on performance cores.
The last three columns are [trials](#a-faster-rust-side) in the release profile.

| Operation | Cases | Shipping, geometric mean (lowest–highest) | On P cores | LTO off, 16 units | Safe Rust changes | Also a branching search | Safe changes and 16-byte moves |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Encode a block | 13 | 1.397 (0.851–2.256) | 1.399 (0.851–2.279) | 2.631 (1.044–4.548) | 1.394 (0.850–2.323) | 1.396 (0.848–2.307) | 0.911 (0.674–2.169) |
| Decode a block | 13 | 1.422 (0.938–2.494) | 1.425 (0.938–2.499) | 2.033 (1.023–3.583) | 1.416 (0.906–2.564) | 1.408 (0.905–2.526) | 0.900 (0.785–1.027) |
| Check and index a plain block | 13 | 0.952 (0.779–1.070) | 0.953 (0.779–1.072) | 1.893 (1.162–3.027) | 0.966 (0.779–1.071) | 0.965 (0.789–1.071) | 0.966 (0.779–1.072) |
| Build key heads | 10 | 1.293 (0.842–5.697) | 1.296 (0.847–5.702) | 1.618 (1.177–5.496) | 1.041 (0.845–1.625) | 1.041 (0.851–1.589) | 1.041 (0.842–1.602) |
| Search with heads | 24 | 1.033 (0.878–1.223) | 1.031 (0.869–1.222) | 1.059 (0.898–1.232) | 1.031 (0.866–1.226) | 0.947 (0.865–1.035) | 1.033 (0.872–1.224) |
| Search without heads | 10 | 1.213 (1.089–1.299) | 1.209 (1.068–1.304) | 1.236 (1.128–1.341) | 1.217 (1.108–1.308) | 0.987 (0.962–1.015) | 1.222 (1.111–1.300) |
| All | 83 | 1.177 (0.779–5.697) | 1.178 (0.779–5.702) | 1.588 (0.898–5.496) | 1.148 (0.779–2.564) | 1.092 (0.789–2.526) | 1.002 (0.674–2.169) |

- **Shipping**: control medians 0.986–1.009, single processes 0.866–1.113, pairs on P, E and both 71%, 11%, 18%, load 77–86.
- **Established**: control medians 0.987–1.018, single processes 0.887–1.165, pairs on P, E and both 75%, 9%, 16%, load 79–93.
- **Safe changes**: control medians 0.991–1.011, single processes 0.889–1.151, pairs on P, E and both 74%, 11%, 14%, load 79–94.
- **Branching search**: control medians 0.985–1.021, single processes 0.838–1.233, pairs on P, E and both 74%, 11%, 14%, load 133–202.
- **16-byte moves**: control medians 0.992–1.012, single processes 0.817–1.139, pairs on P, E and both 73%, 12%, 15%, load 79–94.

A [repeat](frozen-blocks-repeat.txt) of the shipping runs with the same executable at a load
of 35 to 42 gave the same group means within 0.012. Every case came out within 4%.

A build without the feature runs the same Rust code. It takes 0.998 times as long as
the Rust half of the pairs in the release profile and 0.993 times in the other, geometric
means of three processes each. The feature does not slow the reference.

### Cases

Each shape has 64 blocks from a fixed seed, `few` and `one` some thousands. Blocks hold up
to 32 KiB of rows.

| Shape | Rows | Keys and values |
| --- | ---: | --- |
| `documents` | 38 | A shared collection and a random ID, values of 100 to 1,500 bytes, as in the documents of `live-bench` |
| `entries` | 552 | Its index entries: about 40 bytes with a shared start, up to 16 bytes of value |
| `mixed` | 129 | A quarter documents, the rest index entries |
| `counter` | 1,820 | Consecutive 8-byte numbers, 4 bytes of value |
| `identifier` | 1,092 | 16 random bytes, 8 bytes of value |
| `tiny` | 4,096 | Two bytes, no value |
| `text` | 380 | 40 to 80 random letters, up to 40 bytes of value |
| `shared` | 137 | 200 shared bytes and 16 random ones, 16 bytes of value |
| `deep` | 30 | 1,040 bytes, of which the last 16 differ, 16 bytes of value |
| `large` | 3 | 16 random bytes, 9,000 bytes of value |
| `border` | 1,425 | One key of another kind, then keys whose first eight bytes after the marker are equal |
| `few` | 6 | Index entries of a short block, 375 bytes of rows |
| `one` | 1 | One index entry |

| Operation | `documents` | `entries` | `mixed` | `counter` | `identifier` | `tiny` | `text` | `shared` | `deep` | `large` | `border` | `few` | `one` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `encode` | 0.922 | 2.123 | 1.463 | 1.505 | 2.224 | 1.068 | 1.047 | 1.458 | 2.256 | 0.999 | 1.575 | 1.630 | 0.851 |
| `decode` | 1.083 | 2.494 | 1.557 | 2.061 | 1.980 | 1.258 | 1.234 | 1.242 | 1.029 | 0.992 | 2.061 | 1.495 | 0.938 |
| `index` | 0.928 | 0.987 | 0.949 | 1.016 | 0.987 | 1.000 | 0.890 | 0.948 | 0.977 | 0.779 | 1.070 | 0.856 | 1.029 |
| `heads` | 1.074 | 1.160 | 0.951 | 0.939 | 1.047 | 0.842 | 0.997 | 2.266 | 5.697 | – | 1.036 | – | – |
| `find-hit` | 1.056 | 1.054 | 1.142 | 0.993 | 1.011 | 0.961 | 1.223 | 1.057 | 0.958 | 1.106 | 1.163 | 1.006 | – |
| `find-miss` | 1.059 | 1.113 | 1.123 | 0.955 | 0.914 | 0.923 | 1.182 | 0.929 | 0.878 | 0.942 | 1.099 | 1.032 | – |
| `find-first` | 1.089 | 1.183 | 1.192 | 1.186 | 1.268 | 1.180 | 1.231 | 1.267 | 1.299 | – | 1.245 | – | – |

- **`encode`** and **`decode`** gain most with many short keys, prefixes and values,
  where Rust calls `memcpy` and checks the capacity for each part of a row. With
  documents most of the time goes into copying values. Both sides call `memcpy` there.
- **`index`** does the same checks as Rust and compares keys with `memcmp`, as Rust
  does. Makoto needs about eight more instructions a row, for ranges that it has proved
  and that the C tests again.
- **`heads`** compares the first and last key. Rust does that byte by byte, Makoto
  up to 64 bytes at a time. This decides `shared` and `deep`. In the others the
  time goes into the heads, where the two are about even, except for
  `tiny`, whose keys are shorter than a head.
- **`find-hit`** and **`find-miss`** search with heads for keys that are in the
  block or not. **`find-first`** is the search before the fourth read of a block, which
  has no heads yet. Both sides execute about the same instructions. The standard library's
  `binary_search_by` chooses the next half with a conditional select, so each row is
  loaded after the comparison before it has finished. The Makoto loop branches, and the
  processor starts on the next row early. More steps gain more.

### Losses

| Case | Ratio (lowest–highest process) | Makoto CPU ns | Rust CPU ns |
| --- | ---: | ---: | ---: |
| `index/large` | 0.779 (0.762–0.779) | 23.4 | 18.2 |
| `heads/tiny` | 0.842 (0.836–0.848) | 902.8 | 758.6 |
| `encode/one` | 0.851 (0.846–0.861) | 20.8 | 17.7 |
| `index/few` | 0.856 (0.848–0.860) | 35.6 | 30.5 |
| `find-miss/deep` | 0.878 (0.866–0.914) | 103.3 | 89.9 |
| `index/text` | 0.890 (0.886–0.893) | 1,175.1 | 1,048.2 |
| `find-miss/identifier` | 0.914 (0.911–0.930) | 69.3 | 63.9 |
| `encode/documents` | 0.922 (0.910–0.957) | 890.6 | 822.3 |
| `find-miss/tiny` | 0.923 (0.909–0.935) | 70.8 | 65.2 |
| `index/documents` | 0.928 (0.924–0.935) | 315.1 | 294.3 |
| `find-miss/shared` | 0.929 (0.921–0.933) | 62.1 | 58.0 |
| `decode/one` | 0.938 (0.932–0.942) | 28.6 | 26.9 |
| `heads/counter` | 0.939 (0.840–0.945) | 450.7 | 428.5 |
| `find-miss/large` | 0.942 (0.936–0.954) | 24.7 | 23.2 |
| `index/shared` | 0.948 (0.942–0.959) | 1,016.9 | 959.0 |
| `index/mixed` | 0.949 (0.899–0.952) | 634.1 | 604.8 |
| `heads/mixed` | 0.951 (0.932–0.977) | 52.1 | 49.0 |
| `find-miss/counter` | 0.955 (0.947–0.957) | 66.7 | 63.6 |
| `find-hit/deep` | 0.958 (0.948–1.056) | 86.5 | 82.0 |
| `find-hit/tiny` | 0.961 (0.952–0.971) | 68.4 | 65.6 |
| `index/deep` | 0.977 (0.974–0.985) | 859.4 | 845.1 |
| `index/entries` | 0.987 (0.890–0.989) | 1,867.2 | 1,838.5 |
| `index/identifier` | 0.987 (0.843–0.990) | 3,122.4 | 3,091.1 |
| `decode/large` | 0.992 (0.984–1.022) | 784.5 | 786.5 |
| `find-hit/counter` | 0.993 (0.985–1.039) | 63.6 | 63.5 |
| `heads/text` | 0.997 (0.987–1.002) | 98.6 | 98.3 |
| `encode/large` | 0.999 (0.987–1.014) | 606.1 | 607.4 |

Seven of these cases pass blocks with one to six rows, where the constant cost of a call
counts. Eight more are searches, which lose up to 13 ns. Another seven are the check of
plain blocks, which has about eight more instructions a row.

## Complete stores

The crate's `live-bench` and `cold-lookup` examples run the complete store. Each round starts
a build with the feature, one without it and a second copy of the latter as control, in
rotating order. The table has the CPU time of a process or operation, and the median of the
ratios within a round, with the lowest and highest. The last column divides the
instructions of the whole process in the same way.

Release profile, seven rounds:

| Workload | CPU with Makoto | CPU with Rust | Ratio (range) | Control (range) | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| Import sorted rows, LZ4 | 1.75 s | 1.68 s | 0.960 (0.899–1.178) | 1.041 (0.935–1.171) | 0.977 |
| Import sorted rows, Zstandard | 4.02 s | 3.92 s | 0.959 (0.945–0.997) | 1.032 (0.932–1.051) | 0.991 |
| Load and checkpoint | 4.76 s | 4.8 s | 1.011 (0.842–1.115) | 1.009 (0.822–1.064) | 0.996 |
| Small commits | 98.2 ms | 108 ms | 1.104 (0.949–1.748) | 1.076 (0.986–1.564) | 1.003 |
| Cold point read, LZ4 | 44.3 µs | 44.7 µs | 1.001 (0.905–1.113) | 0.976 (0.889–1.025) | 0.995 |
| Cold point read, Zstandard | 60.1 µs | 61.7 µs | 1.029 (0.991–1.182) | 1.033 (0.973–1.058) | 0.998 |
| Point read, 4 MiB cache | 36.6 µs | 36.8 µs | 1.002 (0.967–1.041) | 0.994 (0.978–1.121) | 0.995 |
| Point read, 64 MiB cache | 11.3 µs | 11.9 µs | 1.022 (0.853–1.102) | 1.003 (0.894–1.058) | 0.998 |
| Full scan | 117 ms | 117 ms | 1.026 (0.843–1.198) | 0.994 (0.883–1.212) | 0.995 |

- **Reads and commits.** No difference stands out from the control. A cold read takes about
  44 µs. Decoding its block takes about 1 µs of that and a search 0.1 µs. The rest is
  system calls, SHA-256 and LZ4. The feature adds less than 0.6% to the instructions of a
  read process.
- **Imports.** Importing 200,000 sorted rows took 4% more CPU time with the feature, within
  the range of the [control](#independent-check-2026-12-24), and
  2.3% (LZ4) and 0.9% (Zstandard) more instructions. The ported functions do not cause
  this. In a scratch build that switches them all between Makoto and Rust at run time, nine
  alternating [rounds](frozen-blocks-import-switched.txt) gave equal instructions (1.000
  and 0.999) and CPU ratios of 1.030 and 0.990. So the difference lies in other code of the two
  executables. It is absent in the other profile. The cause was not traced.
- **Files.** Importing the same rows with both builds gives run files that are equal byte
  for byte, 110 MB with LZ4 and 61 MB with Zstandard. Each build reads the store of the
  other.

With `lto=off` and 16 codegen units:

| Workload | CPU with Makoto | CPU with Rust | Ratio (range) | Control (range) | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| Import sorted rows, LZ4 | 2.27 s | 2.05 s | 0.996 (0.857–1.070) | 0.973 (0.945–1.087) | 1.000 |
| Import sorted rows, Zstandard | 4.38 s | 4.53 s | 1.035 (0.965–1.096) | 0.980 (0.927–1.026) | 1.000 |
| Load and checkpoint | 5.67 s | 6 s | 1.039 (0.965–1.070) | 1.019 (0.843–1.508) | 1.010 |
| Small commits | 129 ms | 124 ms | 0.955 (0.321–1.121) | 1.044 (0.803–2.326) | 1.005 |
| Cold point read, LZ4 | 59.7 µs | 60.4 µs | 1.028 (0.923–1.047) | 0.990 (0.948–1.011) | 1.011 |
| Cold point read, Zstandard | 61.3 µs | 62.1 µs | 0.997 (0.921–1.038) | 0.985 (0.942–1.143) | 1.008 |
| Point read, 4 MiB cache | 47 µs | 47.7 µs | 1.015 (0.999–1.067) | 0.984 (0.933–1.086) | 1.021 |
| Point read, 64 MiB cache | 12.9 µs | 12.7 µs | 0.998 (0.847–1.143) | 1.006 (0.915–1.040) | 1.011 |
| Full scan | 124 ms | 133 ms | 1.043 (0.913–1.146) | 1.043 (0.881–1.087) | 1.021 |

## A faster Rust side

Three [private copies](frozen-blocks-trial.py) of the tree change only the Rust code.
The tests that use blocks pass in each. There every Makoto call also runs the changed
Rust code and compares the results.

- **Safe changes.** `build_heads` compares eight bytes at a time, with the function that
  the encoder already has, and a row header is appended at once instead of in
  three parts. The first takes the gain of `heads` from 1.293 to 1.041. The second
  changes nothing measurable.
- **Branching search.** `find` also halves the rows in a loop of its own, which branches on
  each comparison and stops at the key. This takes the whole gain. Searches with heads
  measure 0.947 against it and those without 0.987. The loop is eight lines of safe Rust
  and would make reads of cached blocks faster without Makoto.
- **16-byte moves.** With the safe changes, the coders write through pointers and copy
  runs of up to 64 bytes in blocks of 16, as the Makoto code does. This version uses
  `unsafe`. The [independent check](#independent-check-2026-12-24) did it without.

Safe changes and the branching search:

| Operation | `documents` | `entries` | `mixed` | `counter` | `identifier` | `tiny` | `text` | `shared` | `deep` | `large` | `border` | `few` | `one` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `encode` | 0.926 | 2.167 | 1.455 | 1.500 | 2.203 | 1.057 | 1.014 | 1.435 | 2.307 | 0.999 | 1.574 | 1.677 | 0.848 |
| `decode` | 1.061 | 2.526 | 1.450 | 2.064 | 1.971 | 1.258 | 1.214 | 1.242 | 1.030 | 0.987 | 2.061 | 1.510 | 0.905 |
| `index` | 0.929 | 1.016 | 0.966 | 1.018 | 0.992 | 1.065 | 0.891 | 0.962 | 0.979 | 0.789 | 1.071 | 0.885 | 1.028 |
| `heads` | 0.952 | 1.062 | 0.979 | 0.934 | 1.060 | 0.851 | 1.008 | 1.079 | 1.589 | – | 1.038 | – | – |
| `find-hit` | 0.957 | 0.989 | 1.035 | 0.915 | 0.979 | 0.909 | 0.966 | 0.995 | 0.898 | 0.865 | 0.969 | 0.896 | – |
| `find-miss` | 0.960 | 0.985 | 1.012 | 0.918 | 1.000 | 0.918 | 0.975 | 1.007 | 0.884 | 0.875 | 0.956 | 0.902 | – |
| `find-first` | 0.997 | 0.977 | 0.989 | 1.001 | 0.987 | 0.979 | 1.015 | 0.963 | 1.000 | – | 0.962 | – | – |

Safe changes and 16-byte moves:

| Operation | `documents` | `entries` | `mixed` | `counter` | `identifier` | `tiny` | `text` | `shared` | `deep` | `large` | `border` | `few` | `one` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `encode` | 0.929 | 0.674 | 0.806 | 0.776 | 0.791 | 0.767 | 0.821 | 1.113 | 2.169 | 0.997 | 0.923 | 0.803 | 0.858 |
| `decode` | 0.932 | 0.918 | 0.866 | 0.910 | 1.027 | 0.911 | 0.792 | 0.893 | 0.928 | 0.992 | 0.913 | 0.785 | 0.862 |
| `index` | 0.923 | 1.013 | 0.970 | 1.018 | 0.992 | 1.065 | 0.891 | 0.979 | 0.980 | 0.779 | 1.072 | 0.886 | 1.037 |
| `heads` | 0.955 | 1.063 | 0.971 | 0.932 | 1.051 | 0.842 | 1.010 | 1.086 | 1.602 | – | 1.048 | – | – |
| `find-hit` | 1.058 | 1.055 | 1.141 | 0.988 | 1.012 | 0.962 | 1.224 | 1.052 | 0.955 | 1.099 | 1.154 | 1.013 | – |
| `find-miss` | 1.056 | 1.110 | 1.122 | 0.951 | 0.916 | 0.922 | 1.181 | 0.932 | 0.872 | 0.949 | 1.121 | 1.033 | – |
| `find-first` | 1.111 | 1.196 | 1.180 | 1.218 | 1.288 | 1.180 | 1.223 | 1.270 | 1.300 | – | 1.267 | – | – |

With the moves Rust encodes everything but keys with long shared prefixes faster
than Makoto, by 1.21× in the mean of those eleven shapes, and decodes everything but
random 16-byte keys at least as fast. The instructions per row show the difference:

| Case | Makoto | Rust | Rust with moves |
| --- | ---: | ---: | ---: |
| `encode/entries` | 166 | 140 | 97 |
| `encode/counter` | 87 | 108 | 65 |
| `encode/identifier` | 91 | 119 | 69 |
| `encode/deep` | 660 | 1110 | 1075 |
| `decode/entries` | 170 | 195 | 129 |
| `decode/counter` | 155 | 193 | 113 |
| `decode/identifier` | 159 | 179 | 118 |

Where two keys differ within eight bytes, the C finds the place with one count of
zero bits. It then still enters the byte loop of the source, with a bounds test and a
comparison for the byte it already knows. It also repeats the tests of proven ranges
before each move. `shared` and `deep` stay ahead because the compiler's common-prefix
function reads up to 64 bytes at a time where the Rust encoder reads eight. Rust
could do that as well.

What Makoto adds here is therefore the proof that every access is in bounds. This Rust
code is about 10% faster and has no such proof. Safe Rust has bounds checks instead and
is still [slightly faster](#independent-check-2026-12-24).

## Independent check, 2026-12-24

A second implementer [checked the port](../../docs/makoto-port-source-checks/blocks-independent-OWN-RESULTS.md)
with a harness, tests and defects of their own. The figures in this section are theirs.
The tables above are unchanged. The check found no wrong result, no wrong error and no
access outside a slice. This benchmark, built and run again, gave every group mean within
0.02 in the release profile and 0.05 in the other. It also corrects four statements.

**Safe Rust is enough.** The coding gain does not need `unsafe`. The checker's safe Rust
moves 16, 32 or 64 bytes with `first_chunk` and `copy_from_slice`, keeps the length of the
buffer instead of clearing it, compares eight bytes before `memcmp` and stops a
search at an equal row. The safe changes tried [above](#a-faster-rust-side) left the
copies as they were. Rust divided by Makoto, release profile:

| Operation | Safe Rust | With `unsafe` |
| --- | ---: | ---: |
| Encode | 0.953 (0.620–2.206) | 0.861 |
| Decode | 0.976 (0.754–1.299) | 0.868 |
| Check and index a plain block | 0.976 | 0.946 |
| Build key heads | 0.934 | – |
| Search with heads, found and not found | 0.896, 0.909 | 0.879, 0.898 |
| Search without heads, found and not found | 0.964, 0.966 | 0.943, 0.943 |
| All | 0.950 | 0.905 |

With only its two coders in place of the reference, the benchmark of this report gives
encoding **0.983** (0.685–2.317) and decoding **0.926** (0.738–1.065), in three processes. So
safe Rust alone removes the gain, and is a little faster than Makoto.

**The worst case is 0.66, not 0.851.** The 13 shapes have none whose rows copy between
65 and 100 bytes. The C moves up to 64 bytes inline and calls `memcpy` above that, after
more tests than Rust makes. Encoding measures 0.658 for `k33-v33` (random 33-byte
keys, 32 or 33 bytes of value), 0.660 for `rest65` (40-byte keys that share 8 bytes, 33 or 34
bytes of value) and 0.854 for `v64-99` (values of 60 to 99 bytes). This is a known gap of the
benchmark. It has no such case yet.

**The import figure says nothing.** The 0.96× of [complete stores](#complete-stores) has a
control of 1.041 with a range of 0.935–1.171. In user time the checker measures 0.994 with
LZ4 and 0.973 with Zstandard, and 0.957–0.991 for the controls. The additional
instructions are real: 16.36 against 15.94 billion for 200,000 rows with LZ4, 2.6%. The two
executables differ in the size of only ten functions, the five of the port, their two
helpers and their three callers. The cause is still unknown.

**The tests cannot see a port that is not connected.** They compare results. Five planted
defects that send production to the Rust code, in the binding, the reader and the writer,
pass all of them. The [source check](../../verification/lean/scripts/frozen_block.py) rejects
all five. It had missed a sixth, a parallel writer that never asks for a coded block, with
which imports skip the ported encoder. It now compares the complete writer and its workers.

The checker's harness has 16 shapes and also searches for the first and last row. Seven
processes, release profile, load 15–19:

| Operation | Cases | Mean (lowest–highest) |
| --- | ---: | ---: |
| Encode | 16 | 1.206 (0.658–2.995) |
| Decode | 16 | 1.367 (0.893–2.521) |
| Check and index a plain block | 16 | 0.931 (0.852–1.074) |
| Build key heads | 12 | 1.109 (0.954–2.628) |
| Search with heads, found | 12 | 1.137 (1.005–1.464) |
| Search with heads, not found | 12 | 1.119 (0.919–1.401) |
| Search with heads, first row | 12 | 1.004 (0.875–1.670) |
| Search with heads, last row | 12 | 1.276 (0.991–1.503) |
| Search without heads, found | 15 | 1.242 (0.956–1.550) |
| Search without heads, not found | 15 | 1.193 (1.041–1.471) |
| Search without heads, first row | 15 | 2.160 (1.032–3.463) |
| Search without heads, last row | 15 | 2.456 (1.321–3.836) |
| All | 168 | 1.306, 42 below 1 |

Its control means are 0.994–1.002. No workload of the complete stores differs by more than
its controls. The [summary](../../docs/makoto-port-source-checks/blocks-independent-summary.txt)
has every case.

## Without cross-unit inlining

The port's older benchmarks set `lto=off` and 16 codegen units. That profile
slows Rust and leaves the generated C as it is, so its ratios are higher than what
ships.

| Operation | `documents` | `entries` | `mixed` | `counter` | `identifier` | `tiny` | `text` | `shared` | `deep` | `large` | `border` | `few` | `one` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `encode` | 1.596 | 4.247 | 2.716 | 3.707 | 4.548 | 3.712 | 2.462 | 2.339 | 2.898 | 1.044 | 4.132 | 2.902 | 1.201 |
| `decode` | 1.343 | 3.583 | 2.103 | 3.272 | 3.193 | 2.521 | 1.891 | 1.946 | 1.402 | 1.023 | 3.266 | 2.017 | 1.095 |
| `index` | 1.716 | 2.807 | 2.197 | 2.407 | 2.380 | 1.799 | 3.027 | 1.419 | 1.176 | 1.580 | 2.263 | 1.750 | 1.162 |
| `heads` | 1.372 | 1.358 | 1.326 | 1.177 | 1.416 | 1.229 | 1.373 | 2.499 | 5.496 | – | 1.290 | – | – |
| `find-hit` | 1.071 | 1.082 | 1.155 | 0.994 | 1.011 | 0.978 | 1.232 | 1.054 | 0.953 | 1.126 | 1.176 | 1.035 | – |
| `find-miss` | 1.122 | 1.134 | 1.135 | 0.983 | 0.955 | 0.945 | 1.216 | 0.978 | 0.898 | 1.043 | 1.131 | 1.090 | – |
| `find-first` | 1.128 | 1.182 | 1.204 | 1.206 | 1.319 | 1.204 | 1.237 | 1.292 | 1.341 | – | 1.262 | – | – |

## Method

- **Pairs.** Each case alternates the order of the two sides, discards four pairs and
  reports the median ratio of 30 pairs.
- **Separate inputs.** The two halves of a pair read different blocks of the
  same shape, so neither finds what the other has just read. Each half has its own output
  buffers.
- **Control.** After the pairs, 16 pairs time Rust against itself.
- **Core types.** The harness asks the kernel on which cores a batch ran. Batches that
  used both types are in the medians and not in the column for P cores.
- **Results.** Before timing, every input must give the same result on both sides.
- **An earlier campaign.** The first campaign had the plain index at 0.885 in the mean,
  because its loop kept the boundary of the first key in registers. The [release](frozen-blocks-first.txt) and
  [other](frozen-blocks-first-established.txt) runs are kept. The other functions did
  not change, and their group means agree within 0.02.

Differences within the spread of a case's control say nothing.

## Reproduce

```sh
cargo bench --locked --offline -p kasumi-frozen-run \
  --features makoto-blocks,test-utils --bench blocks
python3 -B benchmarks/makoto-port/summarize.py --frozen-blocks
python3 -B benchmarks/makoto-port/summarize.py --frozen-blocks shipping
python3 -B benchmarks/makoto-port/summarize.py --frozen-blocks store
```

The first form of `summarize.py` prints the tables above. The second prints every case of
one profile with times, ranges and controls. For the other profile build with
`CARGO_PROFILE_BENCH_LTO=off CARGO_PROFILE_BENCH_CODEGEN_UNITS=16`. The raw files are
the [release](frozen-blocks-shipping.txt), [other](frozen-blocks-established.txt),
[safe](frozen-blocks-safe.txt), [search](frozen-blocks-search.txt) and
[moves](frozen-blocks-moves.txt) runs, the runs without the feature in the [release](frozen-blocks-shipping-off.txt) and
[other](frozen-blocks-established-off.txt) profile, and the
[release](frozen-blocks-store-shipping.txt) and [other](frozen-blocks-store-established.txt)
runs of the complete stores. The [load log](frozen-blocks-load.txt) has the times, exit
codes and load averages of the processes and the SHA-256 of the executables.

The first four builds come from one frozen copy of the tree. The SHA-256 of its file list is
`c7aa9d61…`, that of the list of the crate's files `6ae303ef…`. The crate as landed
differs from it only in its tests. The copies with changed Rust
have `ed91524e…` (safe), `bb987cb5…` (search) and `8fd6ca13…` (moves).

The locked Zstandard crates were not on the machine, so these builds used 0.13.3 instead
of 0.13.5. The C library in both is 1.5.7. Only the store runs compress with it.

Measured on 24 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1 and
Apple clang 21.0.0. Unrelated work kept the one-minute load average at 77 to 94 for the
functions, 133 to 202 for the trial of the search and 78 to 265 for the stores.
