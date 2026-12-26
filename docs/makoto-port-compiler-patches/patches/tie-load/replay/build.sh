#!/bin/bash
# build.sh ship|est all|off|old|late|fourth|count: one executable of the driver, linked with seven code placements
# (bin/PROFILE-NAME-0 to -6, link-pads.sh). `all` holds every engine.
set -euo pipefail
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay
W=/private/tmp/claude-501/s/755064709818/scratchpad/replay
P=$1; f=$2; cd $W/ws
# The joint executable decides the most, so the first shipping call that gets a turn builds it, whatever it was
# queued for (heavy.log then has the wrong label). mkdir lets only one of two simultaneous calls do that.
mkdir -p $W/bin $S/bin
if [ $P = ship ] && mkdir $W/bin/claim-ship-all 2>/dev/null; then
  [ $f = all ] || echo "building all in place of $f"
  f=all; trap '[ -e $W/bin/ship-all-6 ] || rmdir $W/bin/claim-ship-all' EXIT
fi
export CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=$W/target-$P
unset RUSTFLAGS CARGO_PROFILE_RELEASE_LTO CARGO_PROFILE_RELEASE_CODEGEN_UNITS
[ $P = est ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
rustc --version; touch crates/kasumi-replay/src/main.rs # always link, or the placements are not written
if [ $f = all ]; then features=(); else features=(--no-default-features --features $f); fi
export REPLAY_PADS=$W/bin/$P-$f
cargo rustc --release --offline -p kasumi-replay ${features[@]+"${features[@]}"} -- -C linker=$S/link-pads.sh
for t in 0 1 2 3 4 5 6; do cp -c $W/bin/$P-$f-$t $S/bin/$P-$f-$t.new; mv -f $S/bin/$P-$f-$t.new $S/bin/$P-$f-$t; done
{ date '+# %F %T'; shasum -a 256 $W/bin/$P-$f-[0-6]; } | tee -a $S/bin/SHA256.txt
