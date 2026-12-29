#!/bin/bash
# suites.sh NAME: the full makoto-cgen suite, then kamotsu byte_order and byte_loops, on the frozen tree NAME
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005; V=$1; export CARGO_TARGET_DIR=$W/target-$V XDG_CACHE_HOME=$W/cache-$V TMPDIR=$W/tmp-suite-$V; mkdir -p $XDG_CACHE_HOME $TMPDIR; cd $W/$V
uptime > $W/logs/suite-$V.txt
cargo test --locked --offline --no-fail-fast -p makoto-cgen > $W/logs/$V-cgen.log 2>&1; echo "makoto-cgen exit $?" >> $W/logs/suite-$V.txt
cargo test --locked --offline --no-fail-fast -p kamotsu --test byte_order --test byte_loops > $W/logs/$V-kamotsu.log 2>&1; echo "kamotsu byte_order byte_loops exit $?" >> $W/logs/suite-$V.txt
uptime >> $W/logs/suite-$V.txt; grep -h '^test result' $W/logs/$V-cgen.log $W/logs/$V-kamotsu.log >> $W/logs/suite-$V.txt; cat $W/logs/suite-$V.txt
