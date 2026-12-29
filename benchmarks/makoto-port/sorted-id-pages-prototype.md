# Sorted ID pages: prototype of milestone 58

PRELIMINARY, from trials of ONE process each on a loaded machine (1-minute load 200–356). The campaigns of seven processes are in the queue, and their tables will
replace this one. Do not quote these ratios as results.

Ratio = Rust time / other time in thread CPU time, shipping profile. Above 1 the other form is faster.
Each range is over all trials with at least 8 pairs on performance cores, with their number in
brackets. The early trials used an earlier clock, and controls were off by up to
12%.

| Operation | Case | Makoto | Rust with the same packing | Control |
|---|---|---|---|---|
| Merge walk, one packed head per side | `intersect_count/Hex16/1000x1000/50%/shuffled` | 1.14–1.18 (7) | 1.12–1.19 (14) | 0.98–1.01 (7) |
| Merge walk, one packed head per side | `intersect_count/Doc12/1000x1000/50%/shuffled` | 1.06–1.06 (1) | 1.02–1.06 (2) | 1.00–1.00 (1) |
| Merge walk, one packed head per side | `intersect_count/Hex16/1000x1000/0%/shuffled` | 1.29–1.29 (2) | 1.24–1.30 (4) | 1.00–1.01 (2) |
| Merge walk, one packed head per side | `intersect_count/Hex16/100x10000/50%/shuffled` | 1.12–1.20 (5) | 1.13–1.19 (10) | 0.99–1.00 (5) |
| Merge walk, one packed head per side | `intersect_count/Doc12/4x4/50%/shuffled` | 0.95–0.97 (4) | 0.93–0.97 (8) | 0.99–1.00 (3) |
| Merge walk over pages of 128 | `intersect_count/Hex16/1000x1000/50%/shuffled` | 1.73–1.84 (7) | 1.50–1.89 (7) | 0.98–1.01 (7) |
| Merge walk over pages of 128 | `intersect_count/Hex16/100x10000/50%/shuffled` | 0.79–0.81 (5) | 0.79–0.82 (5) | 0.99–1.00 (5) |
| Tree probes | `probe_count/Hex16/100x10000/50%/shuffled` | 1.19–1.19 (1) | 1.19–1.28 (2) | 1.02–1.02 (1) |
| Tree probes | `probe_count/Doc12/100x10000/50%/shuffled` | 1.08–1.08 (1) | 1.04–1.16 (2) | 0.88–0.88 (1) |
| Complement by probes | `complement/Hex16/1000/80%` | 1.23–1.23 (1) | 1.18–1.22 (2) | 0.98–0.98 (1) |
| Complement by a merge | `complement/Hex16/1000/80%` | 4.46–4.60 (2) | 4.63–4.63 (1) | 0.98–0.98 (1) |
| Union, page of 32 | `union_page/Hex16/10000+10000` | 1.01–1.05 (2) | 1.02–1.04 (4) | 0.99–1.00 (2) |

The walks over pages fill a page without reading the cancellation flag, which today's loop
reads before each comparison. The complement by a merge needs a second cursor that today's
plan does not reserve.

Raw files: `/Users/mtakemiya/dev/kasumi/target/makoto-port/proto58/raw/trial-mini-*.txt`.
