#!/bin/bash
# 0005a on top of 0005: the edited tests and byte_order
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005; export CARGO_TARGET_DIR=$W/target-prop TMPDIR=$W/tmp-prop XDG_CACHE_HOME=$W/cache-prop; mkdir -p $TMPDIR $XDG_CACHE_HOME; cd $W/prop
cargo test --locked --offline -p makoto-cgen --lib -- ordered_ranges stream_prefix > $W/logs/prop-cgen.log 2>&1; echo "cgen exit $?"; grep '^test result' $W/logs/prop-cgen.log
cargo test --locked --offline -p kamotsu --test byte_order > $W/logs/prop-byte_order.log 2>&1; echo "byte_order exit $?"; grep '^test result\|panicked' $W/logs/prop-byte_order.log
