#!/bin/bash
# standing.sh ship|est FORM...: the crate's own word cases (word_lookup, word_classify, word_query) with each binding, a
# separate executable for each. Seven processes of each, in rotating order. Each case repeats one selection.
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
P=$1; shift; OUT=$S/raw/$P-standing; mkdir -p $OUT; T=group_counts::classify::word_queries::bench_makoto_word_queries
for t in 0 1 2 3 4 5 6; do
  set -- "$@"; for ((k = 0; k < (t > 0); k++)); do first=$1; shift; set -- "$@" $first; done
  for n in "$@"; do
    { echo "LOAD start $(sysctl -n vm.loadavg)"; $W/bin/$P-test-$n --ignored --exact $T --nocapture --test-threads 1; echo "EXIT $?"; echo "LOAD end $(sysctl -n vm.loadavg)"; } > $OUT/$n-p$t.txt 2>&1
    grep -q "^EXIT 0" $OUT/$n-p$t.txt || echo "FAILED $P $n $t"
  done
  echo "$(date +%T) $P standing process $t done"
done
