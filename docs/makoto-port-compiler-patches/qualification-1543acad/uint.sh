#!/bin/bash
# uint.sh: uint_arithmetic of src with a 16 MiB thread stack (debug), then in the release profile
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler5; cd $W/src; L=$W/logs/uint; mkdir -p $L $W/xdg/uint $W/tmp/uint
export CARGO_TARGET_DIR=$W/target-src KAMOTSU_EVIDENCE_CACHE=off CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 XDG_CACHE_HOME=$W/xdg/uint TMPDIR=$W/tmp/uint
{ uptime; RUST_MIN_STACK=16777216 cargo test --locked --offline --no-fail-fast -p kamotsu --test uint_arithmetic; echo "exit $?"; } > $L/debug-16m.log 2>&1
bash $W/gate.sh "release build of uint_arithmetic" >> $L/gate.log
{ uptime; cargo test --release --locked --offline --no-fail-fast -p kamotsu --test uint_arithmetic; echo "exit $?"; } > $L/release.log 2>&1
echo "finished $(date)" >> $L/release.log
