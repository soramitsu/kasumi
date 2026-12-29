# Ordered page decoder

In the release profile that ships, a complete page decode with its SHA-256 check
measures **0.988–1.009× Rust** and reads through an encrypted store
**0.992–1.016×**. The parser without that check measures **0.924–1.127×**, with a
geometric mean of 0.974. The first version measured 0.954–1.007×, 0.995–1.023×
and 0.581–1.040× in the same order. The parser still loses a few percent on most
leaves, and `makoto-pages` stays off by default.

An [independent repeat](#independent-repeat) measured 0.992–1.016×, 1.000–1.012×
and 0.887–1.127×, with a geometric mean of 0.976 for the parser.

Ratios divide Rust thread CPU time by Makoto thread CPU time.
**Above one favors Makoto.** Each figure is the median of seven process runs,
with the lowest and highest run in parentheses.

## What moved to Makoto

With `makoto-pages`, [`Page::decode`](../../crates/kasumi-store/src/ordered_pages.rs)
passes the page to two [Makoto functions](../../crates/kasumi-store/makoto/README.md).
They check the header and then every entry, compare adjacent keys, add up the
totals and write the entry offsets into memory that Rust reserved. Rust keeps
the size bound, the hash, the allocations and the messages.

The source compares two keys with a loop over single bytes. The release compiler
recognizes the loop and calls `memcmp`, which is also what Rust's slice
comparison does. The [first version](#first-version) loaded words in the source,
because the compiler of that time did not recognize the loop. The C comes from the
port's [frozen compiler](../../docs/makoto-port-compiler-patches/frozen-compiler-v3.txt).

## Release profile

The workspace builds releases with thin LTO and one codegen unit. The
[log](pages-plain-shipping.txt) holds every measurement. Both sides perform the
same allocations. "First version" repeats the median of the
[earlier log](pages-results.txt).

The shapes give the entry count, then the length of the prefix that all keys
share before their eight distinct bytes. `leaf15_v2048` has the longest inline
values and `leaf_overflow` has only overflow values. `leaf_mixed` varies the
entry count, prefix, key length and value kind. `all_shapes` visits 64 pages of
each shape in turn. The refused pages carry a correct hash, with the fault in
the first, 65th or last of 128 entries.

### Parser without the digest

The last two columns give the parser's share of the complete decode.

| Page | Makoto ns | Rust ns | CPU ratio | First version | Makoto share | Rust share |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `leaf1` | 32 | 29 | 0.924 (0.909–0.948) | 0.860 | 22% | 20% |
| `leaf8` | 59 | 54 | 0.940 (0.933–0.943) | 0.904 | 10% | 9% |
| `leaf32` | 198 | 189 | 0.953 (0.947–0.958) | 0.895 | 9% | 9% |
| `leaf128_p0` | 592 | 595 | 1.091 (0.978–1.117) | 1.019 | 15% | 15% |
| `leaf128_p12` | 632 | 577 | 0.932 (0.891–0.954) | 0.892 | 13% | 12% |
| `leaf128_p28` | 632 | 601 | 0.954 (0.926–0.968) | 0.859 | 11% | 11% |
| `leaf128_p60` | 711 | 679 | 0.952 (0.926–0.959) | 0.759 | 9% | 9% |
| `leaf64_p200` | 562 | 526 | 0.938 (0.930–0.948) | 0.581 | 7% | 6% |
| `leaf24_p1016` | 766 | 725 | 0.950 (0.939–0.973) | 0.663 | 6% | 6% |
| `leaf15_v2048` | 189 | 181 | 0.964 (0.963–0.966) | 0.981 | 1% | 1% |
| `leaf_overflow` | 502 | 562 | 1.127 (1.107–1.136) | 1.040 | 9% | 10% |
| `leaf_mixed` | 506 | 494 | 0.985 (0.956–1.009) | 1.016 | 10% | 9% |
| `branch2` | 35 | 33 | 0.952 (0.941–0.960) | 0.922 | 19% | 18% |
| `branch128_p12` | 552 | 564 | 1.024 (1.008–1.031) | 1.009 | 9% | 10% |
| `branch128_p28` | 609 | 609 | 1.014 (0.993–1.025) | 0.974 | 9% | 9% |
| `branch128_p120` | 821 | 832 | 1.008 (1.000–1.017) | 0.731 | 7% | 7% |
| `all_shapes` | 587 | 595 | 0.971 (0.956–0.980) | 0.856 | 9% | 10% |
| `refused_tag_first` | 68 | 67 | 0.976 (0.965–0.982) | 0.978 | 2% | 2% |
| `refused_key_first` | 68 | 65 | 0.969 (0.964–0.983) | 0.973 | 2% | 2% |
| `refused_tag_middle` | 396 | 370 | 0.964 (0.950–0.972) | 0.944 | 9% | 9% |
| `refused_key_middle` | 396 | 371 | 0.939 (0.933–0.956) | 0.888 | 9% | 9% |
| `refused_tag_last` | 621 | 603 | 0.966 (0.929–0.972) | 0.917 | 14% | 13% |
| `refused_key_last` | 659 | 617 | 0.944 (0.930–0.952) | 0.904 | 15% | 14% |

### Complete decode with the digest

This adds the SHA-256 check and the owned copy of the page.

| Page | Makoto ns | Rust ns | CPU ratio | First version |
| --- | ---: | ---: | ---: | ---: |
| `leaf1` | 146 | 145 | 0.988 (0.941–1.001) | 0.983 |
| `leaf8` | 611 | 600 | 0.991 (0.988–1.011) | 0.988 |
| `leaf32` | 2,157 | 2,166 | 0.993 (0.987–1.003) | 0.986 |
| `leaf128_p0` | 3,977 | 4,000 | 1.000 (0.995–1.022) | 1.007 |
| `leaf128_p12` | 4,709 | 4,683 | 0.996 (0.991–1.001) | 0.980 |
| `leaf128_p28` | 5,724 | 5,668 | 0.998 (0.988–1.009) | 0.983 |
| `leaf128_p60` | 7,626 | 7,612 | 0.995 (0.994–1.003) | 0.971 |
| `leaf64_p200` | 8,323 | 8,176 | 0.990 (0.985–0.992) | 0.954 |
| `leaf24_p1016` | 12,948 | 12,898 | 0.994 (0.990–0.996) | 0.970 |
| `leaf15_v2048` | 14,784 | 14,640 | 0.997 (0.995–1.003) | 0.997 |
| `leaf_overflow` | 5,344 | 5,420 | 1.009 (1.001–1.017) | 1.002 |
| `leaf_mixed` | 5,167 | 5,214 | 0.993 (0.964–1.011) | 1.000 |
| `branch2` | 182 | 182 | 0.998 (0.994–1.028) | 1.001 |
| `branch128_p12` | 5,829 | 5,809 | 0.998 (0.993–1.006) | 0.998 |
| `branch128_p28` | 6,835 | 6,839 | 1.000 (0.997–1.007) | 0.995 |
| `branch128_p120` | 12,539 | 12,616 | 1.000 (0.997–1.005) | 0.975 |
| `all_shapes` | 6,249 | 6,256 | 0.996 (0.996–1.010) | 0.981 |
| `refused_tag_first` | 3,958 | 3,972 | 1.004 (1.000–1.005) | 1.001 |
| `refused_key_first` | 3,951 | 3,963 | 1.003 (0.997–1.012) | 1.001 |
| `refused_tag_middle` | 4,224 | 4,230 | 1.001 (0.997–1.004) | 0.996 |
| `refused_key_middle` | 4,226 | 4,222 | 1.000 (0.995–1.001) | 0.996 |
| `refused_tag_last` | 4,498 | 4,485 | 0.997 (0.985–1.002) | 0.992 |
| `refused_key_last` | 4,536 | 4,480 | 0.998 (0.990–1.001) | 0.990 |

### Tree reads

A tree of 20,000 entries is read without a page cache, so each page visited is
a miss. `tree_memory` finds its rows in a map. `tree_store` reads an encrypted
tenant store through a pinned view.

| Read | Makoto µs | Rust µs | CPU ratio | Elapsed ratio |
| --- | ---: | ---: | ---: | ---: |
| `tree_memory/point` | 13.0 | 13.8 | 0.998 (0.993–1.064) | 0.996 (0.994–1.004) |
| `tree_memory/scan100` | 29.2 | 29.0 | 0.999 (0.977–1.053) | 0.998 (0.785–1.368) |
| `tree_memory/scan5000` | 814.8 | 860.9 | 1.000 (0.993–1.024) | 1.010 (0.984–1.093) |
| `tree_store/point` | 474.4 | 478.9 | 1.016 (0.999–1.043) | 1.017 (0.998–1.056) |
| `tree_store/scan100` | 607.3 | 602.1 | 1.002 (0.983–1.030) | 1.037 (0.997–1.225) |
| `tree_store/scan5000` | 8,059.3 | 7,977.7 | 0.992 (0.968–1.010) | 1.020 (0.919–1.067) |

The elapsed ratios vary more because the machine was running unrelated work.

### Database workload

These runs used the first version. They were not repeated with the byte loop.

`kasumi-bench` loads 10,000 documents for one tenant through the embedded
database, performs 50 operations of each of its point read, durable write, mixed
and indexed query workloads, shuts down and recovers. It cannot switch decoders
in one process. Two release executables, with and without `makoto-pages`, ran
[eight times each](pages-database.txt) in alternating order. The table covers the
runs that finished, six with Makoto and all eight with Rust.

| Whole process | Makoto | Rust |
| --- | ---: | ---: |
| Process CPU seconds | 37.3 (34.6–38.0) | 36.7 (34.4–39.2) |
| Cycles, billions | 108.8 (101.7–111.1) | 107.2 (100.5–114.5) |
| Instructions, billions | 236.9 (235.9–238.5) | 236.6 (234.1–238.2) |
| Elapsed seconds | 237 (207–356) | 245 (165–378) |

The ranges overlap in every row. Encrypted commits and system calls dominate this
workload, and it shows no difference that could be attributed to the decoder.

The two Makoto runs left out missed the 10-second deadline of a durable write.
Five more rounds ran both executables at the same time. In the fourth round both
missed the deadline. The implementer reports the same diagnostics from both, but
the log keeps only the final error. The other four rounds finished.

These counts do not show whether the decoder matters. Two of eight against none
of eight has a one-sided Fisher probability of 0.23. The two failures also differ.
Run 4 failed in the durable write workload, at a load average below that of
several runs that finished. Run 8 failed while loading, on a snapshot buffer.
A slower decoder does not explain a missed deadline of 10 seconds. The stalled
host is a plausible cause that was not established. Simultaneous runs on a quiet
host, with the first storage error and the time of each write and
synchronization recorded, would settle it.

A scratch build that ran both decoders on every page of this workload counted
35,000 pages in the last progress line of each of two finished runs. They agreed
on each page and refused none. Its first two runs, which used the Makoto results,
did not finish. Both stopped on
a failed storage owner and a missed write deadline, after at least 1,024 and 512
pages. Their saved output names no difference between the decoders.

## The remaining difference

Both decoders now call `memcmp` once per key and run a similar number of
instructions per entry. The parser gains on overflow leaves and on 128 short keys,
is level on full branches, and loses 1–11% on the other accepted pages. Over both
sets of runs that is 2–4 ns on a page with one entry and 0.2–1.7 ns per entry on
the others.

A [separate harness](pages-variants.rs) times [hand edits](pages-variants.py) of
the generated C against a Rust copy of the decoder. The edits are not proven or
shipped. The [log](pages-plain-variants.txt) has seven runs. Its absolute ratios
differ from the store's by up to 0.07, so compare columns and not tables.

| Page | Generated C | `memcmp` by hand | No range check | Contract assumed | `memcpy` loads | Key order in Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `leaf1` | 0.978 (0.974–0.985) | 0.968 (0.966–0.969) | 0.979 (0.976–0.985) | 0.978 (0.974–0.982) | 0.966 (0.960–0.971) | 0.989 (0.985–0.990) |
| `leaf8` | 0.953 (0.941–0.965) | 0.944 (0.932–0.949) | 0.969 (0.954–0.977) | 0.965 (0.960–0.970) | 0.917 (0.908–0.922) | 0.824 (0.814–0.827) |
| `leaf128_p0` | 1.018 (0.994–1.066) | 1.014 (0.980–1.038) | 1.173 (1.171–1.208) | 0.994 (0.971–1.010) | 1.079 (1.072–1.120) | 0.648 (0.635–0.652) |
| `leaf128_p12` | 0.982 (0.966–0.987) | 0.973 (0.959–0.995) | 1.013 (1.005–1.021) | 1.017 (1.009–1.030) | 0.988 (0.981–0.996) | 0.661 (0.619–0.682) |
| `leaf128_p28` | 0.984 (0.927–0.986) | 0.966 (0.962–0.979) | 1.008 (1.000–1.017) | 1.018 (1.015–1.037) | 0.986 (0.978–0.989) | 0.578 (0.576–0.582) |
| `leaf128_p60` | 0.972 (0.962–0.978) | 0.977 (0.973–0.996) | 1.004 (0.999–1.033) | 0.990 (0.987–0.997) | 0.968 (0.964–0.984) | 0.580 (0.576–0.588) |
| `leaf64_p200` | 0.940 (0.938–0.948) | 0.961 (0.954–0.964) | 0.965 (0.961–0.970) | 0.968 (0.937–0.981) | 0.909 (0.901–0.925) | 0.657 (0.612–0.664) |
| `leaf24_p1016` | 0.944 (0.937–0.950) | 0.962 (0.943–0.974) | 0.901 (0.889–0.912) | 0.941 (0.934–0.956) | 0.873 (0.867–0.883) | 0.699 (0.693–0.710) |
| `leaf128_mixed` | 1.026 (1.024–1.030) | 1.014 (1.003–1.021) | 1.058 (1.050–1.068) | 1.041 (1.028–1.046) | 0.986 (0.982–0.990) | 0.656 (0.649–0.662) |
| `branch128_p12` | 0.992 (0.988–0.997) | 0.995 (0.991–1.001) | 1.054 (1.053–1.055) | 1.049 (1.041–1.055) | 0.965 (0.962–0.971) | 0.647 (0.643–0.651) |
| `branch128_p28` | 1.000 (0.998–1.008) | 1.006 (1.000–1.018) | 1.059 (1.044–1.071) | 1.052 (1.039–1.055) | 0.974 (0.968–0.983) | 0.651 (0.642–0.659) |
| `branch128_p120` | 1.002 (0.993–1.011) | 0.998 (0.973–1.014) | 1.039 (1.019–1.044) | 1.033 (0.993–1.039) | 0.980 (0.963–1.015) | 0.611 (0.585–0.629) |
| `branch128_mixed` | 1.051 (1.048–1.056) | 1.048 (1.041–1.055) | 1.111 (1.107–1.125) | 1.106 (1.098–1.119) | 1.013 (1.010–1.017) | 0.667 (0.661–0.670) |
| Geometric mean | 0.987 | 0.986 | 1.023 | 1.011 | 0.968 | 0.675 |

- **Range check.** The comparison checks that both ranges lie in the page. The
  function's contract already proves it, but the C compiler cannot see that and
  keeps five instructions per key. Without the check the geometric mean rises from
  0.987 to 1.023. "Contract assumed" keeps the source and tells the C compiler the
  proven condition, which gives 1.011. The Makoto compiler could emit such an
  assumption for private functions in a proved release.
- **`memcmp` by hand** replaces the generated comparison. It changes nothing, so
  the generated form is as good.
- **`memcpy` loads** replace the shifts and ORs of each big-endian load. Clang
  already recognizes those, and the edit is slower.
- **Key order in Rust** removes the comparison from Makoto and compares the keys in
  a second pass. It costs a third of the speed.
- **Keys of 200 and 1,016 bytes** stay below 1 with every edit in the table. The
  reviewer tried one more. It drops the range check and forms the result as Rust
  does, from one signed value that is the `memcmp` result or, on a tie, the
  difference of the lengths. The generated code tests `n` for zero and combines two
  flags instead. In seven runs of the same harness at a load of 180–194 this edit
  measured 1.004 (0.996–1.008) and 0.982 (0.978–0.995) on these two shapes. Its
  geometric mean was 1.043, against 0.987 for the generated C and 1.024 without the
  range check alone. It decoded 2,878,178 test inputs like Rust. It is not proven
  or shipped.

### The parser as inline Rust

The compiler can also emit a function as inline Rust, which avoids the C call. It
does not support an output slice, so this parser stays in C. A private copy of the
store tried what the extension would give. It took the emitter's own output for
probes without the output slice and added the three stores by hand. The trial
agreed with both decoders on 28,800 pages. It is not part of the repository.

One timing loop ran every implementation, and Rust and C each ran twice as the
control. The harness recorded the core type, and these ratios use the pairs in
which both batches ran on performance cores. The [log](pages-inline.txt) has
seven processes. The first inline form compares keys of up to 32 bytes by words,
as the emitter did before the present frozen compiler. The second compares 16
bytes first, as the frozen compiler does.

The store's own benchmark compiles a separate timing loop for each side, which
can bias the smallest pages. There `leaf1` measured 0.924 and here 0.974.

| Page | Rust ns | C | Inline, words | Inline, 16 bytes first | Rust against Rust | C against C |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `leaf1` | 29 | 0.974 (0.966–0.982) | 0.990 (0.980–0.999) | 0.979 (0.971–0.993) | 1.000 (0.990–1.006) | 0.999 (0.997–1.004) |
| `leaf8` | 57 | 0.940 (0.934–0.955) | 0.872 (0.869–0.880) | 0.871 (0.868–0.884) | 1.001 (0.999–1.006) | 0.999 (0.995–1.008) |
| `leaf32` | 188 | 0.963 (0.950–0.965) | 0.946 (0.934–0.949) | 0.922 (0.911–0.928) | 1.000 (0.994–1.006) | 1.000 (0.999–1.004) |
| `leaf128_p0` | 611 | 1.128 (1.094–1.151) | 1.124 (1.108–1.152) | 1.185 (1.135–1.194) | 0.999 (0.996–1.004) | 1.000 (0.994–1.003) |
| `leaf128_p12` | 559 | 0.948 (0.943–0.956) | 0.924 (0.879–0.931) | 0.949 (0.919–0.963) | 0.999 (0.996–1.010) | 1.001 (0.997–1.002) |
| `leaf128_p60` | 662 | 0.964 (0.959–0.974) | 0.915 (0.911–0.920) | 0.959 (0.951–0.963) | 0.999 (0.993–1.005) | 0.999 (0.995–1.004) |
| `leaf64_p200` | 511 | 0.939 (0.933–0.943) | 0.908 (0.903–0.911) | 0.957 (0.948–0.959) | 1.000 (0.985–1.004) | 0.996 (0.995–1.007) |
| `leaf24_p1016` | 705 | 0.963 (0.958–0.973) | 1.005 (1.001–1.019) | 0.949 (0.945–0.953) | 1.001 (0.999–1.006) | 1.002 (0.995–1.014) |
| `leaf_overflow` | 556 | 1.132 (1.127–1.133) | 0.933 (0.929–0.936) | 1.010 (1.004–1.012) | 1.000 (0.999–1.001) | 1.000 (0.998–1.007) |
| `branch2` | 32 | 0.969 (0.963–0.976) | 0.890 (0.884–0.893) | 0.858 (0.844–0.859) | 1.000 (0.996–1.001) | 0.998 (0.996–1.002) |
| `branch128_p12` | 553 | 1.029 (1.020–1.040) | 0.969 (0.959–0.972) | 1.018 (1.012–1.022) | 1.000 (0.995–1.003) | 0.998 (0.995–1.007) |
| `branch128_p120` | 814 | 1.013 (1.009–1.017) | 0.973 (0.968–0.976) | 1.002 (0.994–1.007) | 1.000 (0.996–1.013) | 1.002 (0.999–1.007) |
| Geometric mean | | 0.995 | 0.952 | 0.968 | 1.000 | 0.999 |

Inline Rust is slower than the C on most pages. In complete decodes the geometric
means are 0.996 for C, 0.993 for the word form and 0.996 with 16 bytes first,
with both controls at 1.000. A [probe](pages-inline-probe.txt) in the harness for
hand edits looked for the reason, again with seven runs and as geometric means:

| Form | Output zeroed first | Output not initialized |
| --- | ---: | ---: |
| Generated C | | 0.990 |
| Inline, words | 0.940 | 0.949 |
| Inline, 16 bytes first | 0.947 | 0.958 |
| Inline, slice comparison | 0.990 | 1.003 |

A safe output slice must be zeroed first, which costs 1% and 7% on eight entries.
The rest is the comparison. With a plain slice comparison the inline form reaches
the C, and Rust only if the output is not initialized. The C call itself matters
little. On a page with one entry, where it weighs most, the better inline form is
about 0.5 ns faster than the C.

## Independent repeat

A reviewer froze the tree, built it in both profiles and ran the same 52 cases in
seven processes each, before reading the figures above. The one-minute load was
147–189 for the release profile and 164–231 for `lto=off`. Those raw logs are not
in the repository. The reviewer also recomputed the 503 timing cells on this page
from the saved logs, all but the database workload, and every one agrees.

| Cases | Release, above | Release, repeat | `lto=off`, above | `lto=off`, repeat |
| --- | ---: | ---: | ---: | ---: |
| Parser | 0.924–1.127 | 0.887–1.127 | 1.053–3.295 | 1.011–3.297 |
| Complete decode | 0.988–1.009 | 0.992–1.016 | 1.001–1.214 | 1.000–1.214 |
| Store reads | 0.992–1.016 | 1.000–1.012 | 1.003–1.013 | 0.990–1.008 |

In the release profile the two sets of runs do not overlap in two cases. The parser
on `leaf1` measured 0.887 (0.874–0.890) in the repeat and 0.924 above. The separate
harnesses put it at 0.974–0.981, so this ratio depends on the executable, and the
cause was not found. The complete decode of `leaf64_p200` measured 0.997
(0.994–0.999) and 0.990.

The repeat recorded the processor of every batch. Using only pairs that stayed on
performance cores moves no parser ratio of the release profile by more than 0.007.
There, Rust against Rust and C against C on five page shapes measured 0.997–1.003.

## First version

The first version compared eight bytes at a time in the source. Its parser
measured [0.581–1.040×](pages-results.txt), its complete decode 0.954–1.007× and
its tree reads 0.995–1.023×. A reviewer's [repeat](pages-rerun.txt) of the parser
and decode cases came within 0.02 and 0.01. The gap grew with the shared prefix,
to 0.581× at 200 bytes, because Rust called `memcmp` and the source did not.

[Hand edits](pages-variants.txt) of its generated C showed that a call to
`memcmp` closes most of that gap. An early candidate compiler was measured with
the plain loop as well. It compared keys of up to 32 bytes by words, and the
parser reached [0.835–1.067×](pages-plain-candidate.txt). The compiler used now
calls `memcmp` for every length.

## Without cross-unit inlining

The port's [benchmark commands](README.md) set `lto=off` and 16 codegen units.
That profile makes Rust look slower than what ships.

Over the 23 parser cases the geometric mean of the Rust times rises from 301 to
592 ns, and Makoto stays at 311 to 313 ns. The
[parser](pages-plain-established.txt) then measures 1.053–3.295× and the complete
decode 1.001–1.214×. An [earlier trial](pages-inlined-reader.txt) with the first
version found that calls to `Reader::take` explain only part of this.

| Page | Parser, shipping | Parser, `lto=off` | Decode, `lto=off` |
| --- | ---: | ---: | ---: |
| `leaf1` | 0.924 (0.909–0.948) | 1.308 (1.254–1.327) | 1.049 (1.035–1.054) |
| `leaf8` | 0.940 (0.933–0.943) | 2.001 (1.953–2.016) | 1.085 (1.081–1.130) |
| `leaf32` | 0.953 (0.947–0.958) | 1.901 (1.834–2.394) | 1.089 (1.086–1.102) |
| `leaf128_p0` | 1.091 (0.978–1.117) | 2.544 (2.501–2.575) | 1.212 (1.210–1.216) |
| `leaf128_p12` | 0.932 (0.891–0.954) | 2.408 (2.271–2.436) | 1.182 (1.179–1.284) |
| `leaf128_p28` | 0.954 (0.926–0.968) | 2.323 (2.228–2.333) | 1.152 (1.147–1.153) |
| `leaf128_p60` | 0.952 (0.926–0.959) | 2.201 (2.186–2.214) | 1.115 (1.111–1.144) |
| `leaf64_p200` | 0.938 (0.930–0.948) | 1.716 (1.705–1.735) | 1.048 (1.046–1.052) |
| `leaf24_p1016` | 0.950 (0.939–0.973) | 1.158 (1.148–1.182) | 1.009 (1.008–1.013) |
| `leaf15_v2048` | 0.964 (0.963–0.966) | 1.466 (1.462–1.827) | 1.007 (1.004–1.010) |
| `leaf_overflow` | 1.127 (1.107–1.136) | 3.295 (3.204–3.309) | 1.214 (1.210–1.274) |
| `leaf_mixed` | 0.985 (0.956–1.009) | 2.237 (2.155–2.362) | 1.125 (1.104–1.130) |
| `branch2` | 0.952 (0.941–0.960) | 1.453 (1.404–1.460) | 1.067 (1.054–1.076) |
| `branch128_p12` | 1.024 (1.008–1.031) | 2.441 (2.389–2.462) | 1.141 (1.135–1.143) |
| `branch128_p28` | 1.014 (0.993–1.025) | 2.349 (2.249–2.383) | 1.120 (1.119–1.136) |
| `branch128_p120` | 1.008 (1.000–1.017) | 1.970 (1.930–1.986) | 1.065 (1.060–1.066) |
| `all_shapes` | 0.971 (0.956–0.980) | 1.867 (1.721–1.908) | 1.081 (1.076–1.085) |
| `refused_tag_first` | 0.976 (0.965–0.982) | 1.065 (1.048–1.087) | 1.001 (0.996–1.002) |
| `refused_key_first` | 0.969 (0.964–0.983) | 1.053 (1.015–1.056) | 1.002 (0.996–1.019) |
| `refused_tag_middle` | 0.964 (0.950–0.972) | 2.105 (2.051–2.115) | 1.106 (1.102–1.137) |
| `refused_key_middle` | 0.939 (0.933–0.956) | 2.037 (2.006–2.057) | 1.100 (1.095–1.153) |
| `refused_tag_last` | 0.966 (0.929–0.972) | 2.330 (2.249–2.469) | 1.192 (1.191–1.266) |
| `refused_key_last` | 0.944 (0.930–0.952) | 2.295 (2.214–2.324) | 1.187 (1.185–1.199) |

| Read | Shipping | `lto=off` |
| --- | ---: | ---: |
| `tree_memory/point` | 0.998 (0.993–1.064) | 1.122 (1.114–1.127) |
| `tree_memory/scan100` | 0.999 (0.977–1.053) | 1.076 (1.059–1.080) |
| `tree_memory/scan5000` | 1.000 (0.993–1.024) | 1.047 (0.976–1.106) |
| `tree_store/point` | 1.016 (0.999–1.043) | 1.013 (0.995–1.029) |
| `tree_store/scan100` | 1.002 (0.983–1.030) | 1.003 (0.989–1.076) |
| `tree_store/scan5000` | 0.992 (0.968–1.010) | 1.003 (0.982–1.029) |

## Reproduce

```sh
cargo test --release --locked --offline -p kasumi-store --features makoto-pages --lib -- \
  --ignored --nocapture --test-threads 1 makoto_bench
python3 -B benchmarks/makoto-port/pages-variants.py "$(rustup which rustc)" /tmp/pages-variants
python3 -B benchmarks/makoto-port/summarize.py --pages plain-shipping
```

Set `CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` for the
other profile. Each case alternates the order of the two decoders, discards four
pairs and reports the median of the ratios of 30 pairs. The tests compare all
results outside the timer. The harness for hand edits takes further C files as
`NAME=FILE.c`.

Measured on 23 December 2026 on an Apple M2 Ultra with 24 cores, Rust 1.97.1 and
Apple clang 21.0.0. Unrelated work kept the one-minute load average at 227–259 for
the release profile, 160–256 without cross-unit inlining, 320–375 for the hand
edits and 194–227 for the inline trial. The logs give it for each run. The first
version's logs were taken at 120–265.
