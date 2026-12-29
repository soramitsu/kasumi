#!/bin/bash
# An emitted guard that drifts from the replaced text, with a real defect behind it (a range cut to its slice): do the two edited tests notice?
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0005; export CARGO_TARGET_DIR=$W/target-demo TMPDIR=$W/tmp-demo XDG_CACHE_HOME=$W/cache-demo; mkdir -p $TMPDIR; cd $W/demo
cargo test --locked --offline -p makoto-cgen --lib -- stream_prefix::inline_rust > $W/logs/demo-0005-tests.log 2>&1; echo "0005 tests exit $?"; grep '^test ' $W/logs/demo-0005-tests.log
cp $W/prop/crates/makoto-cgen/src/emission_tests/stream_prefix.rs crates/makoto-cgen/src/emission_tests/stream_prefix.rs
cargo test --locked --offline -p makoto-cgen --lib -- stream_prefix::inline_rust > $W/logs/demo-0005a-tests.log 2>&1; echo "0005a tests exit $?"; grep '^test ' $W/logs/demo-0005a-tests.log
