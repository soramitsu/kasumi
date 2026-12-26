#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005; export CARGO_TARGET_DIR=$W/target-mut0 XDG_CACHE_HOME=$W/cache-mut0 TMPDIR=$W/tmp-mut0; mkdir -p $XDG_CACHE_HOME $TMPDIR
$W/builddrv.sh mut0 $W/mut0
cd $W/mut0 && cargo test --locked --offline --no-run -p makoto-cgen --lib > $W/logs/mut-build-cgen.log 2>&1; echo "cgen build $?"; grep Executable $W/logs/mut-build-cgen.log
cargo test --locked --offline --no-run -p kamotsu --test byte_order --test byte_loops > $W/logs/mut-build-kamotsu.log 2>&1; echo "kamotsu build $?"; grep Executable $W/logs/mut-build-kamotsu.log
