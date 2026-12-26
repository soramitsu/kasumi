#!/bin/bash
# suites.sh: the makoto-cgen and makotoc suites and the kamotsu files that compile emitted inline Rust, on src (debug profile)
. /private/tmp/claude-501/s/929253801893/scratchpad/tieload/env.sh suites; L=$W/logs/suites; mkdir -p $L
echo "start $(date) $(uptime) $(cd $W/src && cat crates/makoto-cgen/src/scalar_order.rs crates/makoto-cgen/src/rust_inline.rs crates/makoto-cgen/src/emission_tests/scalar_order.rs crates/kamotsu/tests/word_order.rs | shasum -a 256 | cut -c1-16)" >> $L/summary
run() { n=$1; shift; s=$(date +%s); { echo "$(date) $(uptime)"; cargo test --locked --offline --no-fail-fast "$@"; } > $L/$n.log 2>&1; e=$?
  echo "$n exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $L/$n.log | awk '{p+=$4;f+=$6;i+=$8} END {print p " passed; " f " failed; " i " ignored"}') | $(grep -E '^test .*FAILED|^error' $L/$n.log | tr '\n' ';')" >> $L/summary; }
run cgen -p makoto-cgen; run inline -p kamotsu --test word_order --test byte_order --test byte_loops; run makotoc -p makotoc
echo "finished $(date) $(uptime)" >> $L/summary
