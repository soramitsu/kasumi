# The whole kasumi-query suite on compiler v6 output

Measured by the agent `fullsuite6` on 25 December 2026. It repeats the run of
[harness-full.md](harness-full.md) (24 December, 08:01, compiler `v3` output)
on the tree of 24 December, 20:28, whose generated files come from the frozen
compiler `v6`. Every number here is from this agent's runs, except the columns
marked v3, which it recomputed from the raw files of the 08:01 run.

**The machine was not quiet.** Other sessions kept the 1-minute load between
151 and 503, and one to three builds of this round ran beside each campaign.
The 08:01 run had a load of 72–238 at the boundaries of its processes. Each
table names its load. What the load does to the numbers is described under
[Reliability](#reliability).

A ratio is Rust time divided by Makoto time, so a value above 1 means that
Makoto is faster.

**Corrected on 25 December, 09:30**, after a review by Codex
(section 3 of `docs/makoto-port-questions/2026-12-25-fix-round-answer.md`), whose
counts this agent checked against the raw files. The first version read a case
from the pairs of all cores if too few pairs ran on P cores. Outside the C
export, 65 cases had fewer than three processes with enough P-core pairs and
control pairs, and 40 of them were called reliable. They are now *unresolved*
and belong to no mean and no count. The six-feature shipping run before and
after:

| | First version | Corrected |
| --- | ---: | ---: |
| Cases with a result outside the C export | 3,470 | 3,405, and 65 unresolved |
| Geometric mean outside the C export | 1.035 | 1.032 |
| Cases with a result through the C export | 734 | 728, and 6 unresolved |
| Geometric mean through the C export | 0.534 | 0.533 |
| All cases: count and geometric mean | 4,204: 0.922 | 4,133: 0.919 |
| Outside the C export, reliable: count and geometric mean | 2,989: 1.033 | 2,978: 1.032 |
| Outside the C export, unreliable | 481 | 427 |
| Outside the C export, below 0.98, and of these reliable | 102 and 65 | 97 and 65 |
| Outside the C export, 0.98 to 1.00 | 820 | 829 |
| Moved since the v3 run | 287 of 3,470 | 284 of 3,344 |

## Shipping profile (thin LTO, one codegen unit)

### The six features of the 08:01 run

| Resolved cases | Count | Geometric mean | Median | Range | Below 0.95 | 0.95–0.98 | 0.98–1.02 | 1.02–1.05 | Above 1.05 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Outside the C export** | 3405 | 1.032 | 1.000 | 0.619–8.213 | 64 | 33 | 2936 | 93 | 279 |
| Tests ending in `queries` | 946 | 1.005 | 1.000 | 0.966–2.415 | 0 | 3 | 902 | 14 | 27 |
| Single functions (`kernels`, `decisions`, `steps`) | 810 | 1.035 | 1.000 | 0.635–6.236 | 21 | 15 | 677 | 11 | 86 |
| Walks, plans, pages and named families | 1649 | 1.046 | 1.000 | 0.619–8.213 | 43 | 15 | 1357 | 68 | 166 |
| Through the C export (`c` in the name) | 728 | 0.533 | 0.459 | 0.261–13.856 | 670 | 7 | 15 | 4 | 32 |
| All | 4133 | 0.919 | 1.000 | 0.261–13.856 | 734 | 40 | 2951 | 97 | 311 |
| Outside the C export, Rust side 1 ns or more | 2686 | 1.039 | 1.000 | 0.658–8.213 | 45 | 23 | 2290 | 88 | 240 |
| — reliable | 2565 | 1.036 | 1.000 | 0.658–8.213 | 41 | 17 | 2241 | 71 | 195 |
| — unreliable | 121 | 1.108 | 1.023 | 0.769–5.134 | 4 | 6 | 49 | 17 | 45 |
| Outside the C export, Rust side below 1 ns | 719 | 1.004 | 1.000 | 0.619–1.622 | 19 | 10 | 646 | 5 | 39 |
| — reliable | 413 | 1.004 | 1.000 | 0.619–1.622 | 5 | 2 | 391 | 1 | 14 |
| — unreliable | 306 | 1.003 | 1.000 | 0.635–1.539 | 14 | 8 | 255 | 4 | 25 |

- Controls (Rust against Rust): geometric mean 0.995, range 0.565–2.993, outside 0.98–1.02 in 359 cases
- Unreliable outside the C export, Rust side 1 ns or more: 121 of 2686 (control outside 0.98–1.02 in 21, processes more than 5% apart in 107, of which 99 are also more than 5% apart in cycles); median spread of the processes 0.7%
- Unreliable outside the C export, Rust side below 1 ns: 306 of 719 (control outside 0.98–1.02 in 175, processes more than 5% apart in 175, of which 172 are also more than 5% apart in cycles); median spread of the processes 1.0%
- Unreliable through the C export: 492 of 728 (control outside 0.98–1.02 in 163, processes more than 5% apart in 458, of which 457 are also more than 5% apart in cycles); median spread of the processes 15.9%
- Outside the C export below 1.00, Rust side 1 ns or more: 694, of which 626 are 0.98 or more; below 0.98 68, of them reliable 58
- Outside the C export below 1.00, Rust side below 1 ns: 232, of which 203 are 0.98 or more; below 0.98 29, of them reliable 7
- Note: two database loaders of the replay agent ran outside the lock beside processes 1 and 2 of 7 from their start at 04:45:56 until 04:50:23 (coordinator's message and replay/STATUS.md; mostly waiting for the disk, by the coordinator's account). Processes 3 to 7 started after them. The logs carry no time per test; by the timeline of process 7 (log size every 5 s) the window held about the first 74 of the 150 tests, from exact to group_counts::makoto::ordered_pages, with 62 to 87 as the uncertainty. No effect is visible: over the cases outside the C export of the first 62 tests the geometric mean is 1.0855 and 1.0864 in processes 1 and 2 and 1.0857 to 1.0920 in the others.
- Note: builds of this round beside it, from heavy.log: m61check2-other from the start to 05:28:18, m61check2-offon from 04:46:11 to 05:43:39, m61check2-est from 05:28:18 (no END line; gone from the lock files by 05:35), live-check-first from 05:28:28 and pagesdb-plain1g from 05:43:40, both to the end at 06:13:31. At most two at a time in the 15-second samples.

Measured under load 191–370 during the processes (median 283), at the start of a process 215–361, at its end 215–324, from other sessions; 1–2 builds of this round ran beside it (median 2).

Larger units, outside the C export:

| Tests ending in | Cases | Geometric mean | Range | Below 0.98 | Below 1.00 | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `queries` | 946 | 1.005 | 0.966–2.415 | 3 | 263 | 41 |
| `walk`, `walks` | 994 | 1.005 | 0.988–1.133 | 0 | 201 | 67 |
| `plans` | 189 | 1.021 | 0.875–1.190 | 9 | 61 | 39 |
| `pages` | 69 | 0.994 | 0.946–1.017 | 8 | 34 | 0 |

### All ten features

| Resolved cases | Count | Geometric mean | Median | Range | Below 0.95 | 0.95–0.98 | 0.98–1.02 | 1.02–1.05 | Above 1.05 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Outside the C export** | 4154 | 1.067 | 1.000 | 0.618–9.980 | 135 | 95 | 3122 | 139 | 663 |
| Tests ending in `queries` | 979 | 1.008 | 1.000 | 0.903–2.325 | 3 | 16 | 903 | 11 | 46 |
| Single functions (`kernels`, `decisions`, `steps`) | 819 | 1.048 | 1.000 | 0.673–9.980 | 18 | 13 | 687 | 8 | 93 |
| Walks, plans, pages and named families | 2356 | 1.099 | 1.000 | 0.618–8.173 | 114 | 66 | 1532 | 120 | 524 |
| Through the C export (`c` in the name) | 732 | 0.539 | 0.461 | 0.261–13.833 | 672 | 9 | 7 | 6 | 38 |
| All | 4886 | 0.963 | 1.000 | 0.261–13.833 | 807 | 104 | 3129 | 145 | 701 |
| Outside the C export, Rust side 1 ns or more | 3435 | 1.081 | 1.000 | 0.632–9.980 | 118 | 87 | 2469 | 136 | 625 |
| — reliable | 3217 | 1.070 | 1.000 | 0.632–9.980 | 100 | 72 | 2377 | 123 | 545 |
| — unreliable | 218 | 1.263 | 1.014 | 0.781–4.617 | 18 | 15 | 92 | 13 | 80 |
| Outside the C export, Rust side below 1 ns | 719 | 1.004 | 1.000 | 0.618–1.618 | 17 | 8 | 653 | 3 | 38 |
| — reliable | 416 | 1.005 | 1.000 | 0.618–1.618 | 4 | 2 | 394 | 0 | 16 |
| — unreliable | 303 | 1.002 | 1.000 | 0.673–1.527 | 13 | 6 | 259 | 3 | 22 |

- Controls (Rust against Rust): geometric mean 0.997, range 0.408–3.022, outside 0.98–1.02 in 446 cases
- Unreliable outside the C export, Rust side 1 ns or more: 218 of 3435 (control outside 0.98–1.02 in 34, processes more than 5% apart in 193, of which 188 are also more than 5% apart in cycles); median spread of the processes 0.9%
- Unreliable outside the C export, Rust side below 1 ns: 303 of 719 (control outside 0.98–1.02 in 194, processes more than 5% apart in 151, of which 150 are also more than 5% apart in cycles); median spread of the processes 1.2%
- Unreliable through the C export: 512 of 732 (control outside 0.98–1.02 in 218, processes more than 5% apart in 453, of which 453 are also more than 5% apart in cycles); median spread of the processes 15.5%
- Outside the C export below 1.00, Rust side 1 ns or more: 997, of which 792 are 0.98 or more; below 0.98 205, of them reliable 172
- Outside the C export below 1.00, Rust side below 1 ns: 263, of which 238 are 0.98 or more; below 0.98 25, of them reliable 6
- Note: builds of this round beside it, from heavy.log, never more than three at a time: qfix-group-ship from the start at 10:02:57 to 12:53:38, pagesdb-instr2 to 10:52:16, harden4-accepted-2 to 10:03:08, qfix-group-est 10:03:14 to 10:30:47, replay-load-main from 10:30:59 to the end at 13:32:23, replay-crate-tests-fourth 10:52:31 to 12:26:54, guards-tests-f1-cgen 12:27:05 to 13:20:49, guards-tests-f1-rest 12:53:47 to 13:08:58, guards-tests-h0-cgen 13:09:12 to 13:28:41, guards-tests-h0-rest from 13:20:52, guards-regen-h1 from 13:28:47. Which of them ran beside each test of each process is in harness-full-v6-all-times-shipping.txt.

Measured under load 151–503 during the processes (median 270), at the start of a process 151–272, at its end 242–368, from other sessions; 2–3 builds of this round ran beside it (median 3).

| Tests ending in | Cases | Geometric mean | Range | Below 0.98 | Below 1.00 | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `queries` | 979 | 1.008 | 0.903–2.325 | 19 | 282 | 57 |
| `walk`, `walks` | 1009 | 1.004 | 0.987–1.115 | 0 | 258 | 68 |
| `plans` | 189 | 1.020 | 0.875–1.190 | 14 | 66 | 40 |
| `pages` | 169 | 1.098 | 0.907–1.535 | 10 | 32 | 98 |

The tests that only this configuration has. Milestones 56 and 57 (`makoto-topk`,
`makoto-predicate`) are experimental, and their numbers will be measured
again after the cancellation fix.

| Test | Cases | Unresolved | Geometric mean | Range | Below 0.98 | of these mostly more work | Above 1.02 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `topk_orders` | 144 | 7 | 2.426 | 1.082–4.617 | 0 | 0 | 137 |
| `topk_pages` | 100 | 0 | 1.175 | 0.907–1.535 | 1 | 0 | 98 |
| `topk_queries` | 24 | 2 | 1.118 | 1.000–1.419 | 0 | 0 | 19 |
| `joint_folds` | 192 | 0 | 1.030 | 0.780–1.790 | 40 | 22 | 101 |
| `joint_queries` | 5 | 0 | 1.005 | 1.001–1.015 | 0 | 0 | 0 |
| `joint_updates` | 112 | 0 | 0.949 | 0.764–1.258 | 67 | 39 | 12 |
| `joint_writes` | 8 | 0 | 0.986 | 0.977–0.994 | 2 | 0 | 0 |
| `predicate_queries` | 11 | 3 | 1.055 | 0.957–1.155 | 1 | 0 | 6 |
| `predicate_rows` | 32 | 0 | 1.244 | 0.877–1.874 | 2 | 1 | 27 |
| `predicate_scans` | 11 | 1 | 1.200 | 0.864–1.410 | 1 | 0 | 8 |
| `predicate_short` | 99 | 1 | 1.052 | 0.970–1.436 | 2 | 1 | 28 |

| Resolved cases outside the C export | Count | Mostly different work | Mostly time per instruction | Layout can explain it | Control or processes can |
| --- | ---: | ---: | ---: | ---: | ---: |
| below 0.98, Rust side 1 ns or more | 205 | 93 | 63 | 31 | 18 |
| below 0.98, Rust side below 1 ns | 25 | 6 | 1 | 1 | 17 |
| 0.98–1.00, Rust side 1 ns or more | 792 | 0 | 0 | 59 | 733 |
| 0.98–1.00, Rust side below 1 ns | 238 | 0 | 0 | 1 | 237 |
| 1.00–1.02, Rust side 1 ns or more | 968 | 0 | 0 | 77 | 891 |
| 1.00–1.02, Rust side below 1 ns | 240 | 0 | 0 | 0 | 240 |
| above 1.02, Rust side 1 ns or more | 761 | 528 | 135 | 60 | 38 |
| above 1.02, Rust side below 1 ns | 41 | 11 | 6 | 1 | 23 |

95% of the cases whose instruction counts did not change between the v3 run and the v6 run moved by at most 3.1% (below 1 ns, 698 cases), 14.2% (1–10 ns, 252 cases), 2.2% (10 ns–1 µs, 556 cases), 2.1% (1 µs and more, 1135 cases).

### Six features against ten

The cases that both configurations have, in the shipping profile:

- outside the C export: geometric mean 1.032 -> 1.032, mean of new/old 0.9998
- 171 of 3379 moved by more than the control spread (56 up, 115 down), 34 of them with separate process ranges
- 85 of these by 0.02 or more (28 up, 57 down), 30 with separate ranges
- instruction counts equal in 2711 cases; 152 of them moved, 78 by 0.02 or more
- through the C export: geometric mean 0.532 -> 0.539, mean of new/old 1.0123
- 12 of 726 moved by more than the control spread (3 up, 9 down), 5 of them with separate process ranges
- 8 of these by 0.02 or more (1 up, 7 down), 5 with separate ranges
- instruction counts equal in 724 cases; 12 of them moved, 8 by 0.02 or more

The four extra features do not change the mean of the other cases. Single cases
can change a great deal without a change of their instruction counts:
`window_control_short` executes 3,074 instructions in both, but its Makoto time goes
from 207 to 376 ns and its Rust time from 196 to 237 ns, so the ratio falls from
0.951 to 0.632 in every process. `window_endpoints_short` goes from 203 to 377 ns
(ratio 1.043 to 0.739) and `exact_scaled` from 1.26 to 1.55 ns (0.990 to 0.798).
Such cases are rare: of 3,472 sides that take at least 10 ns and execute equally many
instructions in both executables, 15 are more than 10% slower with ten features and
2 more than 10% faster.

### The window cases in the two executables

I compared the machine code of the two shipping executables for the six window
cases. Times, addresses and the listing are in
[harness-full-v6-window-layout.txt](harness-full-v6-window-layout.txt).

Found:

- **The code is the same.** The functions with the timing loops and all 96 functions
  that the three kernels reach through direct calls have the same instructions in
  the same order. Only address constants differ. No inlining decision changed.
- **Both sides lose time, in every process.** Per window of 16 short rows, Makoto's
  `check_window` takes 169–174 ns longer, Rust's `check_window` 42 ns and Rust's
  `per_row` 68 ns.
- **The row comparison is not the cause.** `valid_row_short` alone takes the same time
  in both (7.1 ns Makoto, 6.6 and 6.7 ns Rust).
- **What the slow cases share is `kasumi_types::validate_name`**, handwritten Rust that
  both sides call once per row. Each ASCII character passes two
  range checks, each a compare and a branch. With ten features a boundary of a 64-byte
  line lies inside both checks (one is also a 4 KiB boundary), and the loop covers four
  lines. With six features it lies inside neither, and the loop covers three.
- No function involved crosses a 16 KiB page in either executable.

Suspected, not shown:

- The split loop in `validate_name` costs time on both sides. It cannot be a fixed cost
  per character: the long windows check the same 96 characters and lose only
  8–43 ns, and both `check_window` functions call `validate_name` equally often but
  lose 169 and 42 ns.
- The rest looks like mispredicted branches that depend on the addresses of the
  branches. No counter for them was read.

To decide it, link the ten-feature build again with `validate_name` moved and as little
else as possible, and time `bench_makoto_tuples`. Until then the ratios of
these cases say nothing about the port: 0.632 and 0.951 come from the same code.

### Differences from 1.00, six features

No size of a ratio is a cutoff here. A difference counts for something only if
nothing else explains it, so every resolved case outside the C export has a
verdict:

- **Mostly different work.** The slower side executes more instructions, and they
  account for at least half of the difference (on a logarithmic scale).
- **Mostly time per instruction.** The instructions account for less than half.
  Placement can cause this too, and by far more than the 95% line below the
  table: see `window_control_short` under
  [six features against ten](#six-features-against-ten).
- **Layout.** Both sides execute equally many instructions (to 0.5%), so the same
  work runs more slowly on one side, or the difference is no larger than what
  the placement of unchanged code moved between the two runs.
- **Control or process variation.** The processes reach 1.00, or a control is
  as far from 1.00 as the case.

| Resolved cases outside the C export | Count | Mostly different work | Mostly time per instruction | Layout can explain it | Control or processes can |
| --- | ---: | ---: | ---: | ---: | ---: |
| below 0.98, Rust side 1 ns or more | 68 | 27 | 10 | 24 | 7 |
| below 0.98, Rust side below 1 ns | 29 | 6 | 1 | 2 | 20 |
| 0.98–1.00, Rust side 1 ns or more | 626 | 0 | 0 | 28 | 598 |
| 0.98–1.00, Rust side below 1 ns | 203 | 0 | 0 | 1 | 202 |
| 1.00–1.02, Rust side 1 ns or more | 881 | 0 | 0 | 66 | 815 |
| 1.00–1.02, Rust side below 1 ns | 214 | 0 | 0 | 0 | 214 |
| above 1.02, Rust side 1 ns or more | 328 | 151 | 88 | 61 | 28 |
| above 1.02, Rust side below 1 ns | 44 | 12 | 3 | 1 | 28 |

95% of the cases whose instruction counts did not change between the v3 run and the v6 run moved by at most 3.1% (below 1 ns, 698 cases), 14.2% (1–10 ns, 252 cases), 2.2% (10 ns–1 µs, 556 cases), 2.1% (1 µs and more, 1135 cases).

The placement of unchanged code alone moved cases by 2.1% or more in every class.
This run therefore cannot support a claim about a difference smaller than
that, in either direction: control, layout or process variation can explain it.
Such differences, and every small gain, need an isolated confirmation on a quiet
machine.

### Cases below 0.98 outside the C export, six features

Rust side 1 ns or more per operation:

| Case | Ratio | Processes | CPU cycles, Rust / Makoto | Instructions, Makoto / Rust | ns, Makoto / Rust | Makoto's work | What can explain it | Mark |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- | --- |
| `fresh_old_32_mixed` | 0.658 | 0.658–0.659 | 0.659 | 136.2 / 86.2 | 11.80 / 7.75 | more | mostly more work | reliable |
| `fresh_old_32_first` | 0.659 | 0.656–0.661 | 0.659 | 136.2 / 86.2 | 11.81 / 7.76 | more | mostly more work | reliable |
| `fresh_old_32_near` | 0.659 | 0.658–0.660 | 0.660 | 136.2 / 86.2 | 11.74 / 7.73 | more | mostly more work | reliable |
| `fresh_old_32_last` | 0.659 | 0.658–0.659 | 0.660 | 136.2 / 86.2 | 11.71 / 7.72 | more | mostly more work | reliable |
| `fresh_old_32_past` | 0.659 | 0.658–0.660 | 0.659 | 136.2 / 86.2 | 11.76 / 7.73 | more | mostly more work | reliable |
| `fresh_old_32_one` | 0.659 | 0.658–0.659 | 0.659 | 136.2 / 86.2 | 11.72 / 7.72 | more | mostly more work | reliable |
| `fresh_old_32_wide` | 0.659 | 0.658–0.660 | 0.660 | 136.2 / 86.2 | 11.75 / 7.74 | more | mostly more work | reliable |
| `learned_windows_1` | 0.738 | 0.737–0.739 | 0.738 | 107.1 / 91.1 | 5.85 / 4.31 | more | mostly more work | reliable |
| `fresh_old_4_mixed` | 0.741 | 0.740–0.743 | 0.742 | 28.0 / 24.0 | 1.47 / 1.08 | more | mostly more work | reliable |
| `field_fixed` | 0.743 | 0.737–0.769 | 0.744 | 1,057.8 / 806.8 | 56.28 / 41.67 | more | mostly more work | reliable |
| `fresh_old_64_mixed` | 0.748 | 0.747–0.751 | 0.748 | 264.5 / 180.5 | 20.69 / 15.46 | more | mostly more work | reliable |
| `fresh_old_8_near` | 0.760 | 0.752–0.763 | 0.761 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_first` | 0.760 | 0.753–0.763 | 0.761 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_past` | 0.761 | 0.755–0.764 | 0.762 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_wide` | 0.761 | 0.758–0.767 | 0.762 | 52.1 / 39.1 | 2.87 / 2.18 | more | mostly more work | reliable |
| `fresh_old_8_mixed` | 0.761 | 0.759–0.764 | 0.762 | 52.1 / 39.1 | 2.87 / 2.18 | more | mostly more work | reliable |
| `fresh_old_8_last` | 0.762 | 0.745–0.766 | 0.763 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_one` | 0.762 | 0.760–0.770 | 0.763 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_16_past` | 0.765 | 0.764–0.766 | 0.766 | 63.1 / 45.1 | 5.24 / 4.01 | more | mostly more work | reliable |
| `fresh_old_16_one` | 0.765 | 0.765–0.767 | 0.766 | 63.1 / 45.1 | 5.27 / 4.03 | more | mostly more work | reliable |
| `fresh_old_16_wide` | 0.765 | 0.763–0.768 | 0.765 | 63.1 / 45.1 | 5.27 / 4.03 | more | mostly more work | reliable |
| `fresh_old_16_first` | 0.766 | 0.765–0.768 | 0.766 | 63.1 / 45.1 | 5.25 / 4.03 | more | mostly more work | reliable |
| `fresh_old_16_near` | 0.766 | 0.765–0.767 | 0.766 | 63.1 / 45.1 | 5.28 / 4.05 | more | mostly more work | reliable |
| `fresh_old_16_last` | 0.766 | 0.765–0.766 | 0.766 | 63.1 / 45.1 | 5.25 / 4.02 | more | mostly more work | reliable |
| `fresh_old_16_mixed` | 0.766 | 0.765–0.767 | 0.766 | 63.1 / 45.1 | 5.25 / 4.02 | more | mostly more work | reliable |
| `exact_group_mixed_sum` | 0.769 | 0.758–1.070 | 0.769 | 4,062.6 / 6,424.6 | 429.38 / 328.92 | less | control or process variation | unreliable: spread |
| `learned_predict_1_miss` | 0.859 | 0.859–0.860 | 0.859 | 34.1 / 31.1 | 1.54 / 1.32 | more | layout | reliable |
| `learned_predict_1_range` | 0.871 | 0.864–0.879 | 0.871 | 34.1 / 31.1 | 1.60 / 1.40 | more | layout | unreliable: control |
| `request_only_plan_empty` | 0.875 | 0.871–0.876 | 0.876 | 51.1 / 51.1 | 2.47 / 2.16 | same | layout | reliable |
| `request_plan_whole` | 0.875 | 0.875–0.876 | 0.875 | 51.1 / 51.1 | 2.47 / 2.16 | same | layout | reliable |
| `request_only_plan_whole` | 0.875 | 0.874–0.877 | 0.876 | 51.1 / 51.1 | 2.47 / 2.17 | same | layout | reliable |
| `request_plan_empty` | 0.875 | 0.874–0.876 | 0.876 | 51.1 / 51.1 | 2.47 / 2.16 | same | layout | reliable |
| `learned_predict_3_range` | 0.908 | 0.847–0.960 | 0.907 | 61.0 / 63.5 | 3.06 / 2.79 | less | layout | unreliable: spread |
| `learned_predict_2_point` | 0.912 | 0.909–0.916 | 0.913 | 52.1 / 50.0 | 2.41 / 2.20 | more | layout | reliable |
| `word_key_overlap` | 0.925 | 0.892–0.948 | 0.925 | 27.3 / 25.3 | 2.03 / 1.87 | more | layout | unreliable: spread |
| `word_key_short8` | 0.928 | 0.916–0.955 | 0.929 | 23.1 / 23.1 | 1.56 / 1.47 | same | layout | reliable |
| `winner_run_reverse_beyond` | 0.931 | 0.918–0.943 | 0.933 | 963.7 / 960.7 | 49.07 / 45.65 | same | layout | reliable |
| `learned_predict_2_miss` | 0.932 | 0.920–0.947 | 0.933 | 42.7 / 46.1 | 2.08 / 1.93 | less | layout | reliable |
| `valid_row_short` | 0.933 | 0.933–0.936 | 0.934 | 111.7 / 108.7 | 7.08 / 6.61 | more | layout | reliable |
| `window_short` | 0.934 | 0.925–0.942 | 0.934 | 4,222.9 / 3,760.0 | 226.32 / 210.37 | more | mostly more work | reliable |
| `word_key_short16` | 0.935 | 0.912–0.953 | 0.935 | 27.6 / 25.6 | 1.97 / 1.86 | more | layout | reliable |
| `window_long` | 0.936 | 0.934–0.938 | 0.936 | 21,095.9 / 20,633.0 | 1,009.15 / 945.48 | more | mostly time per instruction | reliable |
| `short_plan_sixteen` | 0.946 | 0.941–0.948 | 0.946 | 47,764.6 / 46,849.6 | 2,991.55 / 2,820.95 | more | mostly time per instruction | reliable |
| `admission_page_low_ties` | 0.946 | 0.943–0.947 | 0.946 | 33,701.7 / 33,551.7 | 1,971.03 / 1,857.91 | same | layout | reliable |
| `short_plan_nine` | 0.947 | 0.945–0.963 | 0.948 | 47,831.6 / 46,916.6 | 3,000.00 / 2,839.84 | more | mostly time per instruction | reliable |
| `offset_lookup_reject_candidate` | 0.951 | 0.934–0.974 | 0.952 | 48,044.4 / 47,251.4 | 2,914.06 / 2,779.30 | more | mostly time per instruction | reliable |
| `cost_lookup_ids_mixed_id` | 0.951 | 0.858–1.100 | 0.952 | 475.1 / 470.1 | 50.03 / 47.12 | more | control or process variation | unreliable: spread |
| `window_control_short` | 0.951 | 0.947–0.962 | 0.951 | 3,074.0 / 3,019.0 | 207.11 / 195.72 | more | mostly time per instruction | reliable |
| `admission_page_low_replace` | 0.954 | 0.952–0.957 | 0.954 | 41,482.1 / 41,332.1 | 2,458.50 / 2,351.24 | same | layout | reliable |
| `cost_lookup_ids_prefix` | 0.955 | 0.919–1.117 | 0.949 | 657.0 / 655.0 | 77.14 / 75.64 | same | control or process variation | unreliable: spread |
| `offset_interval_short` | 0.956 | 0.953–0.956 | 0.958 | 34.8 / 32.8 | 1.75 / 1.67 | more | layout | reliable |
| `offset_lookup_reject_posting` | 0.957 | 0.944–0.974 | 0.957 | 50,343.4 / 49,562.4 | 3,052.08 / 2,904.95 | more | mostly time per instruction | reliable |
| `direction_page_low_conflict_reverse` | 0.957 | 0.949–0.961 | 0.958 | 28,890.7 / 28,877.7 | 1,730.14 / 1,661.46 | same | layout | reliable |
| `primary_insert_long` | 0.958 | 0.956–0.961 | 0.958 | 562.1 / 560.1 | 26.58 / 25.46 | same | layout | reliable |
| `direction_page_low_alias` | 0.962 | 0.953–0.967 | 0.962 | 28,011.7 / 27,995.7 | 1,705.08 / 1,646.48 | same | layout | reliable |
| `remaining_page_low_dense` | 0.962 | 0.958–0.966 | 0.962 | 33,658.5 / 33,120.5 | 1,908.20 / 1,835.94 | more | mostly time per instruction | reliable |
| `primary_insert_long_equal` | 0.962 | 0.954–1.227 | 0.962 | 554.1 / 552.1 | 26.03 / 25.18 | same | control or process variation | unreliable: spread |
| `admission_page_high_ties` | 0.964 | 0.959–0.967 | 0.964 | 31,195.7 / 31,166.7 | 1,859.86 / 1,788.57 | same | layout | reliable |
| `cutoff_run_upper` | 0.966 | 0.961–0.973 | 0.967 | 100.6 / 100.6 | 4.55 / 4.35 | same | layout | reliable |
| `offset_query_reject_group` | 0.966 | 0.950–0.995 | 0.967 | 184,213.0 / 182,220.0 | 11,809.88 / 11,484.50 | more | mostly time per instruction | reliable |
| `admission_page_high_replace` | 0.967 | 0.957–0.981 | 0.968 | 41,036.6 / 41,009.6 | 2,406.25 / 2,352.22 | same | layout | reliable |
| `packed_layout` | 0.967 | 0.965–0.968 | 0.967 | 33.4 / 33.4 | 1.47 / 1.42 | same | control or process variation | unreliable: control |
| `valid_row_long` | 0.967 | 0.958–0.971 | 0.967 | 1,188.7 / 1,185.7 | 61.10 / 59.19 | same | layout | reliable |
| `cutoff_query_in_discount` | 0.970 | 0.891–1.169 | 0.970 | 487,430.0 / 488,227.6 | 51,822.94 / 49,020.75 | same | control or process variation | unreliable: spread |
| `short_plan_ties` | 0.972 | 0.965–0.977 | 0.973 | 56,889.6 / 55,974.6 | 3,438.14 / 3,329.42 | more | mostly more work | reliable |
| `offset_interval_many` | 0.973 | 0.970–0.986 | 0.973 | 596.8 / 607.8 | 32.15 / 31.29 | less | mostly time per instruction | reliable |
| `direction_page_high_alias_reverse` | 0.978 | 0.974–0.992 | 0.978 | 28,476.7 / 28,700.7 | 1,659.18 / 1,628.42 | less | mostly time per instruction | reliable |
| `word_query_pair16` | 0.978 | 0.958–1.019 | 0.980 | 198,144.5 / 195,617.5 | 13,408.88 / 13,099.00 | more | control or process variation | unreliable: spread |

Rust side below 1 ns, a class of its own because the placement of the code and
the timer loop weigh as much as the operation:

| Case | Ratio | Processes | CPU cycles, Rust / Makoto | Instructions, Makoto / Rust | ns, Makoto / Rust | Makoto's work | What can explain it | Mark |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- | --- |
| `first_unequal` | 0.619 | 0.615–0.622 | 0.630 | 30.4 / 18.4 | 1.28 / 0.79 | more | mostly more work | reliable |
| `winner_miss` | 0.635 | 0.581–0.742 | 0.638 | 19.1 / 15.1 | 1.11 / 0.76 | more | mostly more work | unreliable: spread |
| `winner_hit` | 0.678 | 0.551–0.779 | 0.679 | 19.1 / 15.1 | 1.05 / 0.72 | more | mostly more work | unreliable: spread |
| `winner_stop` | 0.678 | 0.663–0.699 | 0.678 | 19.1 / 15.1 | 1.09 / 0.76 | more | mostly more work | unreliable: spread |
| `winner_mixed` | 0.690 | 0.641–0.719 | 0.692 | 19.1 / 15.1 | 1.06 / 0.75 | more | mostly more work | unreliable: spread |
| `cutoff_eligible` | 0.769 | 0.512–1.001 | 0.770 | 12.1 / 12.1 | 0.82 / 0.51 | same | control or process variation | unreliable: spread |
| `fresh_old_2_mixed` | 0.780 | 0.778–0.781 | 0.781 | 16.0 / 14.0 | 0.79 / 0.62 | more | mostly more work | reliable |
| `inclusive` | 0.838 | 0.835–0.845 | 0.839 | 12.0 / 11.0 | 0.53 / 0.45 | more | mostly time per instruction | reliable |
| `refill_full_one` | 0.873 | 0.784–0.878 | 0.874 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: spread |
| `refill_full_first` | 0.875 | 0.844–0.875 | 0.875 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: control |
| `refill_full_past` | 0.875 | 0.843–0.895 | 0.877 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: spread |
| `refill_full_near` | 0.879 | 0.865–0.900 | 0.879 | 11.1 / 10.1 | 0.50 / 0.43 | more | control or process variation | reliable |
| `refill_full_wide` | 0.879 | 0.838–0.945 | 0.881 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: control+spread |
| `refill_full_last` | 0.885 | 0.741–1.251 | 0.887 | 11.1 / 10.1 | 0.52 / 0.43 | more | control or process variation | unreliable: control+spread |
| `remaining_consume_zero` | 0.901 | 0.702–1.552 | 0.903 | 9.1 / 9.1 | 0.45 / 0.40 | same | control or process variation | unreliable: spread |
| `refill_full_mixed` | 0.905 | 0.872–1.055 | 0.906 | 11.1 / 10.1 | 0.49 / 0.44 | more | control or process variation | unreliable: control+spread |
| `residual_probes_last` | 0.938 | 0.370–2.734 | 0.938 | 10.1 / 10.1 | 1.14 / 0.49 | same | control or process variation | unreliable: spread |
| `tiny_fixed_owner` | 0.944 | 0.654–1.193 | 0.944 | 11.1 / 11.1 | 0.88 / 0.86 | same | control or process variation | unreliable: spread |
| `merge_cost` | 0.944 | 0.942–0.945 | 0.944 | 14.0 / 14.0 | 0.70 / 0.66 | same | layout | reliable |
| `remaining_consume_last` | 0.950 | 0.577–1.087 | 0.951 | 9.1 / 9.1 | 0.42 / 0.40 | same | control or process variation | unreliable: spread |
| `posting_scalar_string_array` | 0.959 | 0.897–1.072 | 0.961 | 9.1 / 10.1 | 0.44 / 0.42 | less | control or process variation | unreliable: spread |
| `residual_probes_mixed` | 0.961 | 0.401–0.993 | 0.960 | 10.1 / 10.1 | 1.14 / 0.48 | same | control or process variation | unreliable: control+spread |
| `direction_keys_empty` | 0.964 | 0.960–0.966 | 0.965 | 10.2 / 10.2 | 0.51 / 0.49 | same | layout | reliable |
| `posting_scalar_boolean` | 0.971 | 0.838–1.029 | 0.972 | 9.1 / 10.1 | 0.42 / 0.41 | less | control or process variation | unreliable: spread |
| `posting_scalar_decimal` | 0.971 | 0.868–1.436 | 0.972 | 9.1 / 10.1 | 0.45 / 0.41 | less | control or process variation | unreliable: spread |
| `posting_scalar_string` | 0.972 | 0.969–1.023 | 0.972 | 9.1 / 10.1 | 0.42 / 0.41 | less | control or process variation | unreliable: spread |
| `posting_scalar_number` | 0.973 | 0.969–0.974 | 0.974 | 9.1 / 10.1 | 0.42 / 0.41 | less | control or process variation | reliable |
| `row_sum_single` | 0.973 | 0.937–0.998 | 0.976 | 8.1 / 8.1 | 0.43 / 0.42 | same | control or process variation | unreliable: control+spread |
| `posting_scalar_number_array` | 0.977 | 0.968–1.075 | 0.979 | 9.1 / 10.1 | 0.43 / 0.41 | less | control or process variation | unreliable: spread |

The cases from 0.98 to 1.00 are in
[harness-full-v6-below.txt](harness-full-v6-below.txt) with their range over
the processes, control, cycles and instruction counts. The raw files hold
the ratio of the CPU cycles but not the cycles of each side.

Unresolved cases by test: `primary_walks` 23, `learned_steps` 9, `learned_queries` 6, `range_walks` 5, `conjunct_walks` 3, `medium_ranges` 1, `offset_kernels` 1, `short_kernels` 1, `posting_queries` 1, `row_queries` 1, `packed_sets` 1, `runpage_steps` 1, `ordinal_kernels` 1, `tuples` 1, `boolean_walks` 1, `candidate_walks` 1, `coverage_walk` 1, `coverage_decisions` 1, `posting_decisions` 1, `probe_walk` 1, `row_walks` 1, `stored_walks` 1, `estimate_walks` 1, `narrow_decisions` 1. The same file lists what
their P-core pairs say. One of them is below 0.98 there: `valid_step_short`, 0.848
in two processes.

### Cases below 0.98 outside the C export, all ten features

`joint_updates` holds the most: 67 of its 112 cases, mean 0.949. Changes in a table that
the batch owns are at 0.871 against the Rust reference and at 0.948 against the safe
Rust table with the port's layout; changes from a published table are at 1.010 and
0.972. The lowest are `class_to_new` and `new_class` (0.764–0.785 against the
reference), where Makoto executes 31–37% more instructions. Against the safe table
the same changes are at 0.950–1.024, so most of that gap comes with the layout, not
from the compiled functions. The
[ten lowest cases](harness-full-v6-joint-updates-lowest.txt) are listed with their
instructions on each side.

| Case | Ratio | Processes | CPU cycles, Rust / Makoto | Instructions, Makoto / Rust | ns, Makoto / Rust | Makoto's work | What can explain it | Mark |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- | --- |
| `window_control_short` | 0.632 | 0.631–0.640 | 0.633 | 3,074.0 / 3,019.0 | 376.02 / 237.39 | more | mostly time per instruction | reliable |
| `fresh_old_32_past` | 0.658 | 0.658–0.660 | 0.659 | 136.2 / 86.2 | 11.82 / 7.77 | more | mostly more work | reliable |
| `fresh_old_32_first` | 0.659 | 0.658–0.660 | 0.659 | 136.2 / 86.2 | 11.75 / 7.75 | more | mostly more work | reliable |
| `fresh_old_32_last` | 0.659 | 0.655–0.660 | 0.659 | 136.2 / 86.2 | 11.84 / 7.80 | more | mostly more work | reliable |
| `fresh_old_32_near` | 0.659 | 0.658–0.659 | 0.659 | 136.2 / 86.2 | 11.75 / 7.74 | more | mostly more work | reliable |
| `fresh_old_32_one` | 0.659 | 0.657–0.662 | 0.660 | 136.2 / 86.2 | 11.81 / 7.80 | more | mostly more work | reliable |
| `fresh_old_32_wide` | 0.659 | 0.658–0.660 | 0.660 | 136.2 / 86.2 | 11.80 / 7.76 | more | mostly more work | reliable |
| `fresh_old_32_mixed` | 0.659 | 0.658–0.660 | 0.659 | 136.2 / 86.2 | 11.79 / 7.76 | more | mostly more work | reliable |
| `learned_windows_1` | 0.739 | 0.736–0.740 | 0.740 | 107.1 / 91.1 | 5.90 / 4.36 | more | mostly more work | reliable |
| `window_endpoints_short` | 0.739 | 0.738–0.742 | 0.740 | 3,074.0 / 3,760.0 | 376.95 / 278.97 | less | mostly time per instruction | reliable |
| `fresh_old_4_mixed` | 0.741 | 0.739–0.743 | 0.741 | 28.0 / 24.0 | 1.47 / 1.09 | more | mostly more work | reliable |
| `field_fixed` | 0.745 | 0.735–0.768 | 0.746 | 990.8 / 806.8 | 55.32 / 41.90 | more | mostly more work | reliable |
| `fresh_old_64_mixed` | 0.745 | 0.740–0.745 | 0.745 | 264.5 / 180.5 | 20.85 / 15.50 | more | mostly more work | reliable |
| `fresh_old_8_past` | 0.753 | 0.741–0.764 | 0.754 | 52.1 / 39.1 | 2.92 / 2.19 | more | mostly more work | reliable |
| `fresh_old_8_first` | 0.757 | 0.746–0.763 | 0.757 | 52.1 / 39.1 | 2.92 / 2.20 | more | mostly more work | reliable |
| `fresh_old_8_one` | 0.760 | 0.750–0.764 | 0.760 | 52.1 / 39.1 | 2.85 / 2.18 | more | mostly more work | reliable |
| `fresh_old_8_near` | 0.761 | 0.756–0.767 | 0.762 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_last` | 0.761 | 0.755–0.766 | 0.762 | 52.1 / 39.1 | 2.87 / 2.17 | more | mostly more work | reliable |
| `fresh_old_8_wide` | 0.762 | 0.759–0.764 | 0.763 | 52.1 / 39.1 | 2.86 / 2.18 | more | mostly more work | reliable |
| `fresh_old_8_mixed` | 0.762 | 0.750–0.765 | 0.762 | 52.1 / 39.1 | 2.85 / 2.17 | more | mostly more work | reliable |
| `joint_update_batch_32x7_class_to_new` | 0.764 | 0.760–0.796 | 0.764 | 1,730.2 / 1,264.7 | 125.13 / 95.63 | more | mostly more work | reliable |
| `fresh_old_16_first` | 0.765 | 0.765–0.766 | 0.766 | 63.1 / 45.1 | 5.25 / 4.03 | more | mostly more work | reliable |
| `fresh_old_16_near` | 0.765 | 0.764–0.766 | 0.766 | 63.1 / 45.1 | 5.27 / 4.03 | more | mostly more work | reliable |
| `fresh_old_16_one` | 0.765 | 0.762–0.766 | 0.765 | 63.1 / 45.1 | 5.27 / 4.04 | more | mostly more work | reliable |
| `fresh_old_16_wide` | 0.765 | 0.764–0.767 | 0.766 | 63.1 / 45.1 | 5.29 / 4.05 | more | mostly more work | reliable |
| `fresh_old_16_mixed` | 0.765 | 0.765–0.767 | 0.766 | 63.1 / 45.1 | 5.28 / 4.04 | more | mostly more work | reliable |
| `joint_update_batch_32x7_new_class` | 0.766 | 0.764–0.768 | 0.766 | 1,430.0 / 1,043.0 | 104.84 / 80.27 | more | mostly more work | reliable |
| `fresh_old_16_last` | 0.766 | 0.764–0.768 | 0.766 | 63.1 / 45.1 | 5.29 / 4.06 | more | mostly more work | reliable |
| `fresh_old_16_past` | 0.766 | 0.764–0.766 | 0.766 | 63.1 / 45.1 | 5.29 / 4.05 | more | mostly more work | reliable |
| `joint_update_batch_63x7_class_to_new` | 0.770 | 0.768–0.774 | 0.770 | 1,799.2 / 1,333.7 | 129.56 / 100.17 | more | mostly more work | reliable |
| `joint_update_batch_3x2_class_to_new` | 0.776 | 0.771–0.779 | 0.776 | 1,081.5 / 817.5 | 69.75 / 54.18 | more | mostly more work | reliable |
| `joint_update_batch_63x7_new_class` | 0.776 | 0.770–0.777 | 0.776 | 1,499.2 / 1,112.2 | 109.92 / 85.26 | more | mostly more work | reliable |
| `joint_safe_fold_rows_64x8_not_one` | 0.780 | 0.778–0.783 | 0.780 | 2,408.2 / 2,382.2 | 167.11 / 130.25 | more | mostly time per instruction | reliable |
| `joint_update_batch_8x3_new_class` | 0.780 | 0.778–0.782 | 0.780 | 940.9 / 712.9 | 63.66 / 49.62 | more | mostly more work | reliable |
| `exact_group_mixed_sum` | 0.781 | 0.753–1.264 | 0.781 | 4,062.6 / 6,424.6 | 422.26 / 331.12 | less | control or process variation | unreliable: spread |
| `joint_safe_fold_rows_64x3_not_one` | 0.781 | 0.779–0.785 | 0.781 | 2,374.4 / 2,343.4 | 166.30 / 129.91 | more | mostly time per instruction | reliable |
| `joint_safe_update_batch_3x2_class` | 0.781 | 0.770–0.853 | 0.781 | 796.9 / 746.9 | 62.06 / 48.04 | more | mostly time per instruction | unreliable: spread |
| `joint_update_batch_8x3_class_to_new` | 0.781 | 0.775–0.786 | 0.781 | 1,241.0 / 934.5 | 82.79 / 64.43 | more | mostly more work | reliable |
| `joint_update_batch_3x2_new_class` | 0.785 | 0.783–0.786 | 0.785 | 781.3 / 595.8 | 50.88 / 40.07 | more | mostly more work | reliable |
| `exact_scaled` | 0.798 | 0.791–0.802 | 0.800 | 20.8 / 29.8 | 1.55 / 1.24 | less | mostly time per instruction | reliable |
| `joint_safe_fold_classes_9x8_not_one` | 0.805 | 0.801–0.808 | 0.805 | 1,289.6 / 1,073.6 | 71.90 / 57.92 | more | mostly more work | reliable |
| `joint_safe_fold_rows_48x2_not_one` | 0.811 | 0.811–0.812 | 0.812 | 2,015.1 / 1,999.1 | 141.02 / 114.36 | more | mostly time per instruction | reliable |
| `joint_safe_update_batch_8x3_class` | 0.840 | 0.787–0.858 | 0.841 | 859.9 / 809.9 | 64.90 / 53.45 | more | mostly time per instruction | unreliable: spread |
| `joint_update_batch_3x2_class` | 0.844 | 0.816–0.871 | 0.844 | 797.3 / 765.3 | 58.10 / 48.97 | more | mostly time per instruction | unreliable: spread |
| `joint_safe_update_batch_32x7_class` | 0.844 | 0.834–0.865 | 0.844 | 974.0 / 924.0 | 78.93 / 65.94 | more | mostly time per instruction | reliable |
| `valid_step_short` | 0.850 | 0.849–0.854 | 0.853 | 48.2 / 42.2 | 3.09 / 2.63 | more | mostly more work | reliable |
| `joint_safe_fold_rows_32x8_not_one` | 0.853 | 0.852–0.854 | 0.854 | 1,646.4 / 1,652.4 | 107.37 / 91.78 | same | layout | reliable |
| `learned_predict_1_range` | 0.855 | 0.850–0.857 | 0.855 | 34.1 / 31.1 | 1.60 / 1.36 | more | mostly more work | reliable |
| `learned_predict_1_miss` | 0.859 | 0.857–0.862 | 0.861 | 34.1 / 31.1 | 1.54 / 1.33 | more | layout | reliable |
| `predicate_scan_missing_10000` | 0.864 | 0.851–0.874 | 0.866 | 5,155,549.1 / 4,292,156.5 | 276,847.17 / 238,375.00 | more | control or process variation | reliable |
| `joint_update_batch_8x3_class` | 0.868 | 0.831–0.872 | 0.869 | 860.0 / 828.0 | 62.35 / 53.89 | more | mostly time per instruction | reliable |
| `joint_safe_update_batch_63x7_class` | 0.870 | 0.854–0.875 | 0.870 | 1,043.0 / 993.0 | 81.61 / 71.39 | more | mostly time per instruction | reliable |
| `cost_lookup_ids_suffix` | 0.874 | 0.814–1.043 | 0.874 | 706.4 / 704.4 | 94.12 / 86.64 | same | control or process variation | unreliable: spread |
| `request_plan_empty` | 0.875 | 0.874–0.878 | 0.876 | 51.1 / 51.1 | 2.47 / 2.16 | same | layout | reliable |
| `request_plan_whole` | 0.875 | 0.873–0.876 | 0.875 | 51.1 / 51.1 | 2.49 / 2.18 | same | layout | reliable |
| `request_only_plan_empty` | 0.876 | 0.875–0.877 | 0.877 | 51.1 / 51.1 | 2.47 / 2.17 | same | layout | reliable |
| `joint_safe_update_published_3x2_class` | 0.876 | 0.858–0.906 | 0.876 | 1,783.8 / 1,730.3 | 114.65 / 99.95 | more | mostly time per instruction | unreliable: spread |
| `request_only_plan_whole` | 0.877 | 0.874–0.882 | 0.877 | 51.1 / 51.1 | 2.50 / 2.19 | same | layout | reliable |
| `predicate_row_missing` | 0.877 | 0.853–0.890 | 0.877 | 520.2 / 435.2 | 27.15 / 23.78 | more | mostly more work | reliable |
| `joint_update_batch_32x7_class` | 0.877 | 0.863–0.888 | 0.877 | 974.0 / 942.0 | 77.26 / 67.48 | more | mostly time per instruction | reliable |
| `joint_safe_update_published_8x3_class` | 0.879 | 0.873–0.930 | 0.879 | 1,954.8 / 1,900.8 | 133.20 / 117.52 | more | mostly time per instruction | unreliable: spread |
| `joint_update_batch_3x2_insert` | 0.882 | 0.871–0.903 | 0.878 | 588.8 / 540.8 | 40.86 / 35.87 | more | mostly more work | reliable |
| `joint_update_batch_8x3_row` | 0.887 | 0.869–0.901 | 0.887 | 1,163.0 / 1,065.0 | 85.15 / 74.95 | more | mostly more work | reliable |
| `joint_update_batch_63x7_class` | 0.888 | 0.878–0.896 | 0.888 | 1,043.0 / 1,011.0 | 81.19 / 72.16 | more | mostly time per instruction | reliable |
| `joint_fold_classes_9x8_not_one` | 0.891 | 0.888–0.895 | 0.892 | 1,289.5 / 1,134.5 | 71.74 / 63.93 | more | mostly more work | reliable |
| `joint_safe_update_published_3x2_insert` | 0.892 | 0.881–0.913 | 0.892 | 1,582.8 / 1,545.6 | 100.25 / 88.66 | more | mostly time per instruction | reliable |
| `joint_update_published_63x7_class` | 0.892 | 0.664–0.963 | 0.893 | 2,944.6 / 2,696.6 | 266.21 / 226.09 | more | mostly more work | unreliable: spread |
| `joint_update_batch_8x3_new_first_row` | 0.893 | 0.889–0.896 | 0.893 | 1,115.6 / 997.1 | 68.30 / 60.88 | more | mostly more work | reliable |
| `joint_safe_fold_classes_8x3_not_one` | 0.897 | 0.891–0.903 | 0.897 | 787.5 / 695.5 | 46.31 / 41.50 | more | mostly more work | reliable |
| `joint_update_published_3x2_insert` | 0.899 | 0.872–0.955 | 0.899 | 1,582.5 / 1,595.6 | 100.47 / 90.81 | less | mostly time per instruction | unreliable: spread |
| `joint_safe_update_published_32x7_class` | 0.899 | 0.888–0.937 | 0.900 | 2,326.1 / 2,272.1 | 158.33 / 142.79 | more | mostly time per instruction | unreliable: spread |
| `joint_safe_update_batch_8x3_row` | 0.900 | 0.894–0.920 | 0.900 | 1,163.0 / 1,133.0 | 86.58 / 77.87 | more | mostly time per instruction | reliable |
| `cutoff_query_in_single` | 0.903 | 0.832–1.024 | 0.904 | 464,654.0 / 465,280.0 | 48,572.88 / 48,125.00 | same | control or process variation | unreliable: spread |
| `joint_safe_fold_classes_3x2_not_one` | 0.903 | 0.900–0.922 | 0.904 | 665.3 / 629.3 | 42.08 / 38.30 | more | mostly more work | reliable |
| `topk_page_low_falling_1000_10` | 0.907 | 0.882–0.937 | 0.907 | 129,024.6 / 123,592.9 | 11,981.25 / 10,982.85 | more | mostly time per instruction | unreliable: spread |
| `joint_update_batch_32x7_insert` | 0.908 | 0.899–0.921 | 0.909 | 765.9 / 717.9 | 56.27 / 51.29 | more | mostly more work | reliable |
| `word_key_overlap` | 0.909 | 0.884–0.952 | 0.911 | 27.3 / 25.3 | 2.12 / 1.90 | more | layout | unreliable: spread |
| `word_key_short16` | 0.909 | 0.884–0.949 | 0.908 | 27.6 / 25.6 | 2.10 / 1.91 | more | layout | unreliable: spread |
| `joint_safe_update_batch_3x2_insert` | 0.910 | 0.904–0.946 | 0.910 | 588.9 / 566.4 | 40.58 / 36.98 | more | mostly time per instruction | reliable |
| `joint_update_published_3x2_class` | 0.912 | 0.866–0.932 | 0.912 | 1,783.8 / 1,821.9 | 114.48 / 104.65 | less | mostly time per instruction | unreliable: spread |
| `joint_update_batch_3x2_new_first_row` | 0.912 | 0.886–0.930 | 0.912 | 966.9 / 824.3 | 54.49 / 49.27 | more | mostly more work | reliable |
| `joint_update_published_8x3_class` | 0.912 | 0.906–0.919 | 0.912 | 1,955.1 / 1,975.1 | 132.84 / 121.52 | less | mostly time per instruction | reliable |
| `joint_update_batch_32x7_new_first_row` | 0.912 | 0.897–0.918 | 0.912 | 1,750.7 / 1,596.2 | 103.52 / 94.35 | more | mostly more work | reliable |
| `joint_safe_fold_classes_3x2_one` | 0.915 | 0.907–0.927 | 0.915 | 660.3 / 622.3 | 41.65 / 38.15 | more | mostly more work | reliable |
| `joint_update_published_32x7_class` | 0.917 | 0.905–0.934 | 0.917 | 2,326.1 / 2,322.1 | 158.53 / 145.28 | same | layout | reliable |
| `joint_safe_update_published_32x7_insert` | 0.918 | 0.916–0.968 | 0.918 | 2,124.8 / 2,086.8 | 142.03 / 131.15 | more | mostly time per instruction | unreliable: spread |
| `joint_safe_fold_classes_8x3_all` | 0.921 | 0.913–0.925 | 0.921 | 1,247.5 / 1,117.5 | 81.42 / 74.91 | more | mostly more work | reliable |
| `joint_update_batch_63x7_new_first_row` | 0.922 | 0.891–0.926 | 0.921 | 2,423.5 / 2,224.0 | 151.82 / 139.78 | more | mostly more work | reliable |
| `offset_lookup_reject_candidate` | 0.923 | 0.917–0.932 | 0.923 | 48,044.4 / 47,251.4 | 2,966.15 / 2,729.83 | more | mostly time per instruction | reliable |
| `joint_update_batch_3x2_new_last_row` | 0.924 | 0.906–0.931 | 0.924 | 830.4 / 746.4 | 46.96 / 43.29 | more | mostly more work | reliable |
| `joint_safe_fold_classes_8x3_two` | 0.926 | 0.920–0.936 | 0.927 | 941.5 / 847.5 | 59.10 / 54.97 | more | mostly more work | reliable |
| `joint_safe_fold_rows_16x8_not_one` | 0.926 | 0.924–0.935 | 0.926 | 1,236.8 / 1,258.8 | 79.00 / 73.02 | less | mostly time per instruction | reliable |
| `offset_lookup_reject_posting` | 0.927 | 0.924–0.934 | 0.927 | 50,343.4 / 49,562.4 | 3,088.21 / 2,869.80 | more | mostly time per instruction | reliable |
| `joint_safe_update_published_63x7_class` | 0.927 | 0.913–1.078 | 0.927 | 2,944.4 / 2,890.6 | 230.50 / 242.44 | more | control or process variation | unreliable: spread |
| `joint_safe_fold_rows_16x4_not_one` | 0.928 | 0.925–0.936 | 0.928 | 1,210.8 / 1,228.8 | 77.86 / 72.16 | less | mostly time per instruction | reliable |
| `winner_run_reverse_beyond` | 0.930 | 0.923–0.939 | 0.937 | 997.2 / 994.2 | 50.38 / 46.75 | same | layout | reliable |
| `joint_update_batch_3x2_row` | 0.930 | 0.922–0.946 | 0.931 | 1,039.0 / 941.0 | 67.64 / 62.85 | more | mostly more work | reliable |
| `joint_update_batch_8x3_new_last_row` | 0.930 | 0.926–0.934 | 0.930 | 900.9 / 816.9 | 53.28 / 49.53 | more | mostly more work | reliable |
| `joint_update_published_32x7_insert` | 0.932 | 0.916–0.942 | 0.933 | 2,125.1 / 2,096.1 | 142.59 / 132.64 | more | mostly time per instruction | reliable |
| `joint_update_batch_63x7_row` | 0.932 | 0.925–0.941 | 0.932 | 1,493.3 / 1,395.3 | 107.60 / 100.34 | more | mostly more work | reliable |
| `joint_safe_update_batch_8x3_new_first_row` | 0.935 | 0.927–0.941 | 0.935 | 1,115.3 / 1,068.8 | 68.70 / 64.33 | more | mostly more work | reliable |
| `valid_row_short` | 0.935 | 0.933–0.936 | 0.935 | 111.7 / 108.7 | 7.12 / 6.65 | more | layout | reliable |
| `joint_safe_fold_classes_8x3_one` | 0.938 | 0.935–0.946 | 0.938 | 690.3 / 632.3 | 40.92 / 38.37 | more | mostly more work | reliable |
| `joint_safe_update_batch_32x7_insert` | 0.938 | 0.920–0.957 | 0.939 | 766.0 / 743.5 | 55.41 / 51.97 | more | mostly time per instruction | reliable |
| `joint_update_batch_32x7_new_last_row` | 0.938 | 0.935–0.944 | 0.938 | 995.1 / 911.1 | 60.13 / 56.56 | more | mostly more work | reliable |
| `word_key_short8` | 0.940 | 0.932–0.949 | 0.941 | 23.1 / 23.1 | 1.55 / 1.46 | same | layout | reliable |
| `joint_safe_fold_classes_9x8_not_half` | 0.940 | 0.934–0.945 | 0.941 | 1,967.8 / 1,835.8 | 136.85 / 129.22 | more | mostly more work | reliable |
| `joint_safe_fold_classes_9x8_one` | 0.941 | 0.933–0.943 | 0.941 | 696.3 / 646.3 | 41.59 / 38.95 | more | mostly more work | reliable |
| `joint_update_batch_63x7_new_last_row` | 0.941 | 0.935–0.946 | 0.941 | 1,018.5 / 934.5 | 61.83 / 58.07 | more | mostly more work | reliable |
| `learned_predict_2_miss` | 0.941 | 0.930–0.948 | 0.941 | 42.7 / 46.1 | 2.08 / 1.95 | less | layout | reliable |
| `window_short` | 0.941 | 0.939–0.942 | 0.941 | 4,222.9 / 3,760.0 | 295.65 / 278.24 | more | mostly more work | reliable |
| `joint_safe_fold_classes_9x8_all` | 0.942 | 0.933–0.958 | 0.942 | 3,651.9 / 3,405.9 | 280.98 / 266.23 | more | mostly more work | reliable |
| `joint_safe_fold_classes_9x8_two` | 0.942 | 0.940–0.946 | 0.943 | 1,118.6 / 1,040.6 | 74.66 / 70.29 | more | mostly more work | reliable |
| `joint_safe_fold_classes_9x8_half` | 0.943 | 0.938–0.944 | 0.943 | 1,963.1 / 1,829.1 | 137.31 / 128.71 | more | mostly more work | reliable |
| `admission_page_low_ties` | 0.944 | 0.941–0.949 | 0.944 | 32,947.2 / 32,797.2 | 1,937.01 / 1,829.75 | same | layout | reliable |
| `window_long` | 0.946 | 0.943–0.948 | 0.946 | 21,095.9 / 20,633.0 | 1,036.13 / 979.53 | more | mostly time per instruction | reliable |
| `eligibility_query_mixed` | 0.947 | 0.912–1.047 | 0.948 | 214,726.0 / 214,737.0 | 15,156.38 / 14,531.25 | same | control or process variation | unreliable: spread |
| `offset_query_reject_group` | 0.948 | 0.945–0.961 | 0.950 | 184,088.9 / 182,095.9 | 12,127.62 / 11,559.88 | more | mostly time per instruction | reliable |
| `short_plan_sixteen` | 0.950 | 0.940–0.953 | 0.951 | 47,831.6 / 46,916.5 | 3,018.22 / 2,856.75 | more | mostly time per instruction | reliable |
| `joint_safe_update_batch_3x2_class_to_new` | 0.950 | 0.949–0.953 | 0.950 | 1,081.5 / 1,003.5 | 69.54 / 66.14 | more | mostly more work | reliable |
| `short_plan_nine` | 0.951 | 0.946–0.957 | 0.952 | 47,764.6 / 46,849.6 | 3,000.00 / 2,849.62 | more | mostly time per instruction | reliable |
| `joint_safe_fold_classes_32x8_one` | 0.951 | 0.949–0.960 | 0.951 | 736.4 / 722.4 | 45.02 / 42.84 | more | mostly time per instruction | reliable |
| `joint_update_batch_32x7_row` | 0.951 | 0.945–0.956 | 0.951 | 1,381.3 / 1,283.3 | 97.24 / 92.56 | more | mostly more work | reliable |
| `joint_update_batch_8x3_insert` | 0.952 | 0.935–0.954 | 0.952 | 651.8 / 603.8 | 42.72 / 40.65 | more | mostly more work | reliable |
| `admission_page_low_replace` | 0.952 | 0.950–0.959 | 0.952 | 40,691.7 / 40,541.7 | 2,431.97 / 2,321.94 | same | layout | reliable |
| `joint_safe_fold_classes_16x4_not_one` | 0.953 | 0.948–0.975 | 0.953 | 885.6 / 841.6 | 50.84 / 48.58 | more | mostly more work | reliable |
| `direction_page_low_alias` | 0.954 | 0.950–0.962 | 0.954 | 28,063.7 / 28,047.7 | 1,644.20 / 1,571.29 | same | layout | reliable |
| `joint_safe_fold_classes_48x2_not_one` | 0.954 | 0.950–0.957 | 0.955 | 785.5 / 789.5 | 47.49 / 45.39 | less | mostly time per instruction | reliable |
| `joint_safe_update_batch_63x7_row` | 0.954 | 0.946–0.966 | 0.954 | 1,493.3 / 1,463.3 | 108.08 / 102.76 | more | mostly time per instruction | reliable |
| `word_classify_overlap15` | 0.956 | 0.943–0.998 | 0.955 | 159,758.2 / 157,227.2 | 11,296.81 / 10,692.62 | more | mostly time per instruction | unreliable: spread |
| `direction_page_low_conflict_reverse` | 0.957 | 0.950–0.958 | 0.957 | 28,865.7 / 28,852.7 | 1,700.85 / 1,615.23 | same | layout | reliable |
| `joint_safe_update_batch_3x2_new_first_row` | 0.957 | 0.952–0.982 | 0.957 | 966.9 / 920.4 | 54.64 / 52.82 | more | mostly more work | reliable |
| `predicate_query_scan_missing` | 0.957 | 0.936–1.008 | 0.957 | 21,530,491.0 / 20,426,630.0 | 1,935,375.00 / 1,903,208.00 | more | control or process variation | unreliable: spread |
| `word_classify_overlap9` | 0.958 | 0.930–1.008 | 0.959 | 159,769.2 / 157,236.2 | 11,072.94 / 10,640.62 | more | control or process variation | unreliable: spread |
| `joint_safe_update_batch_8x3_class_to_new` | 0.959 | 0.957–0.962 | 0.959 | 1,241.2 / 1,167.2 | 82.78 / 79.27 | more | mostly more work | reliable |
| `primary_insert_long` | 0.959 | 0.952–0.963 | 0.959 | 562.1 / 560.1 | 26.65 / 25.63 | same | layout | reliable |
| `offset_interval_short` | 0.960 | 0.953–0.965 | 0.962 | 34.8 / 32.8 | 1.78 / 1.70 | more | layout | reliable |
| `offset_plan_reject_candidate` | 0.960 | 0.942–0.970 | 0.961 | 143,015.6 / 140,513.6 | 8,806.00 / 8,497.41 | more | mostly time per instruction | reliable |
| `primary_insert_long_equal` | 0.960 | 0.957–0.964 | 0.960 | 554.1 / 552.1 | 26.06 / 25.13 | same | layout | reliable |
| `short_plan_ties` | 0.960 | 0.951–0.973 | 0.962 | 56,822.6 / 55,907.6 | 3,497.41 / 3,363.28 | more | mostly time per instruction | reliable |
| `word_query_pair16` | 0.960 | 0.926–1.011 | 0.959 | 199,642.6 / 197,115.6 | 13,843.88 / 13,281.31 | more | control or process variation | unreliable: spread |
| `remaining_page_low_dense` | 0.961 | 0.952–0.965 | 0.961 | 33,019.5 / 32,409.5 | 1,908.20 / 1,840.50 | more | mostly time per instruction | reliable |
| `joint_safe_update_batch_32x7_new_first_row` | 0.961 | 0.952–0.962 | 0.961 | 1,717.5 / 1,671.0 | 103.56 / 99.59 | more | mostly more work | reliable |
| `admission_page_high_ties` | 0.962 | 0.958–0.965 | 0.963 | 30,796.7 / 30,767.7 | 1,799.81 / 1,732.75 | same | layout | reliable |
| `short_plan_mixed` | 0.962 | 0.945–0.966 | 0.963 | 61,541.6 / 60,782.6 | 4,135.41 / 3,959.62 | more | mostly time per instruction | reliable |
| `joint_update_batch_63x7_insert` | 0.962 | 0.953–0.967 | 0.963 | 835.0 / 787.0 | 60.42 / 58.08 | more | mostly more work | reliable |
| `short_query_mixed` | 0.962 | 0.953–0.965 | 0.962 | 100,024.5 / 99,398.5 | 6,627.56 / 6,328.12 | more | mostly time per instruction | reliable |
| `short_lookup_mixed` | 0.963 | 0.937–0.970 | 0.965 | 22,159.4 / 22,159.4 | 1,525.39 / 1,459.96 | same | layout | reliable |
| `word_classify_pair16` | 0.963 | 0.929–0.978 | 0.967 | 159,595.5 / 157,066.5 | 11,005.12 / 10,651.12 | more | mostly time per instruction | unreliable: spread |
| `joint_safe_fold_classes_16x8_one` | 0.963 | 0.956–0.978 | 0.964 | 692.3 / 662.3 | 41.95 / 40.38 | more | mostly more work | reliable |
| `joint_safe_update_batch_3x2_new_last_row` | 0.963 | 0.952–0.975 | 0.963 | 863.9 / 836.4 | 47.14 / 45.64 | more | mostly more work | reliable |
| `joint_safe_fold_classes_64x3_one` | 0.964 | 0.961–0.968 | 0.964 | 826.5 / 842.5 | 49.63 / 47.78 | less | mostly time per instruction | reliable |
| `joint_safe_fold_classes_16x4_one` | 0.964 | 0.957–0.977 | 0.964 | 692.3 / 662.3 | 42.03 / 40.47 | more | mostly more work | reliable |
| `joint_safe_fold_classes_3x2_all` | 0.965 | 0.963–0.969 | 0.965 | 881.5 / 827.5 | 56.28 / 54.35 | more | mostly more work | reliable |
| `joint_safe_fold_classes_64x8_one` | 0.965 | 0.961–0.968 | 0.965 | 826.5 / 842.5 | 49.90 / 48.15 | less | mostly time per instruction | reliable |
| `joint_safe_fold_classes_3x2_two` | 0.966 | 0.959–0.978 | 0.966 | 881.5 / 827.5 | 56.35 / 54.52 | more | mostly more work | reliable |
| `valid_row_long` | 0.966 | 0.959–0.969 | 0.966 | 1,188.7 / 1,185.7 | 62.13 / 59.93 | same | layout | reliable |
| `cutoff_run_upper` | 0.967 | 0.962–0.971 | 0.969 | 100.6 / 100.6 | 4.54 / 4.37 | same | layout | reliable |
| `joint_safe_fold_classes_16x8_not_one` | 0.967 | 0.961–0.975 | 0.967 | 1,261.6 / 1,185.6 | 68.27 / 65.98 | more | mostly more work | reliable |
| `joint_safe_update_batch_8x3_new_last_row` | 0.968 | 0.963–0.971 | 0.968 | 917.6 / 890.1 | 53.26 / 51.60 | more | mostly more work | reliable |
| `short_only_plan_mixed` | 0.968 | 0.956–0.976 | 0.968 | 61,541.6 / 61,543.6 | 4,161.47 / 4,011.75 | same | layout | reliable |
| `short_query_nine` | 0.968 | 0.960–0.993 | 0.969 | 85,599.0 / 84,847.0 | 5,557.25 / 5,375.00 | more | mostly time per instruction | reliable |
| `joint_safe_fold_classes_16x4_two` | 0.968 | 0.963–0.975 | 0.968 | 1,000.5 / 962.5 | 64.27 / 62.09 | more | mostly more work | reliable |
| `joint_safe_fold_classes_48x2_one` | 0.968 | 0.965–0.976 | 0.969 | 780.5 / 782.5 | 47.38 / 45.86 | same | layout | reliable |
| `short_plan_inspect` | 0.969 | 0.950–0.982 | 0.970 | 131,129.6 / 128,627.6 | 8,295.56 / 8,040.38 | more | mostly more work | reliable |
| `joint_safe_fold_classes_32x8_not_one` | 0.969 | 0.964–0.976 | 0.969 | 1,569.8 / 1,605.8 | 87.25 / 84.41 | less | mostly time per instruction | reliable |
| `joint_safe_fold_classes_48x2_all` | 0.969 | 0.967–0.984 | 0.969 | 1,122.4 / 1,148.4 | 69.66 / 67.41 | less | mostly time per instruction | reliable |
| `joint_safe_update_batch_3x2_row` | 0.969 | 0.964–0.969 | 0.969 | 1,039.0 / 1,009.0 | 67.82 / 65.67 | more | mostly more work | reliable |
| `joint_safe_update_batch_32x7_new_last_row` | 0.969 | 0.960–0.982 | 0.969 | 995.0 / 967.5 | 60.37 / 58.65 | more | mostly more work | reliable |
| `short_query_inspect` | 0.970 | 0.955–0.978 | 0.970 | 165,227.5 / 163,180.5 | 11,057.31 / 10,700.50 | more | mostly time per instruction | reliable |
| `predicate_short_eq_text_mixed_1` | 0.970 | 0.966–0.995 | 0.971 | 2,036.8 / 2,022.8 | 128.09 / 125.32 | more | mostly time per instruction | reliable |
| `joint_safe_fold_classes_48x2_two` | 0.970 | 0.968–0.974 | 0.971 | 1,121.8 / 1,147.8 | 69.38 / 67.45 | less | mostly time per instruction | reliable |
| `admission_page_high_replace` | 0.971 | 0.954–0.978 | 0.971 | 40,253.7 / 40,226.7 | 2,434.25 / 2,345.70 | same | layout | reliable |
| `joint_safe_update_published_3x2_row` | 0.971 | 0.947–1.006 | 0.972 | 2,025.8 / 1,991.9 | 120.77 / 116.18 | more | control or process variation | unreliable: spread |
| `joint_safe_update_batch_63x7_class_to_new` | 0.971 | 0.967–1.024 | 0.971 | 1,799.5 / 1,751.5 | 129.60 / 126.05 | more | control or process variation | unreliable: spread |
| `joint_safe_fold_classes_16x8_two` | 0.972 | 0.967–0.974 | 0.972 | 1,110.5 / 1,072.5 | 73.89 / 71.71 | more | mostly more work | reliable |
| `joint_safe_update_published_8x3_row` | 0.972 | 0.948–1.013 | 0.972 | 2,258.1 / 2,224.1 | 145.89 / 140.62 | more | control or process variation | unreliable: spread |
| `joint_safe_update_batch_32x7_class_to_new` | 0.972 | 0.968–0.983 | 0.972 | 1,730.3 / 1,682.3 | 124.93 / 121.73 | more | mostly more work | reliable |
| `joint_safe_fold_classes_64x3_not_one` | 0.972 | 0.971–0.977 | 0.972 | 1,059.5 / 1,115.5 | 62.26 / 60.49 | less | mostly time per instruction | reliable |
| `offset_interval_many` | 0.973 | 0.969–0.981 | 0.973 | 596.8 / 607.8 | 32.54 / 31.59 | less | mostly time per instruction | reliable |
| `joint_safe_update_batch_8x3_insert` | 0.973 | 0.971–0.975 | 0.973 | 651.9 / 629.4 | 42.89 / 41.72 | more | mostly more work | reliable |
| `predicate_short_exists_1` | 0.973 | 0.965–0.982 | 0.973 | 963.4 / 949.4 | 60.14 / 58.39 | more | mostly more work | reliable |
| `word_query_overlap15` | 0.975 | 0.946–1.013 | 0.977 | 198,141.8 / 195,613.0 | 13,494.75 / 13,255.25 | more | control or process variation | unreliable: spread |
| `joint_safe_fold_classes_16x4_all` | 0.975 | 0.965–0.990 | 0.975 | 1,616.8 / 1,562.8 | 106.96 / 104.01 | more | mostly more work | reliable |
| `joint_safe_update_batch_63x7_new_last_row` | 0.975 | 0.955–0.984 | 0.975 | 1,018.7 / 991.2 | 62.01 / 60.33 | more | mostly more work | reliable |
| `learned_predict_2_point` | 0.975 | 0.974–0.981 | 0.976 | 52.1 / 50.0 | 2.41 / 2.35 | more | control or process variation | unreliable: control |
| `word_query_mixed15` | 0.976 | 0.914–1.031 | 0.976 | 212,840.0 / 210,829.0 | 15,374.94 / 14,856.81 | more | control or process variation | unreliable: spread |
| `direction_page_high_conflict` | 0.976 | 0.967–0.983 | 0.976 | 28,004.7 / 28,227.7 | 1,605.64 / 1,565.43 | less | mostly time per instruction | reliable |
| `short_only_query_mixed` | 0.976 | 0.968–0.992 | 0.975 | 100,496.0 / 100,505.0 | 6,598.94 / 6,447.88 | same | layout | reliable |
| `joint_update_published_3x2_new_last_row` | 0.976 | 0.952–0.994 | 0.976 | 5,899.9 / 5,800.2 | 304.82 / 299.78 | more | mostly more work | reliable |
| `joint_safe_update_batch_63x7_insert` | 0.976 | 0.973–0.981 | 0.977 | 835.0 / 812.5 | 60.38 / 59.08 | more | mostly more work | reliable |
| `joint_safe_fold_rows_9x8_not_one` | 0.977 | 0.973–0.980 | 0.977 | 1,082.8 / 1,111.8 | 67.89 / 66.36 | less | mostly time per instruction | reliable |
| `joint_safe_fold_classes_32x8_two` | 0.977 | 0.972–0.980 | 0.977 | 1,198.5 / 1,192.5 | 79.71 / 77.92 | more | mostly time per instruction | reliable |
| `joint_update_published_3x2_new_first_row` | 0.977 | 0.920–0.990 | 0.977 | 5,941.2 / 5,890.3 | 311.38 / 305.60 | more | mostly time per instruction | unreliable: spread |
| `joint_write_63x7_row` | 0.977 | 0.972–0.987 | 0.977 | 60,645.2 / 60,264.2 | 3,989.67 / 3,911.82 | more | mostly time per instruction | reliable |
| `word_query_overlap9` | 0.978 | 0.953–1.024 | 0.978 | 198,302.0 / 195,771.0 | 13,489.62 / 13,489.50 | more | control or process variation | unreliable: spread |
| `word_classify_mixed15` | 0.978 | 0.901–1.062 | 0.980 | 174,482.2 / 172,123.2 | 12,031.25 / 12,307.25 | more | control or process variation | unreliable: spread |
| `offset_query_reject_hi` | 0.978 | 0.948–0.984 | 0.977 | 175,158.0 / 173,153.0 | 11,614.62 / 11,359.38 | more | mostly more work | reliable |
| `joint_write_63x7_class` | 0.978 | 0.958–0.985 | 0.978 | 55,051.5 / 54,736.5 | 3,778.69 / 3,668.03 | more | mostly time per instruction | reliable |
| `direction_page_high_default` | 0.978 | 0.971–0.987 | 0.978 | 27,994.7 / 28,213.7 | 1,609.54 / 1,586.59 | less | mostly time per instruction | reliable |
| `short_query_ties` | 0.979 | 0.965–0.995 | 0.981 | 95,187.0 / 94,435.0 | 6,021.00 / 5,885.50 | more | mostly time per instruction | reliable |
| `joint_safe_fold_classes_64x3_two` | 0.979 | 0.976–0.987 | 0.979 | 1,213.6 / 1,267.6 | 74.90 / 73.34 | less | layout | reliable |
| `joint_safe_update_batch_32x7_row` | 0.979 | 0.973–0.981 | 0.979 | 1,381.2 / 1,351.2 | 96.89 / 94.75 | more | layout | reliable |
| `predicate_row_long_number` | 0.979 | 0.972–0.982 | 0.980 | 5,034.2 / 4,863.2 | 316.40 / 309.47 | more | layout | reliable |
| `word_query_fixed7` | 0.980 | 0.896–1.090 | 0.980 | 189,730.4 / 189,725.4 | 12,664.06 / 12,325.50 | same | control or process variation | unreliable: spread |

| Case | Ratio | Processes | CPU cycles, Rust / Makoto | Instructions, Makoto / Rust | ns, Makoto / Rust | Makoto's work | What can explain it | Mark |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- | --- |
| `first_unequal` | 0.618 | 0.616–0.618 | 0.629 | 30.4 / 18.4 | 1.29 / 0.80 | more | mostly more work | reliable |
| `winner_mixed` | 0.673 | 0.552–0.695 | 0.674 | 19.1 / 15.1 | 1.09 / 0.71 | more | mostly more work | unreliable: spread |
| `winner_miss` | 0.679 | 0.600–0.714 | 0.681 | 19.1 / 15.1 | 1.15 / 0.73 | more | mostly more work | unreliable: spread |
| `winner_hit` | 0.679 | 0.665–0.739 | 0.681 | 19.1 / 15.1 | 1.06 / 0.74 | more | mostly more work | unreliable: spread |
| `winner_stop` | 0.683 | 0.653–0.727 | 0.686 | 19.1 / 15.1 | 1.11 / 0.74 | more | mostly more work | unreliable: spread |
| `fresh_old_2_mixed` | 0.782 | 0.781–0.785 | 0.783 | 16.0 / 14.0 | 0.80 / 0.63 | more | mostly more work | reliable |
| `leaf_mode_equal` | 0.809 | 0.561–1.714 | 0.809 | 10.1 / 11.1 | 0.73 / 0.49 | less | control or process variation | unreliable: spread |
| `inclusive` | 0.838 | 0.836–0.856 | 0.839 | 12.0 / 11.0 | 0.53 / 0.44 | more | mostly time per instruction | reliable |
| `refill_full_past` | 0.867 | 0.724–1.108 | 0.870 | 11.1 / 10.1 | 0.50 / 0.43 | more | control or process variation | unreliable: spread |
| `refill_full_first` | 0.868 | 0.836–1.032 | 0.868 | 11.1 / 10.1 | 0.50 / 0.43 | more | control or process variation | unreliable: spread |
| `refill_full_one` | 0.871 | 0.863–0.880 | 0.873 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | reliable |
| `refill_full_mixed` | 0.872 | 0.866–1.180 | 0.873 | 11.1 / 10.1 | 0.49 / 0.44 | more | control or process variation | unreliable: spread |
| `refill_full_last` | 0.874 | 0.867–1.123 | 0.875 | 11.1 / 10.1 | 0.50 / 0.45 | more | control or process variation | unreliable: control+spread |
| `refill_full_near` | 0.875 | 0.694–1.124 | 0.876 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: spread |
| `refill_full_wide` | 0.875 | 0.872–1.488 | 0.877 | 11.1 / 10.1 | 0.49 / 0.43 | more | control or process variation | unreliable: spread |
| `cutoff_eligible` | 0.925 | 0.538–1.428 | 0.925 | 12.1 / 12.1 | 0.65 / 0.53 | same | control or process variation | unreliable: spread |
| `residual_probes_all` | 0.928 | 0.425–2.764 | 0.928 | 10.1 / 10.1 | 1.15 / 0.51 | same | control or process variation | unreliable: control+spread |
| `tiny_fixed_owner` | 0.951 | 0.932–1.352 | 0.951 | 11.1 / 11.1 | 0.90 / 0.99 | same | control or process variation | unreliable: control+spread |
| `tiny_fixed_hit` | 0.953 | 0.538–1.163 | 0.952 | 11.1 / 11.1 | 1.03 / 0.90 | same | control or process variation | unreliable: control+spread |
| `tiny_fixed_both` | 0.959 | 0.856–1.105 | 0.958 | 11.1 / 11.1 | 0.87 / 0.91 | same | control or process variation | unreliable: spread |
| `direction_keys_empty` | 0.964 | 0.962–0.965 | 0.962 | 10.2 / 10.2 | 0.50 / 0.48 | same | layout | reliable |
| `posting_scalar_number` | 0.966 | 0.964–0.973 | 0.967 | 9.1 / 10.1 | 0.43 / 0.42 | less | control or process variation | reliable |
| `posting_scalar_number_array` | 0.970 | 0.843–1.082 | 0.972 | 9.1 / 10.1 | 0.43 / 0.42 | less | control or process variation | unreliable: spread |
| `posting_scalar_mixed` | 0.974 | 0.953–1.103 | 0.974 | 9.1 / 10.1 | 0.43 / 0.41 | less | control or process variation | unreliable: spread |
| `posting_scalar_string_array` | 0.978 | 0.746–1.206 | 0.976 | 9.1 / 10.1 | 0.43 / 0.43 | less | control or process variation | unreliable: spread |

### What moved since the v3 run

A case moved if its ratio changed by more than the range of its controls over
the processes of both runs.

- outside the C export: geometric mean 1.031 -> 1.032, mean of new/old 1.0016
- 284 of 3344 moved by more than the control spread (176 up, 108 down), 125 of them with separate process ranges
- 165 of these by 0.02 or more (106 up, 59 down), 106 with separate ranges
- instruction counts equal in 2641 cases; 192 of them moved, 108 by 0.02 or more
- through the C export: geometric mean 0.526 -> 0.533, mean of new/old 1.0133
- 19 of 727 moved by more than the control spread (7 up, 12 down), 11 of them with separate process ranges
- 16 of these by 0.02 or more (6 up, 10 down), 11 with separate ranges
- instruction counts equal in 726 cases; 19 of them moved, 16 by 0.02 or more

The predictions of the handoff, shipping profile:

| Cases | Prediction | v3 | v6 | Result |
| --- | --- | ---: | ---: | --- |
| `request_keys_none`, `_short`, `_group`, `_value`, `_second` | 1.00 | 0.537–0.771 | 0.998–1.001 | met |
| `request_keys_unlimited` | 1.00 | 1.521 | 0.998 | met; the port lost its lead, 0.43 to 0.65 ns |
| `word_lookup_overlap9`, `_overlap15`, `_pair16` | 1.00 | 0.889–0.893 | 1.001–1.007 | met |
| `request_plan_empty`, `_whole` and their `only` forms | 0.875 | 0.969 | 0.875 | met; the Makoto time is unchanged (2.46 and 2.47 ns), the Rust side fell from 2.38 to 2.16 ns |
| `word_classify_overlap9`, `_overlap15`, `_pair16` | 0.93–0.96 | 1.018–1.075 | 0.982–0.990 | fell less than predicted |
| `word_query_overlap9`, `_overlap15`, `_pair16` | 0.93–0.96 | 0.996–1.046 | 0.978–0.991 | fell less than predicted; its processes reach 1.00 |

These are the numbers of the six-feature run. In the ten-feature run the first four
rows come out the same (0.994–1.002 for the keys and the lookups that were
compared, 0.875–0.877 for the plans), but `word_classify_*` is at 0.956–0.963 and
`word_query_*` at 0.960–0.978 with the same instruction counts to 0.5%. The
prediction for these two is therefore neither met nor refuted: they depend on the
placement of the code, and most of them are marked unreliable.

Most other moves are not changes of the code: 192 of the 284 moved cases execute
the same number of instructions on both sides in both runs. Their cause is the
placement of the code in the executable or the machine, not `v6`. The size of
these moves depends on the time per operation, as the line under the
table of verdicts shows, and is largest from 1 to 10 ns.

## Established profile (LTO off, 16 codegen units)

### The six features of the 08:01 run

Pending: this campaign is queued and has not started.

Pending: this campaign is queued and has not started.

Pending: this campaign is queued and has not started.

### All ten features

Not run, by the coordinator's decision. See [Not done](#not-done).

Not run, by the coordinator's decision. See [Not done](#not-done).

Not run, by the coordinator's decision. See [Not done](#not-done).

### Cases below 0.98 outside the C export, six features

Pending: this campaign is queued and has not started.

Pending: this campaign is queued and has not started.

Pending: this campaign is queued and has not started.

### What moved since the v3 run

Pending: this campaign is queued and has not started.

## Reliability

A process counts for a case if it has at least eight P-core pairs and five
P-core control pairs, and a case needs three such processes. Otherwise it is
unresolved. A resolved case is marked unreliable if its median control (Rust
against Rust) is outside 0.98–1.02, or if its highest and lowest process differ
by more than 5% of the ratio. The marks only label a case; no pair and no
case is left out because of them.

In the six-feature shipping run the seven processes agree on the means: over each
of three parts of the suite their geometric means are within 0.7% of each other.
All seven ran under load, so this does not show what a quiet machine would give.
Single cases disagree far more, above all the fastest: 306 of the 719 resolved cases
outside the C export whose Rust side takes less than 1 ns are unreliable,
against 121 of the other 2,686. In 271 of the 282 cases whose processes are more
than 5% apart in CPU time they are also more than 5% apart in CPU cycles, so the
clock rate of the cores is not the cause.

In the six-feature shipping run 75.3% of the pairs had both halves on P cores,
18.7% on E cores and 6.0% on one of each (v3: 83.0%, 13.3% and 3.7%). In 71
cases fewer than three processes count (v3: 82).

## Method

- **Source.** A copy of the live tree taken on 24 December at 20:28 and again at
  23:31 after a restart of the machine, with the same hash both times
  (`94be3a9c…45da9d73`). It holds milestones 53–57, 61 and 63.
- **Generated files.** `request` and `words` were regenerated in the copy with
  `v6` and compared, without `--write`: the C and the inline Rust are the same
  byte for byte. The other generated files were not regenerated.
- **Six features.** `makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts`
  (`makoto-seek` selects `makoto-tuples`), 150 tests and 4,204 cases.
- **Ten features.** The six and `makoto-tuples,makoto-topk,makoto-predicate,makoto-joint`,
  161 tests. This is every feature of the crate that selects Makoto code.
- **Runs.** Seven processes per profile, two at a time, four warm-up and thirty
  measured pairs in alternating order, fifteen control pairs, paired thread CPU
  time. All seven processes of a profile ran in one hold of the lock, without
  the load gate.
- **Ratio of a case.** The median over the processes that count of the ratio on
  P cores. The 08:01 run also read cases from the pairs of all cores and counted
  controls of one to four pairs. The v3 numbers here follow the corrected rule,
  so they differ slightly from [harness-full.md](harness-full.md).
- **Time of each test.** From the second campaign on, the size of every log and
  the running builds were recorded once a second. The `harness-full-v6-…times-….txt`
  files give the start and end of each test and the builds beside it. The
  first campaign has this only for process 7, to five seconds.

Commands, from the frozen copy with its own `CARGO_TARGET_DIR`:

```sh
cargo test --release --locked --offline -p kasumi-query --features "$FEATURES" --lib --no-run
# established profile: CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
seq 7 | xargs -P 2 -I{} sh -c '$BIN bench_makoto --ignored --nocapture --test-threads=1 >{}.log'

python3 benchmarks/makoto-port/summarize.py --harness-full-v6                  # the tables of every run
python3 benchmarks/makoto-port/summarize.py --harness-full-v6 below shipping   # also: every, verdicts, moves, configs, profiles, cores, cases REGEX
```

SHA-256 of the executables:

| Run | Executable |
| --- | --- |
| Six features, shipping | `490fb0f9e3567cfeda90d4d0dc4bd495da5ab31a2bcfdff6daeff211c62dc1a4` |
| Ten features, shipping | `fb47236cb697e28feab6bf2ae1f3546fe2061136715a202e572097f5e67f01b3` |
| Six features, established | `d624609c0465a0e241f13197e80c44eeeb09ae3d52e0ed555507b53f339ca20e` |
| Ten features, established | `c25caac2c21de449d952194d21f45495d12e1e9a5350eb41e191805965c4e277` |

## Faults found in the harness

Found by reading the frozen source. None was fixed.

1. **A query case never times a complete build without Makoto.** The selector
   changes one component, and the Rust side keeps every other component on
   Makoto. 219 case names contain `_only`.
2. **Selector reads differ for the `Counts` cases.** `Counts.use_rust() || X.use_rust()`
   in `src/group_counts/{request,histogram,intake,tally,direction}.rs` reads two
   thread-local values on the Makoto side and one on the Rust side. A library
   build has neither. `request_plan_empty` executes equal instruction counts on
   both sides, so the optimizer may remove the difference there.
3. **Three byte-loop families raise the mean.** `first_mismatches`,
   `equal_ranges` and `medium_ranges` time 1,024 copies of one pair against the
   original byte loop, not the best safe Rust. Without them the shipping mean
   is 1.016 instead of 1.032 (v3: the same).
4. **Repeated inputs.** `request_keys_*` time 256 copies of one request.
5. **Two names occur twice** when `makoto-counts` and `makoto-joint` are both on:
   `cutoff_query_joint_ready` and `cutoff_query_joint_deferred`. The raw files
   call the second pair `joint_queries__…`.
6. **The control is a second copy of the loop** in `compare`, so cases below
   about 1 ns show controls of 0.6–3 from code placement alone. In
   `compare_inputs` both sides share one copy, so its control is about 1 by
   construction and says little.
7. **Preparation outside the timed part.** `predicate_row_*` builds the filter
   program before the timer starts, and `word_lookup_*` prepares its keys there,
   on both sides.
8. **Reused keys.** The joint batch cases `new_class` and `class_to_new` use the same
   class key again (read in `docs/makoto-port-source-checks/joint-independent-OWN-RESULTS.md`,
   not checked here).

## Not done

- **Cache order.** This crate's harness has no switch that would show whether one
  side finds inputs in the cache because the other has just read them. By reading,
  both sides use the same inputs in every pair and the order alternates.
- Separate executables with the features on and off were not compared.
- For most cases there is no comparison with the best safe Rust on the same data
  layout. `joint_updates` has one, in
  [harness-full-v6-joint-updates-lowest.txt](harness-full-v6-joint-updates-lowest.txt).
- The ten features were not measured in the established profile. The coordinator
  dropped that run: milestones 56 and 57 are measured again after the cancellation
  fix, and the last step of the port runs both profiles on the final tree.
- The cause of the slow window cases was narrowed down, not proven.
- In the first campaign the logs carry no time per test, so work beside it can be
  placed only approximately.
- The two orders of a pair (Rust first, Makoto first) cannot be told apart: the raw
  files keep only medians ([note](harness-full-v6-pair-order.txt)).
