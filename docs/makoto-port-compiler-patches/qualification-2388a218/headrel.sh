#!/bin/bash
# headrel.sh: release build of src-head for reference and the release-profile run of uint_arithmetic on it
W=/private/tmp/claude-501/s/929253801893/scratchpad/compiler; L=$W/logs/attr; cd $W/src-head
export CARGO_TARGET_DIR=$W/target-src-head-release XDG_CACHE_HOME=$W/xdg/headrel TMPDIR=$W/tmp/headrel KAMOTSU_EVIDENCE_CACHE=off; mkdir -p $XDG_CACHE_HOME $TMPDIR $W/ref-head
cargo build --release --locked --offline -p kamotsu -p makotoc > $L/build-head-release.log 2>&1; echo "build exit $?" >> $L/headrel-summary
cp $CARGO_TARGET_DIR/release/kamotsu $CARGO_TARGET_DIR/release/makotoc $W/ref-head/; (cd $W/ref-head; shasum -a 256 kamotsu makotoc > SHA256)
cargo test --release --locked --offline -p kamotsu --test uint_arithmetic > $L/uint_arithmetic-head-release.log 2>&1; echo "uint_arithmetic release exit $?" >> $L/headrel-summary
echo finished >> $L/headrel-summary
