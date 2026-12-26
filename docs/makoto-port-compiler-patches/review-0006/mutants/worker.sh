#!/bin/bash
# worker.sh I N RESULTS [EXTRA_TESTS.rs]: every Nth mutant from I in a private tree. A line for each: id, patch's own tests, my accept
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; I=$1; N=$2; R=$W/mut/$3; T=$W/mut/tree$I; L=$W/logs/mut/$3; mkdir -p $L; SRC=${SRC:-$W/patched}
export CARGO_TARGET_DIR=$W/mut/target$I TMPDIR=$W/tmp/mut$I; mkdir -p $TMPDIR
if [ ! -d $T ]; then mkdir -p $T; for d in crates std kotowari libraries Cargo.toml Cargo.lock .cargo; do cp -Rc $SRC/$d $T/; done; fi
D=$W/mut/drv$I; mkdir -p $D/tests/common; rm -rf $D/src; cp -R $W/drv/src $D/src; sed "s#@TREE@#$T#" $W/drv/Cargo.toml.in | grep -v "^\[profile.release\]\|^debug = false\|^opt-level = 1" > $D/Cargo.toml
printf '[profile.dev]\ndebug = false\nopt-level = 1\n' >> $D/Cargo.toml; cp $SRC/Cargo.lock $D/; cp $W/mut/common.rs $D/tests/common/mod.rs
cp $SRC/crates/kamotsu/tests/word_order.rs $D/tests/word_order.rs
one() { id=$1; s=$(date +%s)
  (cd $T && cargo test --locked --offline -p makoto-cgen --lib scalar_order) > $L/$id.cgen 2>&1; a=$?
  (cd $D && cargo test --offline --test word_order) > $L/$id.wo 2>&1; b=$?
  if (cd $D && cargo build --offline) > $L/$id.build 2>&1; then
    python3 $W/accept/harness.py $CARGO_TARGET_DIR/debug/drv $W/out/mut-$I --base $W/bin/drv-base --allow-clear-pair > $L/$id.accept 2>&1; c=$?; else c=build; fi
  grep -q "^error\(\[\|:\).*could not compile\|^error: could not compile" $L/$id.cgen && a="$a(compile)"
  echo "$id | cgen $a: $(grep '^test .*FAILED' $L/$id.cgen | sed 's/test emission_tests::scalar_order:://;s/ ... FAILED//' | tr '\n' ' ')| word_order $b | accept $c: $(grep -m1 '^FAIL' $L/$id.accept 2>/dev/null | cut -c1-110) | $(( $(date +%s) - s ))s" >> $R; }
if [ $I = 0 ]; then cp $SRC/crates/makoto-cgen/src/{scalar_order,rust_inline}.rs $T/crates/makoto-cgen/src/; one "none"; fi
i=0; for id in $(python3 -B -c "import sys; sys.path.insert(0,'$W/mut'); import mutants; print(*[m[0] for m in mutants.M])"); do
  if [ $((i % N)) = $I ]; then
    cp $SRC/crates/makoto-cgen/src/{scalar_order,rust_inline}.rs $T/crates/makoto-cgen/src/
    python3 -B -c "import sys; sys.path.insert(0,'$W/mut'); import mutants; mutants.apply('$T', next(m for m in mutants.M if m[0]=='$id'))" && one $id || echo "$id NOT APPLIED" >> $R
  fi; i=$((i+1)); done
echo "worker $I finished $(date) $(uptime)" >> $R
