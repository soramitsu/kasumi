#!/bin/bash
# again.sh ID...: the makoto-cgen tests with 0006a against the named mutants
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; T=$W/mut/treea; R=$W/mut/results-0006a.txt; mkdir -p $T $W/tmp/muta
for d in crates std kotowari libraries examples Cargo.toml Cargo.lock .cargo; do [ -e $T/$d ] || cp -Rc $W/comp/$d $T/; done
export CARGO_TARGET_DIR=$W/target-comp TMPDIR=$W/tmp/muta
for id in "$@"; do cp $W/comp/crates/makoto-cgen/src/{scalar_order,rust_inline}.rs $T/crates/makoto-cgen/src/
  [ $id = none ] || python3 -B -c "import sys; sys.path.insert(0,'$W/mut'); import mutants; mutants.apply('$T', next(m for m in mutants.M if m[0]=='$id'))" || { echo "$id NOT APPLIED" >> $R; continue; }
  (cd $T && cargo test --locked --offline -p makoto-cgen --lib scalar_order) > $W/logs/mut/$id.a 2>&1; r=$?
  echo "$id | cgen with 0006a $r: $(grep '^test .*FAILED' $W/logs/mut/$id.a | grep -v result | sed 's/test emission_tests::scalar_order:://;s/ ... FAILED//' | tr '\n' ' ')$(grep -m1 'could not compile' $W/logs/mut/$id.a)" >> $R; done
