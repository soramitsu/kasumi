#!/bin/bash
# crate-tests.sh TREE: every kasumi-query test (unit, integration, doc) in a private tree, release, with the replay's features.
set -uo pipefail
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
cd $W/$1; export CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=$W/target-ship
unset RUSTFLAGS CARGO_PROFILE_RELEASE_LTO CARGO_PROFILE_RELEASE_CODEGEN_UNITS
shasum -a 256 crates/kasumi-query/src/group_counts/classify/words.rs
cargo test --release --offline --no-fail-fast -p kasumi-query --features makoto-tuples,makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts
echo "cargo test exit $?"
