#!/bin/bash
# stack.sh: uint_arithmetic of src-cand in the debug profile with a 16 MiB stack for new threads
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler; cd $W/src-cand
export CARGO_TARGET_DIR=$W/target-src-cand XDG_CACHE_HOME=$W/xdg/stack TMPDIR=$W/tmp/stack KAMOTSU_EVIDENCE_CACHE=off RUST_MIN_STACK=16777216; mkdir -p $XDG_CACHE_HOME $TMPDIR
{ date; cargo test --locked --offline --no-fail-fast -p kamotsu --test uint_arithmetic; echo "exit $?"; date; uptime; } > $W/logs/attr/uint_arithmetic-cand-debug-16m.log 2>&1
