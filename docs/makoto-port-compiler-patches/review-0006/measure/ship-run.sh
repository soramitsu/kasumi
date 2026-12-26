#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; cd $W
until grep -q "^exit" logs/kbuild-ship.log; do sleep 3; done; until [ -s bin/word-ship ] && grep -q "bin/word-ship" logs/kbuild-ship.log; do sleep 3; done; sleep 2
mkdir -p runs/ship; bin/word-ship review_word_workloads_agree --test-threads=1 --nocapture > runs/ship/agree.txt 2>&1; echo "exit $?" >> runs/ship/agree.txt
./measure.sh $W/bin/word-ship $W/runs/ship 7 bench_review_word_workloads
./measure.sh $W/bin/word-ship $W/runs/ship-standing-harness 3 bench_makoto_word_queries
echo done > runs/ship.done
