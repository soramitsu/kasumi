#!/bin/bash
# the many and one workloads as a background process, which macOS keeps on efficiency cores
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; O=$W/runs/ship-bg; mkdir -p $O; export REVIEW_MODE=many REVIEW_SHAPE=pair16,overlap15
for i in 1 2; do l=$O/bench-$i.log; echo "start $(date) $(uptime)" > $l; taskpolicy -b $W/bin/word-ship bench_review_word_workloads --ignored --nocapture --test-threads=1 >> $l 2>&1; echo "exit $? $(date) $(uptime)" >> $l; done; echo done > $O/done
