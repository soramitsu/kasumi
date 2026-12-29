#!/bin/bash
W=/private/tmp/claude-501/s/929253801893/scratchpad/m63check
B="cargo build --release --locked --offline -p kasumi-frozen-run"
for prof in ship est; do
  if [ $prof = est ]; then export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16; fi
  # my harness, feature on and off
  cd $W/treeh; export CARGO_TARGET_DIR=$W/target-h
  $B --features makoto-blocks,test-utils --example own-bench && cp $CARGO_TARGET_DIR/release/examples/own-bench $W/bin/own-bench-$prof
  $B --features test-utils --example own-bench && cp $CARGO_TARGET_DIR/release/examples/own-bench $W/bin/own-bench-$prof-off
  # the implementer's bench and the stores, from the frozen tree
  cd $W/tree; export CARGO_TARGET_DIR=$W/target-t
  for f in on off; do
    x=$([ $f = on ] && echo "--features makoto-blocks,test-utils" || echo "--features test-utils")
    cargo bench --locked --offline -p kasumi-frozen-run $x --bench blocks --no-run 2>&1 | tee /dev/stderr | sed -n 's/.*Executable.*(\(.*\))$/\1/p' | tail -1 | xargs -I{} cp {} $W/bin/blocks-$prof-$f
    y=$([ $f = on ] && echo "--features makoto-blocks" || echo "")
    $B $y --example live-bench --example cold-lookup && cp $CARGO_TARGET_DIR/release/examples/live-bench $W/bin/live-$prof-$f && cp $CARGO_TARGET_DIR/release/examples/cold-lookup $W/bin/cold-$prof-$f
  done
done
ls -la $W/bin; shasum -a 256 $W/bin/*
