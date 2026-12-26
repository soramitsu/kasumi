# Equivalent work-count calculation

The function quick returns eight u32 fields. In order they are the selected executor, a cutoff flag, shortest posting count, total posting count, first posting count, winning work score, first field attaining the shortest count and joint window size. The flag is one on a zero-cost shortcut or when a partition scan reached a cutoff, possibly at the last leaf. It counts decisions where the stopping criterion fired. The flag does not quantify the number of skipped leaves.

## Why the winner is unchanged

Apply this reasoning to the benchmark's valid immutable snapshots with dense IDs 0 to 99,999, bounds from the sorted postings and contiguous block partitions.

* Compute each field's predicted ID span and exception list once. The single-field plan keeps the narrowest base span and falls back to 100,000 rows at the same width threshold. Otherwise its count is the inclusive span size plus one per occupied exception slot. Prediction appends only distinct singleton IDs outside that span, leaves all unused slots at the end, and marks each unused slot as [1,0]. Intersection uses the same fallback test as the reference. If no field has exceptions, the intersection is exactly the intersection of the base spans. If there are any exceptions and no fallback, it calls the original union-intersection routine. Nonempty output spans are disjoint.
* Plans 0–4 have the same scores as before. The scores are 100,000, the single and joint counts, total posting count and the minimum posting count multiplied by one for a single field or two otherwise. Compare in ID order and update only on strict improvement. Zero is an absolute lower bound.
* On a partition scan, weight a partially overlapping row by 64, a covered row by 1 and a disjoint row by 0. The rounded-up mass divided by 64 is exactly rows read plus the ceiling of covered rows divided by 64, with rounding applied once to the accumulated mass. All weights are nonnegative. Prefix scores never decrease, so the scan can stop when the score ties or exceeds a prior winner with a lower ID.
* For a full-domain intersection, plans 6 and 7 have identical scores and plan 6 wins their tie. Otherwise charge plan 7 only on the intersection of the leaf with disjoint windows. Every clipped contribution is at most its unclipped counterpart. As a result, the clipped prefix score lower-bounds both final scores. Reaching the current winner's score rules out both plans. On completion compare both rounded scores to preserve ties for the lower ID.
* There are at most 400,000 posting entries and 6,400,000 units of weighted mass, so no counter wraps on valid input. Rounded prefix scores never exceed 100,000.

