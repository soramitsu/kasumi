#!/bin/bash
# final makoto-cgen suites: base+0007 with the corrected test text, then base+0006+0006a+0007 together
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006
one() { n=$1; t=$2; export CARGO_TARGET_DIR=$3 TMPDIR=$W/tmp/$n KAMOTSU_EVIDENCE_CACHE=off; mkdir -p $TMPDIR; cd $t; s=$(date +%s)
 cargo test --locked --offline --no-fail-fast -p makoto-cgen > $W/logs/$n.log 2>&1; e=$?
 echo "$n exit $e $(( $(date +%s)-s ))s $(grep '^test result' $W/logs/$n.log | awk '{p+=$4;f+=$6;i+=$8} END {print p " passed; " f " failed; " i " ignored"}') $(grep '^test .*FAILED' $W/logs/$n.log | tr '\n' ';') $(uptime)" >> $W/logs/cgen2.txt; }
one cgen-0007 $W/fixed $W/target-fixed-dbg
all=$W/all; mkdir -p $all; for d in crates std kotowari libraries examples Cargo.toml Cargo.lock .cargo; do [ -e $all/$d ] || cp -Rc $W/patched/$d $all/; done
(cd $all && patch -p1 < $W/tmp/0006a.patch && patch -p1 < $W/tmp/0007.patch) > $W/logs/all-patch.log
one cgen-all $all $W/target-fixed-dbg
