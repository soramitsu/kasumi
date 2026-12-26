# F146 · Can selective overrides pay for themselves?

F145 picked a fastest executor on 102 of 128 original queries and beat work counts consistently on just one layout. That panel's fixed savings reversed without the scattered case. The question here is whether keeping the work choice by default and learning when an alternative covers extra planning costs can make the win general.

* Learn from calibration layouts only. Repeat the F145 eight-executor measurements on the 256 F144 training queries to replace unusually noisy labels on a less busy machine. Use the two earlier 96-query calibration sets if needed. Measure incremental decision costs on training inputs. Preserve independent records of fitted parameters and controls. Freeze before evaluating test choices.
* Reuse the original, shifted and spatial panels for comparison with F145. Reserve a fourth panel with new domains and matched physical orders. Each has eight layouts of 100,000 rows and 16 queries per layout. Check complete bitmaps and require exact equivalence to the original work-count rule for the accelerated implementation.
* Compare fastest picks on shared fixed-executor times. Report how many overrides helped and hurt, and compare with ignoring planning cost. Measure complete warm streams including planning and consumption of each answer bitmap. Compare the learned policy, original work, equivalently optimized work and F145 in three runs of 13 matched trials per layout. Success requires strictly lower median latency on all eight original layouts in each run. Track load, ties and the separate contributions of faster planning and changing executors.

## Before test choices, after fitting the tree

The selected coordinates 2, 9 and 10 all use work metadata. Drop unreferenced sample features for the deployed comparison. Keep the full inspection meter as a control and time the reduced feature path separately at higher repetition count for clock resolution. Require matching full and reduced proposals on every evaluation query. Compare all three paid baselines as planned. The cost-free comparison sets both fees to zero without changing the model.

## Exploratory follow-up before timing labels for the fourth panel

The shared tree changed three decisions on the dispersed layout and five on the interleaved layout on the original panel. The former helped while all five partition changes hurt under the primary clocks. Keep those results and timings. Test whether learning a separate tree for each starting work executor avoids pooling their different costs. Reuse all sixteen possible features, the existing training inputs, split penalties and shrinkage. Require ten cases even for a root action. Charge the measured full-feature price, compare zero cost and check all proposals on the same fixed tables. This comparison is exploratory and does not replace the paired primary policy.

The separate fits improved the fastest-pick count against work on the three archived primary tables. Add a matched planning-plus-execution check for that alternative on the original eight layouts only, in three new runs. Keep its full inspection and prices unchanged. Evaluate it against the three controls in the same program. This is a secondary comparison on reused queries.
