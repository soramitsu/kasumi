#!/bin/bash
# Usage: kbuild.sh NAME. Shipping-profile test binary of the private Kasumi copy -> bin-k-NAME.
S=/private/tmp/claude-501/s/929253801893/scratchpad/shipdiag; cd $S/k/kasumi || exit 1
export CARGO_TARGET_DIR=$S/k/target KAMOTSU_EVIDENCE_CACHE=off XDG_CACHE_HOME=$S/k/xdg
date '+start %F %T'; uptime
cargo test --release --locked --offline -p kasumi-query --features makoto-seek,learned-scan,makoto-decimal,makoto-exact,makoto-rank,makoto-counts --lib --no-run 2>&1 | tail -30
echo "exit ${PIPESTATUS[0]}"
bin=$(ls -t $S/k/target/release/deps/kasumi_query-* | grep -v '\.d$' | head -1)
cp "$bin" $S/bin-k-$1 && shasum -a 256 $S/bin-k-$1; date '+end %F %T'
