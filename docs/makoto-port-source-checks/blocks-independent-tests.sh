#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
export CARGO_TARGET_DIR=$W/target-tests CARGO_NET_OFFLINE=true
cd $W/tree; uptime
for f in "" "--features makoto-blocks"; do
  n=$([ -z "$f" ] && echo off || echo on)
  cargo test --locked --offline -p kasumi-frozen-run $f --no-run 2>&1 | tail -8
  for i in 1 2 3; do
    cargo test --locked --offline -p kasumi-frozen-run $f > $W/raw/tests-$n-par-$i.log 2>&1; echo "$n par $i exit $? $(grep -c 'test result: ok' $W/raw/tests-$n-par-$i.log) $(date +%T)"
    cargo test --locked --offline -p kasumi-frozen-run $f -- --test-threads=1 > $W/raw/tests-$n-one-$i.log 2>&1; echo "$n one $i exit $? $(date +%T)"
  done
done
uptime
