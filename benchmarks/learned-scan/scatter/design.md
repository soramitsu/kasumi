# F143 · Does learning locality improve F142?

F142's worst loss involved 35,852 indirect reads from four dispersed columns. The work-count rule beat the learner for exact winners and median total time, with the opposite timing order under the lower quartile. Test whether order-sensitive cost features improve the decision across all eight previously measured layouts.

* Keep the eight F142 executors, exact 100,000-ID bitmap, 128 test queries on layouts 12–19 and unmodified work-count control. Reuse the 96 calibration queries on 0–11. Add 96 calibration queries on separate records with three physical orders per dimension count. Fit without any times or labels from 12–19. These are repeat evaluations on known workloads.
* Calibrate costs from order and distance between neighboring postings. Compare the model with an otherwise matched fit that omits locality, F142's frozen model and the rule. Check a same-ID control for the effect of visitation order. Treat cache-line and page transitions as logical estimates.
* Freeze predictions before new test timings. Compare on both F142's saved executor measurements and fresh batches. Primary ranking uses the third smallest of nine batch averages per query and plan. Report median sensitivity. Include ties in fastest counts. Record choices within 25% and totals against every fixed plan.
* Charge end-to-end selection overhead. Separately alternate the learned policy and work rule in matched passes over the entire 16-query stream per layout. A win on all eight requires a strictly lower median batch time on each, reporting ties and losses explicitly. Also check the number of paired wins and lower quartiles. All measured paths use warm snapshots and prebuilt structures.

## Follow-up after the first paired run

The original F143 comparison gave six median wins out of eight. Layout 13 had the same 16 executor choices under both policies but very different stream latencies. To test repeatability under scheduling noise, run the same native pair binary twice more, with the same queries, weights and order. Keep all three results separate. Report how many layouts have a lower median in all three runs. The first run remains primary.
