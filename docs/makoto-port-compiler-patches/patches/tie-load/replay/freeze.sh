#!/bin/bash
# freeze.sh: the parts of the live Kasumi tree that a build of the engine needs, with a hash of every file.
set -euo pipefail
S=/Users/mtakemiya/dev/kasumi/target/makoto-port/replay; W=/private/tmp/claude-501/s/755064709818/scratchpad/replay; L=/Users/mtakemiya/dev/kasumi
mkdir -p $W/frozen; date; git -C $L rev-parse HEAD
rsync -a --exclude target --exclude .lake --exclude node_modules $L/{crates,vendor,scripts,Cargo.toml,Cargo.lock,rust-toolchain.toml} $W/frozen/
[ -d $L/.cargo ] && rsync -a $L/.cargo $W/frozen/ || true
cp $L/docs/makoto-port-compiler-patches/patches/tie-load/kasumi-binding-not-applied.patch $W/frozen/
cd $W/frozen; find . -type f | LC_ALL=C sort | xargs shasum -a 256 > $S/frozen.sha256; wc -l < $S/frozen.sha256; shasum -a 256 $S/frozen.sha256; date
