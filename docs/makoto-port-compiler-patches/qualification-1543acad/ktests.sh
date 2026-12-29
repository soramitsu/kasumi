#!/bin/bash
# ktests.sh TREE JOBS SET [FILE...]: kamotsu integration-test files of TREE, JOBS files at a time, debug profile without debug info
export W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5 T=$1 J=$2; export L=$W/logs/$3; shift 3; mkdir -p $L
export CARGO_TARGET_DIR=$W/target-$T KAMOTSU_EVIDENCE_CACHE=off CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0; cd $W/$T || exit 1
for l in norito simdutf8 sha2; do [ -e libraries/$l ] || python3 $W/clone.py /private/tmp/claude-501/s/487294313792/scratchpad/cgen/snap/libs/$l libraries/$l; done
F="$*"; [ -n "$F" ] || F=$(cd crates/kamotsu/tests; ls *.rs | sed 's/\.rs$//')
echo "start $(date) $T $(echo $F | wc -w) files $(uptime)" >> $L/summary
export XDG_CACHE_HOME=$W/xdg/build-$T TMPDIR=$W/tmp/build-$T; mkdir -p $XDG_CACHE_HOME $TMPDIR
bash $W/gate.sh "debug build of the kamotsu tests of $T" >> $L/summary || exit 1
cargo test --locked --offline -p kamotsu --no-run $(for t in $F; do echo --test $t; done) > $L/build 2>&1; r=$?; echo "build exit $r $(date) $(du -sh $CARGO_TARGET_DIR | cut -f1)" >> $L/summary; [ $r = 0 ] || { tail -30 $L/build; exit 1; }
one() { export XDG_CACHE_HOME=$W/xdg/$T/$1 TMPDIR=$W/tmp/$T-$1; mkdir -p $XDG_CACHE_HOME $TMPDIR; s=$(date +%s)
  { echo "$(date) $(uptime)"; cargo test --locked --offline --no-fail-fast -p kamotsu --test $1; } > $L/$1.log 2>&1; e=$?
  echo "$1 exit $e $(( $(date +%s) - s ))s | $(grep '^test result' $L/$1.log | cut -c1-90) | $(grep -E '^test .*FAILED|timed out|^error' $L/$1.log | grep -v '^test result' | head -20 | tr '\n' ';')" >> $L/summary; rm -rf $XDG_CACHE_HOME $TMPDIR; }
export -f one
printf '%s\n' $F | xargs -P $J -I{} bash -c "one {}"
echo "finished $(date) $(uptime) $(df -g /private/tmp | awk 'NR==2{print $4}') GiB free" >> $L/summary
