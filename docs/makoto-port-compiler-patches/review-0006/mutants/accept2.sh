#!/bin/bash
# the extended near misses against the mutants that survived the first version of the harness
W=/private/tmp/claude-501/s/929253801893/scratchpad/review0006; T=$W/mut/tree1; D=$W/mut/drv1; export CARGO_TARGET_DIR=$W/mut/target1 TMPDIR=$W/tmp/mut1
for id in m42-effect-comparator m44-required-comparator m45-partial-comparator m48-guard-on-any-words; do cp $W/patched/crates/makoto-cgen/src/{scalar_order,rust_inline}.rs $T/crates/makoto-cgen/src/
 python3 -B -c "import sys; sys.path.insert(0,'$W/mut'); import mutants; mutants.apply('$T', next(m for m in mutants.M if m[0]=='$id'))"; (cd $D && cargo build --offline) > $W/logs/mut/$id.build2 2>&1 || { echo "$id build" >> $W/mut/results-accept2.txt; continue; }
 python3 -B $W/accept/harness.py $CARGO_TARGET_DIR/debug/drv $W/out/mut-1 --base $W/bin/drv-base --allow-clear-pair --no-run > $W/logs/mut/$id.accept2 2>&1; echo "$id | accept (extended near misses) $?: $(grep '^FAIL' $W/logs/mut/$id.accept2 | cut -c1-60 | tr '\n' ';')" >> $W/mut/results-accept2.txt; done; echo done >> $W/mut/results-accept2.txt
